//! Native DNS-SD through the Windows DNS Client. Plico opens no mDNS socket.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{interval, timeout, Instant, Interval, MissedTickBehavior};
use windows_sys::Win32::Foundation::{DNS_INFO_NO_RECORDS, DNS_REQUEST_PENDING, ERROR_CANCELLED};
use windows_sys::Win32::NetworkManagement::Dns::{
    DnsFree, DnsFreeRecordList, DnsServiceBrowse, DnsServiceBrowseCancel,
    DnsServiceConstructInstance, DnsServiceDeRegister, DnsServiceFreeInstance, DnsServiceRegister,
    DnsServiceRegisterCancel, DnsServiceResolve, DnsServiceResolveCancel,
    DNS_QUERY_REQUEST_VERSION1, DNS_RECORDW, DNS_SERVICE_BROWSE_REQUEST, DNS_SERVICE_CANCEL,
    DNS_SERVICE_INSTANCE, DNS_SERVICE_REGISTER_REQUEST, DNS_SERVICE_RESOLVE_REQUEST, DNS_TYPE_PTR,
    IP6_ADDRESS,
};

use super::{instance_key, Discovery, Event, MAX_ENDPOINTS, SERVICE, VERSION};
use crate::core::sync::LockExt;
use crate::lan::listener::{eligible, read_interfaces};

const PENDING: u32 = DNS_REQUEST_PENDING as u32;
const MAX_RESOLVES: usize = 4;
const MAX_RECORDS: usize = 64;
const CALLBACK_CAPACITY: usize = 128;
const RESOLVE_WAIT: Duration = Duration::from_secs(3);
const RESOLVE_INTERVAL: Duration = Duration::from_secs(10);
// Keep enough time for a complete rotation of the bounded resolve queue. A PTR refresh
// cannot keep stale addresses or version data alive if the DNS Client stops resolving them.
const RESOLVED_TTL: Duration = Duration::from_secs(45);
// The DNS Client took 800 ms in the feasibility run. Startup is independently cancellable.
const REGISTER_WAIT: Duration = Duration::from_secs(5);
const DEREGISTER_WAIT: Duration = Duration::from_millis(1_250);

#[derive(Debug)]
enum NativeEvent {
    Ptr { instance: String, ttl: u32 },
    Resolved { token: usize, record: Resolved },
    Status(u32),
}

#[derive(Debug)]
struct Resolved {
    version_ok: bool,
    addresses: Vec<SocketAddr>,
}

// The native API treats pQueryContext as an opaque value. Use a unique integer token,
// never a dereferenceable pointer. The operation owns the registry entry and removes it
// exactly once on drop. A late callback either holds its own Sender clone or finds no entry.
static CALLBACKS: LazyLock<Mutex<HashMap<usize, mpsc::Sender<NativeEvent>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_TOKEN: AtomicUsize = AtomicUsize::new(1);

struct Ticket(usize);

impl Ticket {
    fn new(tx: &mpsc::Sender<NativeEvent>) -> Self {
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        CALLBACKS.lock_or_recover().insert(token, tx.clone());
        Self(token)
    }

    fn context(&self) -> *mut c_void {
        ptr::without_provenance_mut(self.0)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        CALLBACKS.lock_or_recover().remove(&self.0);
    }
}

/// Drops events under contention or a full queue. The DNS Client thread never waits for Plico.
fn callback_sender(context: *const c_void) -> Option<mpsc::Sender<NativeEvent>> {
    CALLBACKS.try_lock().ok()?.get(&context.addr()).cloned()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Reads a DNS string with a limit on the UTF-16 code units copied.
///
/// Safety: the pointer is null or a NUL-terminated native DNS string.
unsafe fn read_wide(value: *const u16, max: usize) -> Option<String> {
    if value.is_null() {
        return None;
    }
    for length in 0..=max {
        // SAFETY: Each step follows a non-NUL character in the native string.
        if unsafe { *value.add(length) } == 0 {
            // SAFETY: The prefix through length was checked above.
            return String::from_utf16(unsafe { std::slice::from_raw_parts(value, length) }).ok();
        }
    }
    None
}

unsafe extern "system" fn on_status(
    status: u32,
    context: *const c_void,
    instance: *const DNS_SERVICE_INSTANCE,
) {
    if let Some(tx) = callback_sender(context) {
        let _ = tx.try_send(NativeEvent::Status(status));
    }
    // SAFETY: A non-null completion result is an owned native copy.
    if !instance.is_null() {
        unsafe { DnsServiceFreeInstance(instance) };
    }
}

unsafe extern "system" fn on_browse(
    status: u32,
    context: *const c_void,
    records: *const DNS_RECORDW,
) {
    if let Some(tx) = callback_sender(context) {
        if status == 0 {
            // SAFETY: The callback owns the native list for its duration.
            unsafe { queue_ptrs(records, &tx) };
        } else if status != ERROR_CANCELLED && status != DNS_INFO_NO_RECORDS as u32 {
            let _ = tx.try_send(NativeEvent::Status(status));
        }
    }
    if !records.is_null() {
        // SAFETY: The callback transfers ownership of this list to the caller.
        unsafe { DnsFree(records.cast(), DnsFreeRecordList) };
    }
}

/// Copies only bounded, relevant PTRs before releasing the native record list.
///
/// Safety: records is null or a pointer to a valid DNS Client result list.
unsafe fn queue_ptrs(mut records: *const DNS_RECORDW, tx: &mpsc::Sender<NativeEvent>) {
    for _ in 0..MAX_RECORDS {
        // SAFETY: Every non-null pointer is a node in the native list.
        let Some(record) = (unsafe { records.as_ref() }) else {
            break;
        };
        records = record.pNext;
        if record.wType != DNS_TYPE_PTR {
            continue;
        }
        // SAFETY: The record type above selects this union field.
        let target = unsafe { read_wide(record.Data.PTR.pNameHost, 255) };
        let Some(instance) = target.as_deref().and_then(instance_key) else {
            continue;
        };
        if tx
            .try_send(NativeEvent::Ptr {
                instance,
                ttl: record.dwTtl,
            })
            .is_err()
        {
            break;
        }
    }
}

unsafe extern "system" fn on_resolve(
    status: u32,
    context: *const c_void,
    instance: *const DNS_SERVICE_INSTANCE,
) {
    if status == 0 {
        if let Some((tx, instance)) = callback_sender(context).zip(unsafe { instance.as_ref() }) {
            // SAFETY: The callback's native instance and fields are valid until freed below.
            let record = unsafe { parse_instance(instance) };
            let _ = tx.try_send(NativeEvent::Resolved {
                token: context.addr(),
                record,
            });
        }
    }
    if !instance.is_null() {
        // SAFETY: The callback owns the returned instance even on failure.
        unsafe { DnsServiceFreeInstance(instance) };
    }
}

/// Copies the supported TXT version and at most one socket address per address family.
///
/// Safety: instance and its non-null fields are a valid DNS Client result.
unsafe fn parse_instance(instance: &DNS_SERVICE_INSTANCE) -> Resolved {
    let mut version_ok = false;
    if !instance.keys.is_null() && !instance.values.is_null() {
        for index in 0..instance.dwPropertyCount.min(32) as usize {
            // SAFETY: Both arrays contain dwPropertyCount native strings.
            let key = unsafe { read_wide(*instance.keys.add(index), 63) };
            if key
                .as_deref()
                .is_some_and(|key| key.eq_ignore_ascii_case("v"))
            {
                let value = unsafe { read_wide(*instance.values.add(index), 1) };
                version_ok = value.as_deref() == Some(VERSION);
                break;
            }
        }
    }

    let mut addresses = Vec::new();
    if let Some(ip) = unsafe { instance.ip4Address.as_ref() } {
        addresses.push(SocketAddr::from((
            Ipv4Addr::from(ip.to_ne_bytes()),
            instance.wPort,
        )));
    }
    if let Some(ip) = unsafe { instance.ip6Address.as_ref() } {
        // SAFETY: All IP6_ADDRESS views contain the same 16 network-order bytes.
        let address = Ipv6Addr::from(unsafe { ip.IP6Byte });
        let index = if address.is_unicast_link_local() {
            instance.dwInterfaceIndex
        } else {
            0
        };
        addresses.push(SocketAddr::V6(SocketAddrV6::new(
            address,
            instance.wPort,
            0,
            index,
        )));
    }
    Resolved {
        version_ok,
        addresses,
    }
}

struct Operation {
    ticket: Ticket,
    cancel: Box<DNS_SERVICE_CANCEL>,
    kind: Kind,
    active: bool,
    // These allocations stay stable through the call and until cancellation.
    name: Vec<u16>,
}

#[derive(Clone, Copy)]
enum Kind {
    Browse,
    Resolve,
    Register,
}

impl Operation {
    fn new(tx: &mpsc::Sender<NativeEvent>, kind: Kind, name: &str) -> Self {
        Self {
            ticket: Ticket::new(tx),
            cancel: Box::default(),
            kind,
            active: false,
            name: wide(name),
        }
    }

    /// The cancel handle is valid only for a native operation that returned pending.
    fn started(&mut self, status: u32) -> anyhow::Result<()> {
        self.active = status == PENDING;
        anyhow::ensure!(self.active, "DNS-SD operation could not start ({status})");
        Ok(())
    }
}

// SAFETY: A worker exclusively owns the opaque cancellation handle. DNS Client callbacks
// use the separate token registry and never access this Rust object.
unsafe impl Send for Operation {}

impl Drop for Operation {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        // SAFETY: This is the original handle for the successful start of the chosen operation.
        unsafe {
            match self.kind {
                Kind::Browse => {
                    DnsServiceBrowseCancel(self.cancel.as_ref());
                }
                Kind::Resolve => {
                    DnsServiceResolveCancel(self.cancel.as_ref());
                }
                Kind::Register => {
                    DnsServiceRegisterCancel(self.cancel.as_ref());
                }
            }
        }
    }
}

struct Registration {
    instance: *mut DNS_SERVICE_INSTANCE,
    interface_index: u32,
}

impl Registration {
    /// Constructs the native copy for one eligible interface. Windows accepts one IP per family.
    fn new(label: &str, port: u16, interfaces: &[if_addrs::Interface]) -> anyhow::Result<Self> {
        let usable = |interface: &&if_addrs::Interface| {
            eligible(interface) && interface.index.is_some_and(|index| index != 0)
        };
        let primary = interfaces
            .iter()
            .filter(usable)
            .find(|iface| iface.ip().is_ipv4())
            .or_else(|| interfaces.iter().find(usable))
            .ok_or_else(|| anyhow::anyhow!("no eligible interface for DNS-SD"))?;
        let interface_index = primary
            .index
            .filter(|index| *index != 0)
            .ok_or_else(|| anyhow::anyhow!("eligible DNS-SD interface has no index"))?;
        let mut ipv4 = None;
        let mut ipv6 = None;
        for iface in interfaces
            .iter()
            .filter(usable)
            .filter(|iface| iface.name == primary.name)
        {
            match iface.ip() {
                IpAddr::V4(ip) => {
                    ipv4.get_or_insert(u32::from_ne_bytes(ip.octets()));
                }
                IpAddr::V6(ip) => {
                    ipv6.get_or_insert(IP6_ADDRESS {
                        IP6Byte: ip.octets(),
                    });
                }
            }
        }

        let fullname = wide(&format!("{label}.{}", SERVICE.trim_end_matches('.')));
        let host = wide(&format!("{label}.local"));
        let key = wide("v");
        let value = wide(VERSION);
        let keys = [key.as_ptr()];
        let values = [value.as_ptr()];
        // SAFETY: All arguments are valid native inputs, copied by the constructor.
        let instance = unsafe {
            DnsServiceConstructInstance(
                fullname.as_ptr(),
                host.as_ptr(),
                ipv4.as_ref().map_or(ptr::null(), ptr::from_ref),
                ipv6.as_ref().map_or(ptr::null(), ptr::from_ref),
                port,
                0,
                0,
                1,
                keys.as_ptr(),
                values.as_ptr(),
            )
        };
        anyhow::ensure!(
            !instance.is_null(),
            "DNS-SD could not construct an announcement"
        );
        Ok(Self {
            instance,
            interface_index,
        })
    }

    fn request(&self, context: *mut c_void) -> DNS_SERVICE_REGISTER_REQUEST {
        DNS_SERVICE_REGISTER_REQUEST {
            Version: DNS_QUERY_REQUEST_VERSION1,
            InterfaceIndex: self.interface_index,
            pServiceInstance: self.instance,
            pRegisterCompletionCallback: Some(on_status),
            pQueryContext: context,
            ..Default::default()
        }
    }

    fn deregister(&self, context: *mut c_void) -> u32 {
        // SAFETY: The native instance and request remain valid for the call; completion owns
        // a native copy and carries only an opaque token. Deregister requires a null cancel.
        unsafe { DnsServiceDeRegister(&self.request(context), ptr::null_mut()) }
    }
}

// SAFETY: The registration exclusively owns the constructed instance. DNS Client calls receive
// it as read-only data and their completion delivers a separate owned instance.
unsafe impl Send for Registration {}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: This is the one instance returned by the constructor.
        unsafe { DnsServiceFreeInstance(self.instance) };
    }
}

struct Candidate {
    expires: Instant,
    resolved_until: Instant,
    next_resolve: Instant,
    active: Option<Resolve>,
    addresses: HashSet<SocketAddr>,
}

struct Resolve {
    query: Operation,
    deadline: Instant,
    addresses: HashSet<SocketAddr>,
}

pub(super) struct DnsSd {
    tx: mpsc::Sender<NativeEvent>,
    rx: mpsc::Receiver<NativeEvent>,
    tick: Interval,
    own: String,
    registration: Option<Registration>,
    browser: Option<Operation>,
    names: HashMap<String, Candidate>,
    full_logged: bool,
}

impl DnsSd {
    pub(super) fn new() -> Self {
        let (tx, rx) = mpsc::channel(CALLBACK_CAPACITY);
        let mut tick = interval(Duration::from_millis(250));
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        Self {
            tx,
            rx,
            tick,
            own: String::new(),
            registration: None,
            browser: None,
            names: HashMap::new(),
            full_logged: false,
        }
    }

    /// Caps native resolves independently of the delivery handshake limit.
    fn resolve_due(&mut self, now: Instant) {
        self.names.retain(|_, candidate| candidate.expires > now);
        for candidate in self.names.values_mut() {
            if candidate
                .active
                .as_ref()
                .is_some_and(|active| active.deadline <= now)
            {
                candidate.active = None;
            }
        }
        let active = self
            .names
            .values()
            .filter(|candidate| candidate.active.is_some())
            .count();
        if active == MAX_RESOLVES {
            return;
        }
        let mut due: Vec<_> = self
            .names
            .iter_mut()
            .filter(|(_, candidate)| candidate.next_resolve <= now)
            .collect();
        due.sort_unstable_by_key(|(_, candidate)| candidate.next_resolve);
        for (instance, candidate) in due.into_iter().take(MAX_RESOLVES - active) {
            let fullname = format!("{instance}.{}", SERVICE.trim_end_matches('.'));
            let mut query = Operation::new(&self.tx, Kind::Resolve, &fullname);
            let request = DNS_SERVICE_RESOLVE_REQUEST {
                Version: DNS_QUERY_REQUEST_VERSION1,
                QueryName: query.name.as_mut_ptr(),
                pResolveCompletionCallback: Some(on_resolve),
                pQueryContext: query.ticket.context(),
                ..Default::default()
            };
            // SAFETY: The operation owns the native name, token and stable cancel storage.
            let status = unsafe { DnsServiceResolve(&request, query.cancel.as_mut()) };
            candidate.next_resolve = now + RESOLVE_INTERVAL;
            if query.started(status as u32).is_ok() {
                candidate.active = Some(Resolve {
                    query,
                    deadline: now + RESOLVE_WAIT,
                    addresses: HashSet::new(),
                });
            } else {
                log::debug!("LAN DNS-SD resolve could not start ({status})");
            }
        }
    }

    /// PTRs refresh expiry. Only the matching live resolve can change an endpoint.
    fn event(&mut self, event: NativeEvent, now: Instant) -> anyhow::Result<Option<Event>> {
        match event {
            NativeEvent::Status(status) => anyhow::bail!("DNS-SD browse failed ({status})"),
            NativeEvent::Ptr { instance, ttl } => {
                if instance == self.own {
                    return Ok(None);
                }
                if ttl == 0 {
                    self.names.remove(&instance);
                    return Ok(Some(Event::Goodbye(instance)));
                }
                let expires = now + Duration::from_secs(ttl.into());
                if let Some(candidate) = self.names.get_mut(&instance) {
                    candidate.expires = expires;
                    let valid_until = expires.min(candidate.resolved_until);
                    if !candidate.addresses.is_empty() && valid_until > now {
                        return Ok(Some(Event::Resolved {
                            instance,
                            version_ok: true,
                            addresses: candidate.addresses.iter().copied().collect(),
                            ttl: Some(valid_until - now),
                        }));
                    }
                } else if self.names.len() < MAX_ENDPOINTS {
                    self.names.insert(
                        instance,
                        Candidate {
                            expires,
                            resolved_until: now,
                            next_resolve: now,
                            active: None,
                            addresses: HashSet::new(),
                        },
                    );
                } else if !self.full_logged {
                    log::debug!("LAN DNS-SD candidate table reached capacity");
                    self.full_logged = true;
                }
                Ok(None)
            }
            NativeEvent::Resolved { token, record } => {
                let Some((instance, candidate)) =
                    self.names.iter_mut().find_map(|(instance, candidate)| {
                        let active = candidate.active.as_ref()?;
                        (candidate.expires > now && active.query.ticket.0 == token)
                            .then_some((instance, candidate))
                    })
                else {
                    return Ok(None);
                };
                let Some(active) = &mut candidate.active else {
                    return Ok(None);
                };
                if !record.version_ok {
                    if active.addresses.is_empty() {
                        candidate.addresses.clear();
                        return Ok(Some(Event::Goodbye(instance.clone())));
                    }
                    return Ok(None);
                }
                // A native resolve can report more than one interface for the same instance.
                for address in record.addresses {
                    if active.addresses.len() == MAX_ENDPOINTS {
                        break;
                    }
                    active.addresses.insert(address);
                }
                candidate.addresses.clone_from(&active.addresses);
                candidate.resolved_until = now + RESOLVED_TTL;
                Ok(Some(Event::Resolved {
                    instance: instance.clone(),
                    version_ok: true,
                    addresses: candidate.addresses.iter().copied().collect(),
                    ttl: Some(candidate.expires.min(candidate.resolved_until) - now),
                }))
            }
        }
    }
}

impl Discovery for DnsSd {
    async fn announce(&mut self, instance: &str, port: u16) -> anyhow::Result<()> {
        let interfaces = read_interfaces().await?;
        let registration = Registration::new(instance, port, &interfaces)?;
        let (tx, mut rx) = mpsc::channel(1);
        let mut operation = Operation::new(&tx, Kind::Register, "");
        // SAFETY: The worker keeps the instance, token and cancel storage alive until completion.
        let status = unsafe {
            DnsServiceRegister(
                &registration.request(operation.ticket.context()),
                operation.cancel.as_mut(),
            )
        };
        operation.started(status)?;
        // Store before awaiting so cancellation during startup also withdraws the registration.
        self.registration = Some(registration);
        let event = timeout(REGISTER_WAIT, rx.recv()).await?;
        operation.active = false;
        anyhow::ensure!(
            matches!(event, Some(NativeEvent::Status(0))),
            "DNS-SD registration failed: {event:?}"
        );

        self.own = instance.to_owned();
        let mut query = Operation::new(&self.tx, Kind::Browse, SERVICE.trim_end_matches('.'));
        let mut request = DNS_SERVICE_BROWSE_REQUEST {
            Version: DNS_QUERY_REQUEST_VERSION1,
            QueryName: query.name.as_ptr(),
            pQueryContext: query.ticket.context(),
            ..Default::default()
        };
        request.Anonymous.pBrowseCallback = Some(on_browse);
        // SAFETY: The query name, token and cancel handle remain owned by the browse operation.
        let status = unsafe { DnsServiceBrowse(&request, query.cancel.as_mut()) };
        query.started(status as u32)?;
        self.browser = Some(query);
        Ok(())
    }

    async fn browse(&mut self) -> anyhow::Result<Option<Event>> {
        loop {
            tokio::select! {
                biased;
                _ = self.tick.tick() => self.resolve_due(Instant::now()),
                event = self.rx.recv() => {
                    let Some(event) = event else { return Ok(None) };
                    if let Some(event) = self.event(event, Instant::now())? {
                        return Ok(Some(event));
                    }
                }
            }
        }
    }

    async fn withdraw(&mut self) {
        let Some(registration) = self.registration.take() else {
            return;
        };
        let (tx, mut rx) = mpsc::channel(1);
        let ticket = Ticket::new(&tx);
        let status = registration.deregister(ticket.context());
        if status != PENDING {
            log::debug!("LAN DNS-SD deregistration could not start ({status})");
            return;
        }
        if !matches!(
            timeout(DEREGISTER_WAIT, rx.recv()).await,
            Ok(Some(NativeEvent::Status(0)))
        ) {
            log::debug!("LAN DNS-SD deregistration was not confirmed");
        }
    }

    fn shutdown(&mut self) {
        self.browser = None;
        self.names.clear();
    }
}

impl Drop for DnsSd {
    fn drop(&mut self) {
        if let Some(registration) = self.registration.take() {
            registration.deregister(ptr::null_mut());
        }
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::NetworkManagement::Dns::DNS_PTR_DATAW;

    #[test]
    fn native_ptr_callback_handoff_is_bounded_and_preserves_goodbye() {
        let (tx, mut rx) = mpsc::channel(1);
        let mut target = wide("P123._plico._tcp.local.");
        let mut record = DNS_RECORDW {
            wType: DNS_TYPE_PTR,
            dwTtl: 0,
            ..Default::default()
        };
        record.Data.PTR = DNS_PTR_DATAW {
            pNameHost: target.as_mut_ptr(),
        };
        // SAFETY: A single synthetic native record with a live NUL-terminated name.
        unsafe {
            queue_ptrs(&record, &tx);
            queue_ptrs(&record, &tx);
        }
        assert!(
            matches!(rx.try_recv(), Ok(NativeEvent::Ptr { instance, ttl: 0 }) if instance == "p123")
        );
        assert!(rx.try_recv().is_err());

        let ticket = Ticket::new(&tx);
        let token = ticket.context();
        assert!(callback_sender(token).is_some());
        drop(ticket);
        assert!(callback_sender(token).is_none());
    }

    #[tokio::test]
    async fn repeated_ptrs_cannot_keep_a_stale_resolution_alive() {
        let mut backend = DnsSd::new();
        let start = Instant::now();
        let ptr = || NativeEvent::Ptr {
            instance: "peer".to_owned(),
            ttl: 120,
        };
        assert!(backend.event(ptr(), start).unwrap().is_none());
        let candidate = backend.names.get_mut("peer").unwrap();
        candidate
            .addresses
            .insert("192.0.2.5:4680".parse().unwrap());
        candidate.resolved_until = start + RESOLVED_TTL;

        let near_expiry = start + RESOLVED_TTL - Duration::from_secs(1);
        assert!(matches!(
            backend.event(ptr(), near_expiry).unwrap(),
            Some(Event::Resolved { ttl: Some(ttl), .. }) if ttl == Duration::from_secs(1)
        ));
        assert!(backend
            .event(ptr(), start + RESOLVED_TTL)
            .unwrap()
            .is_none());
    }

    #[test]
    fn native_resolve_preserves_network_order_version_and_ipv6_zone() {
        let mut key = wide("V");
        let mut value = wide("1");
        let mut keys = [key.as_mut_ptr()];
        let mut values = [value.as_mut_ptr()];
        let mut ipv4 = u32::from_ne_bytes([192, 0, 2, 5]);
        let mut ipv6 = IP6_ADDRESS {
            IP6Byte: "fe80::100".parse::<Ipv6Addr>().unwrap().octets(),
        };
        let instance = DNS_SERVICE_INSTANCE {
            ip4Address: &mut ipv4,
            ip6Address: &mut ipv6,
            wPort: 4680,
            dwInterfaceIndex: 5,
            dwPropertyCount: 1,
            keys: keys.as_mut_ptr(),
            values: values.as_mut_ptr(),
            ..Default::default()
        };
        // SAFETY: The synthetic instance points only to live buffers above.
        let parsed = unsafe { parse_instance(&instance) };
        assert!(parsed.version_ok);
        assert_eq!(
            parsed.addresses,
            [
                "192.0.2.5:4680".parse().unwrap(),
                "[fe80::100%5]:4680".parse().unwrap()
            ]
        );
    }
}
