//! Throwaway LAN feasibility probe for Plico (spike branch only, never shipped).
//!
//! Advertises `_plico._tcp` with an opaque instance name, listens on an ephemeral TCP port,
//! browses for other probes and for common services of other devices, then tries TCP to each.
//! Everything goes to a log file (`PLICO_PROBE_LOG`, default in the temp dir); no clipboard data.

use std::{
    collections::HashSet,
    fs::OpenOptions,
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use mdns_sd::{DaemonEvent, ServiceDaemon, ServiceEvent, ServiceInfo};

const SERVICE: &str = "_plico._tcp.local.";
const OTHER_SERVICES: &[&str] = &[
    "_companion-link._tcp.local.",
    "_airplay._tcp.local.",
    "_googlecast._tcp.local.",
    "_ipp._tcp.local.",
    "_amzn-wplay._tcp.local.",
    "_spotify-connect._tcp.local.",
    "_matter._tcp.local.",
];
const MAX_OTHER_CONNECTS: usize = 6;
const IO_TIMEOUT: Duration = Duration::from_secs(3);

type Log = Arc<Mutex<std::fs::File>>;

/// Appends one timestamped line to the probe log.
fn log(file: &Log, start: Instant, line: &str) {
    if let Ok(mut file) = file.lock() {
        let _ = writeln!(file, "[{:>6.2}s] {line}", start.elapsed().as_secs_f32());
    }
}

/// Tries one TCP connection and, for a Plico probe, one line exchange.
fn try_connect(addr: SocketAddr, hello: bool) -> String {
    let mut stream = match TcpStream::connect_timeout(&addr, IO_TIMEOUT) {
        Ok(stream) => stream,
        Err(err) => return format!("connect failed: {:?} ({err})", err.kind()),
    };
    if !hello {
        return "connected".to_string();
    }
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    if let Err(err) = stream.write_all(b"plico-probe hello\n") {
        return format!("write failed: {err}");
    }
    let mut reply = String::new();
    match BufReader::new(stream.take(64)).read_line(&mut reply) {
        Ok(_) => format!("reply {:?}", reply.trim_end()),
        Err(err) => format!("read failed: {err}"),
    }
}

/// Answers each inbound connection with one line.
fn serve(listener: TcpListener, file: Log, start: Instant) {
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let peer = stream
            .peer_addr()
            .map(|addr| addr.to_string())
            .unwrap_or_default();
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let mut line = String::new();
        let read = stream
            .try_clone()
            .map(|clone| BufReader::new(clone.take(64)).read_line(&mut line));
        let _ = stream.write_all(b"plico-probe ok\n");
        log(
            &file,
            start,
            &format!("inbound from {peer}: {read:?} {:?}", line.trim_end()),
        );
    }
}

fn main() {
    let start = Instant::now();
    let secs = std::env::var("PLICO_PROBE_SECS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(60u64);
    let path = std::env::var("PLICO_PROBE_LOG")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("plico-lan-probe.log"));
    let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let file: Log = Arc::new(Mutex::new(file));
    log(
        &file,
        start,
        &format!("start, {secs}s, pid {}", std::process::id()),
    );

    match if_addrs::get_if_addrs() {
        Ok(ifaces) => {
            for iface in ifaces.iter().filter(|iface| !iface.is_loopback()) {
                log(
                    &file,
                    start,
                    &format!("interface {} {}", iface.name, iface.ip()),
                );
            }
        }
        Err(err) => log(&file, start, &format!("interfaces failed: {err}")),
    }

    let listener = match TcpListener::bind("0.0.0.0:0") {
        Ok(listener) => listener,
        Err(err) => {
            log(&file, start, &format!("listen failed: {err}"));
            return;
        }
    };
    let port = listener.local_addr().map(|addr| addr.port()).unwrap_or(0);
    log(&file, start, &format!("listening on tcp port {port}"));
    {
        let file = file.clone();
        thread::spawn(move || serve(listener, file, start));
    }

    for target in std::env::var("PLICO_PROBE_CONNECT")
        .unwrap_or_default()
        .split(',')
    {
        if let Ok(addr) = target.trim().parse::<SocketAddr>() {
            log(
                &file,
                start,
                &format!("direct tcp {addr}: {}", try_connect(addr, false)),
            );
        }
    }

    let daemon = match ServiceDaemon::new() {
        Ok(daemon) => daemon,
        Err(err) => {
            log(&file, start, &format!("mdns daemon failed: {err}"));
            return;
        }
    };
    if let Ok(monitor) = daemon.monitor() {
        let file = file.clone();
        thread::spawn(move || {
            while let Ok(event) = monitor.recv() {
                if let DaemonEvent::Error(err) = event {
                    log(&file, start, &format!("mdns error: {err}"));
                }
            }
        });
    }

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let instance = format!("{:016x}", nanos ^ (u128::from(std::process::id()) << 64));
    let instance = &instance[instance.len() - 16..];
    let host = format!("p{instance}.local.");
    match ServiceInfo::new(SERVICE, instance, &host, "", port, &[("v", "0")][..]) {
        Ok(info) => {
            let fullname = info.get_fullname().to_string();
            match daemon.register(info.enable_addr_auto()) {
                Ok(()) => log(&file, start, &format!("registered {fullname}")),
                Err(err) => log(&file, start, &format!("register failed: {err}")),
            }
        }
        Err(err) => log(&file, start, &format!("service info failed: {err}")),
    }

    let mut receivers = Vec::new();
    for ty in std::iter::once(&SERVICE).chain(OTHER_SERVICES) {
        match daemon.browse(ty) {
            Ok(receiver) => receivers.push(receiver),
            Err(err) => log(&file, start, &format!("browse {ty} failed: {err}")),
        }
    }

    let own = format!("{instance}.{SERVICE}");
    let mut seen = HashSet::new();
    let mut other_connects = 0;
    let deadline = start + Duration::from_secs(secs);
    while Instant::now() < deadline {
        for receiver in &receivers {
            while let Ok(event) = receiver.try_recv() {
                let ServiceEvent::ServiceResolved(service) = event else {
                    continue;
                };
                let fullname = service.get_fullname().to_string();
                if !seen.insert(fullname.clone()) {
                    continue;
                }
                let addrs: Vec<IpAddr> = service
                    .get_addresses()
                    .iter()
                    .map(|ip| ip.to_ip_addr())
                    .filter(IpAddr::is_ipv4)
                    .collect();
                let is_plico = service.ty_domain == SERVICE;
                log(
                    &file,
                    start,
                    &format!(
                        "resolved {fullname} host {} port {} addrs {addrs:?}{}",
                        service.get_hostname(),
                        service.get_port(),
                        if fullname == own { " (self)" } else { "" }
                    ),
                );
                if is_plico && fullname == own {
                    continue;
                }
                if !is_plico {
                    if other_connects >= MAX_OTHER_CONNECTS {
                        continue;
                    }
                    other_connects += 1;
                }
                for ip in addrs {
                    let addr = SocketAddr::new(ip, service.get_port());
                    log(
                        &file,
                        start,
                        &format!("tcp {addr}: {}", try_connect(addr, is_plico)),
                    );
                }
            }
        }
        thread::sleep(Duration::from_millis(200));
    }

    if let Ok(status) = daemon.shutdown() {
        let _ = status.recv_timeout(Duration::from_secs(2));
    }
    log(
        &file,
        start,
        &format!("done, {} services resolved", seen.len()),
    );
}
