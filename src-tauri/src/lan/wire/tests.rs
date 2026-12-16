use tokio::io::duplex;
use tokio::time::{sleep, Instant};

use super::*;

#[tokio::test]
async fn framing_has_a_big_endian_length_and_hex_values() -> io::Result<()> {
    let (mut output, mut input) = duplex(512);
    write(
        &mut output,
        Message::Commit {
            commitment: HexBytes([0xab; 32]),
            name: DeviceName::try_from("Synthetic".to_owned()).unwrap(),
        },
    )
    .await?;

    let length = input.read_u32().await? as usize;
    let mut payload = vec![0; length];
    input.read_exact(&mut payload).await?;
    let json: serde_json::Value = serde_json::from_slice(&payload)?;
    assert_eq!(
        json,
        serde_json::json!({ "type": "commit", "commitment": "ab".repeat(32), "name": "Synthetic" })
    );

    write(
        &mut output,
        Message::Commit {
            commitment: HexBytes([0xab; 32]),
            name: DeviceName::try_from("Synthetic".to_owned()).unwrap(),
        },
    )
    .await?;
    assert!(
        matches!(read(&mut input).await?, Message::Commit { commitment, .. } if commitment.0 == [0xab; 32])
    );
    Ok(())
}

#[tokio::test]
async fn frame_exactly_at_the_body_limit_is_accepted() -> io::Result<()> {
    let (mut output, mut input) = duplex(MAX_BODY + 4);
    let mut body = br#"{"type":"confirm"}"#.to_vec();
    body.resize(MAX_BODY, b' ');
    output.write_u32(MAX_BODY as u32).await?;
    output.write_all(&body).await?;

    assert!(matches!(read(&mut input).await?, Message::Confirm {}));
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn out_of_range_lengths_are_refused_without_reading_a_body() -> io::Result<()> {
    for size in [0, MAX_BODY as u32 + 1, u32::MAX] {
        let (mut output, mut input) = duplex(8);
        output.write_u32(size).await?;
        let start = Instant::now();
        assert_eq!(
            read(&mut input).await.err().map(|error| error.kind()),
            Some(io::ErrorKind::InvalidData)
        );
        assert_eq!(start.elapsed(), Duration::ZERO);
    }
    Ok(())
}

#[tokio::test]
async fn malformed_frames_are_rejected() -> io::Result<()> {
    let frames = [
        r#"{"message":{"type":"confirm"}}"#,
        r#"{"type":"confirm","extra":false}"#,
        r#"{"type":"reject","extra":false}"#,
        r#"{"type":"commit","commitment":"00"}"#,
        r#"{"v":2,"type":"confirm"}"#,
        r#"{}"#,
        r#"{"type":"confirm","type":"reject"}"#,
        r#"{"type":"pair"}"#,
        r#"{"type":"confirm""#,
    ];

    for frame in frames {
        let (mut output, mut input) = duplex(512);
        output.write_u32(frame.len() as u32).await?;
        output.write_all(frame.as_bytes()).await?;
        assert_eq!(
            read(&mut input).await.err().map(|error| error.kind()),
            Some(io::ErrorKind::InvalidData)
        );
    }
    Ok(())
}

#[test]
fn names_are_trimmed_and_bounded_by_utf8_bytes() {
    let name = "é".repeat(32);
    let framed_name = format!("\t\u{2028} {name} \n\u{2029}");
    assert_eq!(
        DeviceName::try_from(framed_name.clone()).unwrap().as_str(),
        name
    );
    assert_eq!(
        serde_json::from_value::<DeviceName>(framed_name.into())
            .unwrap()
            .as_str(),
        name
    );
    for invalid in [
        "  ".into(),
        "é".repeat(33),
        "test\tname".into(),
        "test\u{202e}name".into(),
        "test\u{200b}name".into(),
        "test\u{e0001}name".into(),
        "test\u{2028}name".into(),
        "test\u{2029}name".into(),
        "test\u{202E}name".into(),
        "test\u{200B}name".into(),
        "test\u{7f}x".into(),
    ] {
        assert!(DeviceName::try_from(invalid.clone()).is_err());
        assert!(serde_json::from_value::<DeviceName>(invalid.into()).is_err());
    }
}

#[tokio::test(start_paused = true)]
async fn read_timeout_covers_the_header_and_body_together() -> io::Result<()> {
    let (mut output, mut input) = duplex(8);
    let start = Instant::now();
    let writer = async {
        output.write_u8(0).await?;
        sleep(Duration::from_secs(8)).await;
        output.write_all(&[0, 0, 64]).await?;
        Ok::<_, io::Error>(output)
    };

    let (result, writer) = tokio::join!(read(&mut input), writer);
    let _output = writer?;
    assert_eq!(
        result.err().map(|error| error.kind()),
        Some(io::ErrorKind::TimedOut)
    );
    assert_eq!(start.elapsed(), READ_TIMEOUT);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn partial_confirmation_times_out_even_before_the_local_decision() -> io::Result<()> {
    let (mut output, mut input) = duplex(8);
    let start = Instant::now();
    let writer = async {
        sleep(Duration::from_secs(20)).await;
        output.write_u8(0).await?;
        Ok::<_, io::Error>(output)
    };

    let (result, writer) = tokio::join!(read_when_ready(&mut input), writer);
    let _output = writer?;
    assert_eq!(
        result.err().map(|error| error.kind()),
        Some(io::ErrorKind::TimedOut)
    );
    assert_eq!(start.elapsed(), Duration::from_secs(20) + READ_TIMEOUT);
    Ok(())
}

#[test]
fn live_pairing_names_reject_blank_characters_without_changing_saved_names() {
    for name in ["Alpha\u{00a0}Beta", "Alpha\u{3164}", "Alpha\u{2800}"] {
        assert!(DeviceName::from_pairing(name).is_none());
        assert!(DeviceName::try_from(name.to_owned()).is_ok());
    }
    assert!(DeviceName::from_pairing("   ").is_none());
    assert!(DeviceName::from_pairing(&"a".repeat(65)).is_none());
    assert!(DeviceName::from_pairing("Alpha Beta").is_some());
}

#[test]
fn a_long_computer_name_is_cut_to_the_byte_limit() {
    for (name, cut) in [
        (" Caff\u{e8} ".to_owned(), "Caff\u{e8}".to_owned()),
        ("a".repeat(64), "a".repeat(64)),
        ("a".repeat(65), "a".repeat(64)),
        // The cut falls inside a three-byte character, then after a space.
        ("\u{4e2d}".repeat(22), "\u{4e2d}".repeat(21)),
        (format!("{} bcde", "a".repeat(63)), "a".repeat(63)),
    ] {
        let name = DeviceName::from_system(&name).unwrap();
        assert_eq!(name.as_str(), cut);
        assert!(DeviceName::from_pairing(&cut).is_some());
    }
    assert!(DeviceName::from_system("   ").is_none());
    assert!(DeviceName::from_system("Alpha\u{3164}").is_none());
}

#[test]
fn a_numbered_name_stays_valid_at_the_byte_limit() {
    for (name, numbered) in [
        ("Mac".to_owned(), "Mac (2)".to_owned()),
        ("a".repeat(64), format!("{} (2)", "a".repeat(60))),
        // The cut falls inside a three-byte character, then on a space.
        (
            "\u{4e2d}".repeat(21),
            format!("{} (2)", "\u{4e2d}".repeat(20)),
        ),
        (
            format!("{} bcde", "a".repeat(59)),
            format!("{} (2)", "a".repeat(59)),
        ),
    ] {
        let label = DeviceName::try_from(name).unwrap().numbered(2);
        assert_eq!(label.as_str(), numbered);
        assert!(DeviceName::try_from(numbered).is_ok());
    }
}
