//! SVG files rendered to a PNG thumbnail in Rust, so the webview never parses the user's SVG.
//!
//! The SVG is untrusted input: only its own bytes are read. `<image>` hrefs (files, URLs, data
//! URLs) are all refused, `resvg` is built without text, fonts, raster decoders or svgz, and usvg
//! never fetches anything. Scripts, animations and event handlers are not part of what usvg
//! renders, so they are dropped.
//!
//! Size and time are bounded before anything big is allocated: entity expansion is estimated
//! before parsing (usvg always allows a DTD), and the parsed tree is checked against
//! [`check_tree`]'s limits before rendering (pattern tiles, filters, dashes and node count are
//! not bounded by resvg itself). An allocation failure aborts the process, so nothing may reach
//! one.

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{anyhow, bail, Context};
use regex::Regex;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::filter::Kind;
use resvg::usvg::{Error, Group, ImageHrefResolver, Node, Options, Paint, Path, Tree};

use super::super::storage::THUMBNAIL_MAX;

/// SVG is text: bigger files are refused before reading. usvg also stops at 1 000 000 elements.
pub(super) const MAX_SOURCE_BYTES: u64 = 4 * 1024 * 1024;

/// Element nesting usvg accepts. Real drawings stay far below; the parser and the renderer
/// recurse per level, and the blocking pool threads have small stacks.
const MAX_DEPTH: u32 = 128;

/// Text the document may grow to once its internal entities are expanded.
const MAX_EXPANDED_BYTES: u64 = 8 * 1024 * 1024;

/// Nodes rendered, counting a pattern's content once per path painted with it (resvg draws the
/// tile again each time) and every marker copy.
const MAX_NODES: usize = 100_000;

/// Longest side of a pattern tile bitmap, in pixels: resvg allocates it at full size.
const MAX_TILE_SIDE: f32 = 4.0 * THUMBNAIL_MAX as f32;

/// Dashes over all stroked paths, estimated from the path length and the dash period.
const MAX_DASHES: f64 = 200_000.0;

/// Filter primitives over the whole drawing.
const MAX_FILTER_PRIMITIVES: usize = 64;

/// `feTurbulence` octaves: each one is a full pass over the filter region.
const MAX_TURBULENCE_OCTAVES: u32 = 10;

/// `feMorphology` radius in pixels: the cost grows with the radius squared per pixel.
const MAX_MORPHOLOGY_RADIUS: f32 = 32.0;

/// `feConvolveMatrix` side: the cost grows with the order squared per pixel.
const MAX_CONVOLVE_ORDER: u32 = 9;

/// Patterns inside patterns (and masks / clips inside them) checked this deep at most.
const MAX_SUBROOT_DEPTH: u32 = 8;

/// Renders `bytes` so the longest side is [`THUMBNAIL_MAX`] (small icons scale up, a vector stays
/// sharp) and encodes PNG. Not UTF-8 (also a gzip `.svgz`), not SVG, no size: an error.
pub(super) fn render(bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    let text = std::str::from_utf8(bytes).context("SVG is not UTF-8 text")?;
    check_entities(text)?;
    let options = Options {
        resources_dir: None,
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        max_depth: MAX_DEPTH,
        ..Options::default()
    };
    // The parser's error quotes names from the file: only its kind is kept.
    let tree =
        Tree::from_str(text, &options).map_err(|err| anyhow!("invalid SVG ({})", kind(&err)))?;

    let size = tree.size();
    let longest = size.width().max(size.height());
    if !longest.is_finite() || longest <= 0.0 {
        bail!("SVG has no usable size");
    }
    let scale = THUMBNAIL_MAX as f32 / longest;
    check_tree(&tree, scale)?;
    let side = |value: f32| ((value * scale).round() as u32).clamp(1, THUMBNAIL_MAX);
    let mut pixmap = Pixmap::new(side(size.width()), side(size.height()))
        .context("failed to allocate the SVG canvas")?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    pixmap.encode_png().context("failed to encode thumbnail")
}

/// Refuses a document whose internal entities would expand past [`MAX_EXPANDED_BYTES`]: the XML
/// parser bounds their nesting, not the text they produce. Only plain internal entities
/// (`<!ENTITY name "value">`) are accepted, as Illustrator writes them; external or parameter
/// entities, or a declaration this check cannot read, refuse the file.
fn check_entities(text: &str) -> anyhow::Result<()> {
    static DECLARATION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"<!ENTITY\s+([^\s%"'<>]+)\s+(?:"([^"]*)"|'([^']*)')\s*>"#)
            .expect("valid entity regex")
    });

    let declared = text.matches("<!ENTITY").count();
    if declared == 0 {
        return Ok(());
    }
    let mut entities = HashMap::new();
    for capture in DECLARATION.captures_iter(text) {
        let value = capture
            .get(2)
            .or_else(|| capture.get(3))
            .map_or("", |m| m.as_str());
        entities.insert(capture[1].to_owned(), value);
    }
    if DECLARATION.find_iter(text).count() != declared {
        bail!("SVG declares entities that are not plain text");
    }

    let mut sizes = HashMap::new();
    let mut total = text.len() as u64;
    for name in entities.keys() {
        let size = expanded_size(name, &entities, &mut sizes, 0)?;
        let uses = text.matches(&format!("&{name};")).count() as u64;
        total = total.saturating_add(uses.saturating_mul(size));
    }
    if total > MAX_EXPANDED_BYTES {
        bail!("SVG entities expand too much");
    }
    Ok(())
}

/// Bytes `name` expands to, counting the entities it references (memoised in `sizes`); a loop or
/// a chain deeper than the parser allows is refused.
fn expanded_size(
    name: &str,
    entities: &HashMap<String, &str>,
    sizes: &mut HashMap<String, u64>,
    depth: u32,
) -> anyhow::Result<u64> {
    if let Some(size) = sizes.get(name) {
        return Ok(*size);
    }
    if depth > 10 {
        bail!("SVG entities nest too deep");
    }
    let Some(value) = entities.get(name) else {
        return Ok(0);
    };

    let mut size = value.len() as u64;
    for other in entities.keys() {
        let uses = value.matches(&format!("&{other};")).count() as u64;
        if uses > 0 {
            let other_size = expanded_size(other, entities, sizes, depth + 1)?;
            size = size.saturating_add(uses.saturating_mul(other_size));
        }
    }
    sizes.insert(name.to_owned(), size);
    Ok(size)
}

/// Running totals of [`check_tree`].
#[derive(Default)]
struct Budget {
    nodes: usize,
    dashes: f64,
    primitives: usize,
}

/// Refuses a tree that would make resvg allocate or compute far more than a 300 px thumbnail
/// needs: see the `MAX_*` limits. `scale` maps the SVG's user space to thumbnail pixels.
fn check_tree(tree: &Tree, scale: f32) -> anyhow::Result<()> {
    let mut budget = Budget::default();

    check_group(
        tree.root(),
        Transform::from_scale(scale, scale),
        &mut budget,
        0,
    )
}

/// Checks `group`'s filters and children; `base` maps its tree's root space to pixels.
fn check_group(
    group: &Group,
    base: Transform,
    budget: &mut Budget,
    depth: u32,
) -> anyhow::Result<()> {
    if depth > MAX_SUBROOT_DEPTH {
        bail!("SVG nests patterns too deep");
    }
    let transform = base.pre_concat(group.abs_transform());
    for filter in group.filters() {
        for primitive in filter.primitives() {
            budget.primitives += 1;
            check_primitive(primitive.kind(), transform)?;
        }
    }
    if budget.primitives > MAX_FILTER_PRIMITIVES {
        bail!("SVG has too many filter effects");
    }

    for node in group.children() {
        budget.nodes += 1;
        if budget.nodes > MAX_NODES {
            bail!("SVG has too many elements to draw");
        }
        match node {
            Node::Group(child) => {
                // Clip paths, masks and filter inputs of the group.
                let mut result = Ok(());
                node.subroots(|root| {
                    if result.is_ok() {
                        result = check_group(root, base, budget, depth + 1);
                    }
                });
                result?;
                check_group(child, base, budget, depth)?;
            }
            Node::Path(path) => check_path(path, base, budget, depth)?,
            Node::Image(_) | Node::Text(_) => {}
        }
    }
    Ok(())
}

/// Checks the pattern tiles a path is painted with (and their content) and its dash count.
fn check_path(path: &Path, base: Transform, budget: &mut Budget, depth: u32) -> anyhow::Result<()> {
    let transform = base.pre_concat(path.abs_transform());
    let paints = [
        path.fill().map(|fill| fill.paint()),
        path.stroke().map(|stroke| stroke.paint()),
    ];
    for paint in paints.into_iter().flatten() {
        let Paint::Pattern(pattern) = paint else {
            continue;
        };
        let (sx, sy) = transform.pre_concat(pattern.transform()).get_scale();
        let rect = pattern.rect();
        let (width, height) = (rect.width() * sx, rect.height() * sy);
        // Written so NaN fails too.
        if !(width <= MAX_TILE_SIDE && height <= MAX_TILE_SIDE) {
            bail!("SVG pattern tile too large");
        }
        // resvg draws the tile content scaled to the rounded tile size.
        let tile = Transform::from_scale(
            width.round().max(1.0) / rect.width(),
            height.round().max(1.0) / rect.height(),
        );
        check_group(pattern.root(), tile, budget, depth + 1)?;
    }

    let Some(dashes) = path.stroke().and_then(|stroke| stroke.dasharray()) else {
        return Ok(());
    };
    let period: f64 = dashes.iter().map(|dash| f64::from(*dash)).sum();
    let length: f64 = path
        .data()
        .points()
        .windows(2)
        .map(|pair| f64::from(pair[0].distance(pair[1])))
        .sum();
    budget.dashes += if period > 0.0 {
        length / period * dashes.len() as f64
    } else {
        f64::INFINITY
    };
    if budget.dashes.is_nan() || budget.dashes > MAX_DASHES {
        bail!("SVG has too many dashes");
    }
    Ok(())
}

/// Refuses filter primitives whose cost grows with a value from the file.
fn check_primitive(kind: &Kind, transform: Transform) -> anyhow::Result<()> {
    match kind {
        Kind::Turbulence(turbulence) if turbulence.num_octaves() > MAX_TURBULENCE_OCTAVES => {
            bail!("SVG turbulence too detailed")
        }
        Kind::Morphology(morphology) => {
            let (sx, sy) = transform.get_scale();
            let rx = morphology.radius_x().get() * sx;
            let ry = morphology.radius_y().get() * sy;
            if !(rx <= MAX_MORPHOLOGY_RADIUS && ry <= MAX_MORPHOLOGY_RADIUS) {
                bail!("SVG morphology radius too large");
            }
            Ok(())
        }
        Kind::ConvolveMatrix(convolve)
            if convolve.matrix().columns() > MAX_CONVOLVE_ORDER
                || convolve.matrix().rows() > MAX_CONVOLVE_ORDER =>
        {
            bail!("SVG convolution too large")
        }
        _ => Ok(()),
    }
}

/// A fixed label for a parse error, free of the file's content.
fn kind(err: &Error) -> &'static str {
    match err {
        Error::NotAnUtf8Str => "not UTF-8",
        Error::ElementsLimitReached => "too many elements",
        Error::InvalidSize => "no valid size",
        Error::ParsingFailed(_) => "malformed XML or too deeply nested",
        _ => "unsupported",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dimensions(png: &[u8]) -> (u32, u32) {
        image::load_from_memory(png)
            .unwrap()
            .to_rgba8()
            .dimensions()
    }

    fn pixel(png: &[u8], x: u32, y: u32) -> [u8; 4] {
        image::load_from_memory(png)
            .unwrap()
            .to_rgba8()
            .get_pixel(x, y)
            .0
    }

    #[test]
    fn renders_to_the_thumbnail_size_keeping_the_ratio() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="12">
            <rect width="24" height="12" fill="red"/></svg>"#;
        let png = render(svg).unwrap();

        assert_eq!(dimensions(&png), (300, 150));
        assert_eq!(pixel(&png, 150, 75), [255, 0, 0, 255]);
    }

    #[test]
    fn a_huge_view_box_still_gives_a_small_thumbnail() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10000000" height="5000000"
            viewBox="0 0 10000000 5000000"><circle cx="5000000" cy="2500000" r="2000000"/></svg>"#;

        assert_eq!(dimensions(&render(svg).unwrap()), (300, 150));
    }

    #[test]
    fn a_needle_thin_svg_keeps_one_pixel() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="1"/>"#;

        assert_eq!(dimensions(&render(svg).unwrap()), (300, 1));
    }

    #[test]
    fn scripts_and_external_images_are_never_loaded() {
        let dir = std::env::temp_dir().join(format!("plico-svg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let local = dir.join("local.svg");
        std::fs::write(
            &local,
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
                <rect width="10" height="10" fill="lime"/></svg>"#,
        )
        .unwrap();
        let local_url = format!("file://{}", local.display());
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
                width="30" height="10" onload="alert(1)">
                <script>alert(1)</script>
                <image x="0" width="10" height="10" href="{local_url}"/>
                <image x="10" width="10" height="10" xlink:href="{path}"/>
                <image x="20" width="10" height="10" href="http://127.0.0.1:9/x.png"/>
            </svg>"#,
            path = local.display(),
        );

        let png = render(svg.as_bytes()).unwrap();
        std::fs::remove_dir_all(&dir).ok();

        assert_eq!(dimensions(&png), (300, 100));
        for x in [50, 150, 250] {
            assert_eq!(pixel(&png, x, 50)[3], 0, "no image drawn at {x}");
        }
    }

    #[test]
    fn embedded_images_are_refused_too() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <image width="10" height="10" href="data:image/svg+xml;utf8,&lt;svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'&gt;&lt;rect width='10' height='10'/&gt;&lt;/svg&gt;"/>
        </svg>"#;

        assert_eq!(pixel(&render(svg).unwrap(), 150, 150)[3], 0);
    }

    #[test]
    fn not_svg_fails_cleanly() {
        assert!(render(b"not an svg at all").is_err());
        assert!(render(b"<html><body>hi</body></html>").is_err());
        assert!(render(&[0x1f, 0x8b, 0x08, 0x00, 0xff, 0xfe]).is_err());
        assert!(render(br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#).is_ok());
        assert!(
            render(br#"<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0"/>"#).is_err()
        );
    }

    #[test]
    fn parse_errors_do_not_quote_the_file() {
        let err = render(b"<svg xmlns='http://www.w3.org/2000/svg'><secret-tag></other-tag></svg>")
            .unwrap_err();
        let text = format!("{err:#}");

        assert!(!text.contains("secret"), "{text}");
        assert!(!text.contains("other"), "{text}");
    }

    #[test]
    fn deep_nesting_is_refused_without_overflowing_the_stack() {
        let nested = |depth: usize| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{}<rect width="10" height="10"/>{}</svg>"#,
                "<g>".repeat(depth),
                "</g>".repeat(depth),
            )
        };

        assert!(render(nested(100).as_bytes()).is_ok());
        assert!(render(nested(5_000).as_bytes()).is_err());
    }

    #[test]
    fn a_chain_of_uses_stays_bounded() {
        let mut svg = String::from(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><defs><rect id="u0" width="10" height="10"/>"#,
        );
        for level in 1..2_000 {
            svg.push_str(&format!(r##"<use id="u{level}" href="#u{}"/>"##, level - 1));
        }
        svg.push_str(r##"</defs><use href="#u1999"/></svg>"##);

        // usvg flattens the chain; the expectation is only that the thread's stack survives.
        let _ = render(svg.as_bytes());
    }

    fn svg(body: &str) -> Vec<u8> {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">{body}</svg>"#)
            .into_bytes()
    }

    #[test]
    fn small_illustrator_entities_are_accepted() {
        let doc = br#"<?xml version="1.0"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
    <!ENTITY ns_extend "http://ns.adobe.com/Extensibility/1.0/">
    <!ENTITY ns_svg "http://www.w3.org/2000/svg">
]>
<svg xmlns="&ns_svg;" xmlns:x="&ns_extend;" width="10" height="10"><rect width="10" height="10"/></svg>"#;

        assert!(render(doc).is_ok());
    }

    #[test]
    fn an_entity_expansion_bomb_is_refused_before_parsing() {
        let big = "x".repeat(1024 * 1024);
        let doc = format!(
            r#"<!DOCTYPE svg [<!ENTITY a "{big}"><!ENTITY b "{refs}">]>
<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text>{body}</text></svg>"#,
            refs = "&a;".repeat(255),
            body = "&b;".repeat(500),
        );
        let err = render(doc.as_bytes()).unwrap_err();
        assert!(format!("{err}").contains("entities"), "{err}");

        let flat = format!(
            r#"<!DOCTYPE svg [<!ENTITY a "{}">]>
<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text>{}</text></svg>"#,
            "x".repeat(10_000),
            "&a;".repeat(1_000),
        );
        assert!(render(flat.as_bytes()).is_err());

        let external = br#"<!DOCTYPE svg [<!ENTITY a SYSTEM "file:///etc/passwd">]>
<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text>&a;</text></svg>"#;
        assert!(render(external).is_err());
    }

    #[test]
    fn a_huge_pattern_tile_is_refused() {
        let doc = svg(
            r##"<defs><pattern id="p" width="100000" height="100000" patternUnits="userSpaceOnUse">
                <rect width="10" height="10"/></pattern></defs>
                <rect width="100" height="100" fill="url(#p)"/>"##,
        );
        assert!(render(&doc).is_err());

        let small = svg(
            r##"<defs><pattern id="p" width="10" height="10" patternUnits="userSpaceOnUse">
                <rect width="5" height="5" fill="red"/></pattern></defs>
                <rect width="100" height="100" fill="url(#p)"/>"##,
        );
        assert!(render(&small).is_ok());
    }

    #[test]
    fn costly_filters_are_refused() {
        let convolve = format!(
            r#"<feConvolveMatrix order="40" kernelMatrix="{}"/>"#,
            "1 ".repeat(40 * 40)
        );
        for filter in [
            r#"<feTurbulence baseFrequency="0.05" numOctaves="4000000000"/>"#,
            r#"<feMorphology operator="dilate" radius="400"/>"#,
            convolve.as_str(),
        ] {
            let doc = svg(&format!(
                r#"<filter id="f">{filter}</filter><rect width="100" height="100" filter="url(#f)"/>"#
            ));
            assert!(render(&doc).is_err(), "{filter}");
        }

        let blur = svg(
            r#"<filter id="f"><feGaussianBlur stdDeviation="3"/></filter>
            <rect width="50" height="50" filter="url(#f)"/>"#,
        );
        assert!(render(&blur).is_ok());
    }

    #[test]
    fn too_many_dashes_are_refused() {
        let doc =
            svg(r#"<path d="M0 0 L100000 0" stroke="black" stroke-dasharray="0.001 0.001"/>"#);
        assert!(render(&doc).is_err());

        let dashed = svg(r#"<path d="M0 50 L100 50" stroke="black" stroke-dasharray="4 2"/>"#);
        assert!(render(&dashed).is_ok());
    }

    #[test]
    fn many_markers_count_as_nodes() {
        let points: String = (0..60_000)
            .map(|i| format!("{} {} ", i % 100, i / 600))
            .collect();
        let doc = svg(&format!(
            r#"<marker id="m" markerWidth="2" markerHeight="2"><rect width="1" height="1"/><rect width="1" height="1"/></marker>
            <polyline points="{points}" fill="none" stroke="black" marker-mid="url(#m)"/>"#
        ));
        assert!(render(&doc).is_err());
    }

    #[test]
    fn an_exponential_use_bomb_is_refused() {
        let mut svg = String::from(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><defs><rect id="l0" width="1" height="1"/>"#,
        );
        for level in 1..8 {
            svg.push_str(&format!(r#"<g id="l{level}">"#));
            for _ in 0..10 {
                svg.push_str(&format!(r##"<use href="#l{}"/>"##, level - 1));
            }
            svg.push_str("</g>");
        }
        svg.push_str(r##"</defs><use href="#l7"/></svg>"##);

        // 10^7 elements once expanded: past usvg's element limit.
        assert!(render(svg.as_bytes()).is_err());
    }
}
