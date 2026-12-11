//! Throwaway LAN feasibility probe for Plico (spike branch only, never shipped).
//!
//! Advertises `_plico._tcp` with an opaque instance name, listens on an ephemeral TCP port,
//! browses for other probes and for common services of other devices, then tries TCP to each.
//! Everything goes to a log file (`PLICO_PROBE_LOG`, default in the temp dir); no clipboard data.
//!
//! Environment:
//! - `PLICO_PROBE_SECS` run time (default 60);
//! - `PLICO_PROBE_DISCOVERY` `native` (Windows DNS Client, default on Windows) or `mdns-sd`;
//! - `PLICO_PROBE_LISTEN=0` send-only: no TCP listener and no announcement, browse only;
//! - `PLICO_PROBE_IP` IPv4 to announce with the native backend (default: first LAN address);
//! - `PLICO_PROBE_CONNECT` comma-separated `ip:port` to try directly.

#[cfg(windows)]
mod native_dnssd;

use std::{
    collections::HashSet,
    fs::OpenOptions,
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        mpsc::{self, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use mdns_sd::{DaemonEvent, ServiceDaemon, ServiceEvent, ServiceInfo};

/// One resolved service instance, from either discovery backend.
pub struct Resolved {
    pub fullname: String,
    pub host: String,
    pub port: u16,
    pub addrs: Vec<IpAddr>,
    pub service: String,
    pub interface: u32,
}

/// What discovery reports back to the main loop.
pub enum Event {
    Log(String),
    Resolved(Resolved),
}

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

/// Lower-case name without the trailing dot, to compare names from both backends.
pub fn normalize(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

/// First private IPv4 of a physical-looking interface (skips loopback and Hyper-V switches).
fn lan_ipv4() -> Option<Ipv4Addr> {
    if let Some(ip) = std::env::var("PLICO_PROBE_IP")
        .ok()
        .and_then(|value| value.parse().ok())
    {
        return Some(ip);
    }
    if_addrs::get_if_addrs()
        .ok()?
        .into_iter()
        .filter(|iface| !iface.is_loopback() && !iface.name.starts_with("vEthernet"))
        .find_map(|iface| match iface.ip() {
            IpAddr::V4(ip) if ip.is_private() => Some(ip),
            _ => None,
        })
}

/// Starts the `mdns-sd` backend; returns the daemon to shut down at the end.
fn start_mdns_sd(
    tx: &Sender<Event>,
    instance: &str,
    port: Option<u16>,
    deadline: Instant,
) -> Option<ServiceDaemon> {
    let daemon = match ServiceDaemon::new() {
        Ok(daemon) => daemon,
        Err(err) => {
            let _ = tx.send(Event::Log(format!("mdns daemon failed: {err}")));
            return None;
        }
    };
    if let Ok(monitor) = daemon.monitor() {
        let tx = tx.clone();
        thread::spawn(move || {
            while let Ok(event) = monitor.recv() {
                if let DaemonEvent::Error(err) = event {
                    let _ = tx.send(Event::Log(format!("mdns error: {err}")));
                }
            }
        });
    }
    if let Some(port) = port {
        let host = format!("p{instance}.local.");
        match ServiceInfo::new(SERVICE, instance, &host, "", port, &[("v", "0")][..]) {
            Ok(info) => {
                let fullname = info.get_fullname().to_string();
                let line = match daemon.register(info.enable_addr_auto()) {
                    Ok(()) => format!("registered {fullname}"),
                    Err(err) => format!("register failed: {err}"),
                };
                let _ = tx.send(Event::Log(line));
            }
            Err(err) => {
                let _ = tx.send(Event::Log(format!("service info failed: {err}")));
            }
        }
    }
    for ty in std::iter::once(&SERVICE).chain(OTHER_SERVICES) {
        let receiver = match daemon.browse(ty) {
            Ok(receiver) => receiver,
            Err(err) => {
                let _ = tx.send(Event::Log(format!("browse {ty} failed: {err}")));
                continue;
            }
        };
        let tx = tx.clone();
        thread::spawn(move || {
            while Instant::now() < deadline {
                let Ok(event) = receiver.recv_timeout(Duration::from_millis(200)) else {
                    continue;
                };
                let ServiceEvent::ServiceResolved(service) = event else {
                    continue;
                };
                let _ = tx.send(Event::Resolved(Resolved {
                    fullname: normalize(service.get_fullname()),
                    host: service.get_hostname().to_string(),
                    port: service.get_port(),
                    addrs: service
                        .get_addresses()
                        .iter()
                        .map(|ip| ip.to_ip_addr())
                        .collect(),
                    service: normalize(&service.ty_domain),
                    interface: 0,
                }));
            }
        });
    }
    Some(daemon)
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
    let backend = std::env::var("PLICO_PROBE_DISCOVERY")
        .unwrap_or_else(|_| if cfg!(windows) { "native" } else { "mdns-sd" }.to_string());
    let listen = std::env::var("PLICO_PROBE_LISTEN").map_or(true, |value| value != "0");
    let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let file: Log = Arc::new(Mutex::new(file));
    log(
        &file,
        start,
        &format!(
            "start, {secs}s, pid {}, discovery {backend}, listen {listen}, exe {:?}",
            std::process::id(),
            std::env::current_exe().unwrap_or_default()
        ),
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

    let mut port = None;
    if listen {
        match TcpListener::bind("0.0.0.0:0") {
            Ok(listener) => {
                let bound = listener.local_addr().map(|addr| addr.port()).unwrap_or(0);
                log(&file, start, &format!("listening on tcp port {bound}"));
                port = Some(bound);
                let file = file.clone();
                thread::spawn(move || serve(listener, file, start));
            }
            Err(err) => {
                log(&file, start, &format!("listen failed: {err}"));
                return;
            }
        }
    }

    for target in std::env::var("PLICO_PROBE_CONNECT")
        .unwrap_or_default()
        .split(',')
    {
        if let Ok(addr) = target.trim().parse::<SocketAddr>() {
            log(
                &file,
                start,
                &format!("direct tcp {addr}: {}", try_connect(addr, true)),
            );
        }
    }

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let instance = format!("{:016x}", nanos ^ (u128::from(std::process::id()) << 64));
    let instance = instance[instance.len() - 16..].to_string();
    let own = normalize(&format!("{instance}.{SERVICE}"));
    let deadline = start + Duration::from_secs(secs);
    let (tx, rx) = mpsc::channel();

    let mut daemon = None;
    #[cfg(windows)]
    let mut registration = None;
    if backend == "native" {
        #[cfg(windows)]
        {
            if let Some(port) = port {
                let ip = lan_ipv4();
                log(&file, start, &format!("native announce ip {ip:?}"));
                registration = native_dnssd::register(
                    tx.clone(),
                    &normalize(SERVICE),
                    &instance,
                    &format!("p{instance}.local"),
                    ip,
                    port,
                );
            }
            for ty in std::iter::once(&SERVICE).chain(OTHER_SERVICES) {
                native_dnssd::browse(tx.clone(), &normalize(ty));
            }
        }
        #[cfg(not(windows))]
        log(&file, start, "native discovery is Windows only");
    } else {
        let _ = lan_ipv4;
        daemon = start_mdns_sd(&tx, &instance, port, deadline);
    }

    let mut seen = HashSet::new();
    let mut other_connects = 0;
    while Instant::now() < deadline {
        let Ok(event) = rx.recv_timeout(Duration::from_millis(200)) else {
            continue;
        };
        let service = match event {
            Event::Log(line) => {
                log(&file, start, &line);
                continue;
            }
            Event::Resolved(service) => service,
        };
        if !seen.insert(service.fullname.clone()) {
            continue;
        }
        let is_self = service.fullname == own;
        log(
            &file,
            start,
            &format!(
                "resolved {} host {} port {} addrs {:?} if {}{}",
                service.fullname,
                service.host,
                service.port,
                service.addrs,
                service.interface,
                if is_self { " (self)" } else { "" }
            ),
        );
        let is_plico = service.service == normalize(SERVICE);
        if is_self {
            continue;
        }
        if !is_plico {
            if other_connects >= MAX_OTHER_CONNECTS {
                continue;
            }
            other_connects += 1;
        }
        for ip in service.addrs.iter().filter(|ip| ip.is_ipv4()) {
            let addr = SocketAddr::new(*ip, service.port);
            log(
                &file,
                start,
                &format!("tcp {addr}: {}", try_connect(addr, is_plico)),
            );
        }
    }

    #[cfg(windows)]
    if let Some(registration) = registration {
        native_dnssd::deregister(&tx, registration);
    }
    if let Some(daemon) = daemon {
        if let Ok(status) = daemon.shutdown() {
            let _ = status.recv_timeout(Duration::from_secs(2));
        }
    }
    while let Ok(Event::Log(line)) = rx.recv_timeout(Duration::from_millis(500)) {
        log(&file, start, &line);
    }
    log(
        &file,
        start,
        &format!("done, {} services resolved", seen.len()),
    );
}
