//! Native DNS-SD through the Windows DNS Client. Plico opens no mDNS socket.

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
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

use super::table::oldest_unprotected;
use super::{
    instance_key, Discovery, Event, MutualNames, MAX_ADDRESSES, MAX_DNS_NAME, MAX_ENDPOINTS,
    SERVICE_NAME, VERSION,
};
use crate::core::sync::LockExt;
use crate::lan::interfaces::{Announcement, Snapshot};

const PENDING: u32 = DNS_REQUEST_PENDING as u32;
const MAX_RESOLVES: usize = 4;
const MAX_RECORDS: usize = 64;
const CALLBACK_CAPACITY: usize = 128;
const MAX_TXT_PROPERTIES: u32 = 32;
const MAX_TXT_KEY: usize = 63;
const MAX_VERSION_VALUE: usize = 1;
const RESOLVE_TICK: Duration = Duration::from_millis(250);
const RESOLVE_WAIT: Duration = Duration::from_secs(3);
const RESOLVE_INTERVAL: Duration = Duration::from_secs(10);
// Keep enough time for a complete rotation of the bounded resolve queue. A PTR refresh
// cannot keep stale addresses or version data alive if the DNS Client stops resolving them.
const RESOLVED_TTL: Duration = Duration::from_secs(45);
// The DNS Client took 800 ms in the feasibility run. Startup is independently cancellable.
const REGISTER_WAIT: Duration = Duration::from_secs(5);
const DEREGISTER_WAIT: Duration = Duration::from_millis(1_250);

/// Owned data copied from a DNS Client callback before its native result is released.
#[derive(Debug)]
enum NativeEvent {
    Ptr {
        instance: String,
        ttl: u32,
    },
    Resolved {
        token: usize,
        record: Option<Resolved>,
    },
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
static CALLBACKS: LazyLock<Mutex<HashMap<usize, Callback>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_TOKEN: AtomicUsize = AtomicUsize::new(1);

#[derive(Clone)]
struct Callback {
    tx: mpsc::Sender<NativeEvent>,
    completed: Arc<AtomicBool>,
    overflow: Option<Arc<AtomicBool>>,
}

impl Callback {
    fn send(&self, event: NativeEvent) {
        if self.tx.try_send(event).is_err() {
            if let Some(overflow) = &self.overflow {
                overflow.store(true, Ordering::Release);
            }
        }
    }
}

struct Ticket {
    id: usize,
    completed: Arc<AtomicBool>,
}

impl Ticket {
    fn new(tx: &mpsc::Sender<NativeEvent>, overflow: Option<Arc<AtomicBool>>) -> Self {
        let id = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let completed = Arc::new(AtomicBool::new(false));
        CALLBACKS.lock_or_recover().insert(
            id,
            Callback {
                tx: tx.clone(),
                completed: completed.clone(),
                overflow,
            },
        );
        Self { id, completed }
    }

    fn context(&self) -> *mut c_void {
        ptr::without_provenance_mut(self.id)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        CALLBACKS.lock_or_recover().remove(&self.id);
    }
}

/// Keeps the critical section to one lookup. Channel sends never wait.
fn callback_sender(context: *const c_void) -> Option<Callback> {
    CALLBACKS.lock_or_recover().get(&context.addr()).cloned()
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
        tx.completed.store(true, Ordering::Release);
        tx.send(NativeEvent::Status(status));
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
            if unsafe { queue_ptrs(records, &tx.tx) } {
                if let Some(overflow) = tx.overflow {
                    overflow.store(true, Ordering::Release);
                }
            }
        } else if status != ERROR_CANCELLED && status != DNS_INFO_NO_RECORDS as u32 {
            tx.send(NativeEvent::Status(status));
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
unsafe fn queue_ptrs(mut records: *const DNS_RECORDW, tx: &mpsc::Sender<NativeEvent>) -> bool {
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
        let target = unsafe { read_wide(record.Data.PTR.pNameHost, MAX_DNS_NAME) };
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
            return true;
        }
    }
    false
}

unsafe extern "system" fn on_resolve(
    status: u32,
    context: *const c_void,
    instance: *const DNS_SERVICE_INSTANCE,
) {
    if let Some(callback) = callback_sender(context) {
        // Resolve completion is treated as one-shot. Mark it even if the event queue fills.
        callback.completed.store(true, Ordering::Release);
        let record = if status == 0 {
            // SAFETY: A non-null native result and its fields live until freed below.
            unsafe { instance.as_ref().map(|instance| parse_instance(instance)) }
        } else {
            None
        };
        callback.send(NativeEvent::Resolved {
            token: context.addr(),
            record,
        });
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
        for index in 0..instance.dwPropertyCount.min(MAX_TXT_PROPERTIES) as usize {
            // SAFETY: Both arrays contain dwPropertyCount native strings.
            let key = unsafe { read_wide(*instance.keys.add(index), MAX_TXT_KEY) };
            if key
                .as_deref()
                .is_some_and(|key| key.eq_ignore_ascii_case("v"))
            {
                // SAFETY: The matching value pointer belongs to the same native TXT arrays.
                let value = unsafe { read_wide(*instance.values.add(index), MAX_VERSION_VALUE) };
                version_ok = value.as_deref() == Some(VERSION);
                break;
            }
        }
    }

    let mut addresses = Vec::new();
    // SAFETY: The caller guarantees that non-null native address fields are valid.
    if let Some(ip) = unsafe { instance.ip4Address.as_ref() } {
        addresses.push(SocketAddr::from((
            Ipv4Addr::from(ip.to_ne_bytes()),
            instance.wPort,
        )));
    }
    // SAFETY: The caller guarantees that non-null native address fields are valid.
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

/// Owns the token and cancellation storage. Register and resolve are treated as one-shot
/// completions; their callbacks mark the ticket before queuing the result. W3 verifies that
/// the DNS Client completes a resolve once. Browse stays pending until cancelled.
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
    fn new(
        tx: &mpsc::Sender<NativeEvent>,
        kind: Kind,
        name: Option<&str>,
        overflow: Option<Arc<AtomicBool>>,
    ) -> Self {
        Self {
            ticket: Ticket::new(tx, overflow),
            cancel: Box::default(),
            kind,
            active: false,
            name: name.map_or_else(Vec::new, wide),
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
        if !self.active || self.ticket.completed.load(Ordering::Acquire) {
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
    announcement: Announcement,
    requests: Option<Box<RegistrationRequests>>,
    free_instance: bool,
}

struct RegistrationRequests {
    start: DNS_SERVICE_REGISTER_REQUEST,
    stop: DNS_SERVICE_REGISTER_REQUEST,
}

impl Registration {
    /// Constructs stable register and deregister requests for one eligible interface.
    fn new(
        label: &str,
        port: u16,
        announcement: Announcement,
        context: *mut c_void,
    ) -> anyhow::Result<Self> {
        let ipv4 = announcement.v4.map(|ip| u32::from_ne_bytes(ip.octets()));
        let ipv6 = announcement.v6.map(|ip| IP6_ADDRESS {
            IP6Byte: ip.octets(),
        });
        let fullname = wide(&format!("{label}.{SERVICE_NAME}"));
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
        let request = DNS_SERVICE_REGISTER_REQUEST {
            Version: DNS_QUERY_REQUEST_VERSION1,
            InterfaceIndex: announcement.index,
            pServiceInstance: instance,
            pRegisterCompletionCallback: Some(on_status),
            pQueryContext: context,
            ..Default::default()
        };
        Ok(Self {
            announcement,
            requests: Some(Box::new(RegistrationRequests {
                start: request,
                stop: request,
            })),
            free_instance: true,
        })
    }

    fn register(&mut self, cancel: &mut DNS_SERVICE_CANCEL) -> u32 {
        let Some(requests) = &self.requests else {
            return 0;
        };
        // SAFETY: The request and instance have stable storage while the API owns the operation.
        let status = unsafe { DnsServiceRegister(&requests.start, cancel) };
        self.free_instance = status != PENDING;
        status
    }

    fn deregister(&mut self, context: *mut c_void) -> u32 {
        let Some(requests) = &mut self.requests else {
            return 0;
        };
        requests.stop.pQueryContext = context;
        // SAFETY: Both request records and their instance remain live until confirmation.
        unsafe { DnsServiceDeRegister(&requests.stop, ptr::null_mut()) }
    }
}

// SAFETY: The registration exclusively owns the native request storage and instance. Callbacks
// use opaque tokens and receive a separate instance copy, per the API contract to verify in W3.
unsafe impl Send for Registration {}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Some(requests) = self.requests.take() {
            if self.free_instance {
                // SAFETY: No unconfirmed native operation can still use the instance.
                unsafe { DnsServiceFreeInstance(requests.start.pServiceInstance) };
            } else {
                // Keep both requests and their instance alive if deregistration was unconfirmed.
                // W3 verifies when the DNS Client copies this storage.
                std::mem::forget(requests);
            }
        }
    }
}

/// A browsed PTR with independently expiring resolved addresses.
struct Candidate {
    expires: Instant,
    learned: Instant,
    next_resolve: Instant,
    active: Option<Resolve>,
    addresses: HashMap<SocketAddr, Instant>,
}

impl Candidate {
    /// Keeps the instance through its last live address. The resolve tick emits removals
    /// for individual addresses without expiring the remaining endpoints.
    fn event(&self, instance: String, now: Instant) -> Option<Event> {
        let deadline = self.addresses.values().copied().max()?.min(self.expires);
        Some(Event::Resolved {
            instance,
            version_ok: true,
            addresses: self.addresses.keys().copied().collect(),
            ttl: Some(deadline.saturating_duration_since(now)),
        })
    }
}

/// A pending one-shot lookup with its native cancellation deadline.
struct Resolve {
    query: Operation,
    deadline: Instant,
}

/// Windows DNS-SD registration and the bounded native browse/resolve state.
pub(super) struct DnsSd {
    tx: mpsc::Sender<NativeEvent>,
    rx: mpsc::Receiver<NativeEvent>,
    tick: Interval,
    own: String,
    registration: Option<Registration>,
    browser: Option<Operation>,
    names: HashMap<String, Candidate>,
    mutual: MutualNames,
    overflow: Arc<AtomicBool>,
    pending: VecDeque<Event>,
    full_logged: bool,
}

impl DnsSd {
    pub(super) fn new(mutual: MutualNames) -> Self {
        let (tx, rx) = mpsc::channel(CALLBACK_CAPACITY);
        let mut tick = interval(RESOLVE_TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        Self {
            tx,
            rx,
            tick,
            own: String::new(),
            registration: None,
            browser: None,
            names: HashMap::new(),
            mutual,
            overflow: Arc::default(),
            pending: VecDeque::new(),
            full_logged: false,
        }
    }

    /// Caps native resolves independently of the delivery handshake limit.
    fn resolve_due(&mut self, now: Instant) {
        self.names.retain(|_, candidate| candidate.expires > now);
        for (instance, candidate) in &mut self.names {
            let count = candidate.addresses.len();
            candidate.addresses.retain(|_, expiry| *expiry > now);
            if count != candidate.addresses.len() {
                self.pending.push_back(
                    candidate
                        .event(instance.clone(), now)
                        .unwrap_or_else(|| Event::Goodbye(instance.clone())),
                );
            }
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
            let fullname = format!("{instance}.{SERVICE_NAME}");
            let mut query = Operation::new(
                &self.tx,
                Kind::Resolve,
                Some(&fullname),
                Some(self.overflow.clone()),
            );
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
                    candidate.addresses.retain(|_, expiry| *expiry > now);
                    return Ok(candidate.event(instance, now));
                }
                if self.names.len() == MAX_ENDPOINTS {
                    if !self.full_logged {
                        log::debug!("LAN DNS-SD candidate table reached capacity");
                        self.full_logged = true;
                    }
                    let mutual = self.mutual.borrow();
                    let Some(victim) =
                        oldest_unprotected(self.names.iter().map(|(name, candidate)| {
                            (name, candidate.learned, mutual.contains(name))
                        }))
                    else {
                        return Ok(None);
                    };
                    drop(mutual);
                    self.names.remove(&victim);
                    self.pending.push_back(Event::Goodbye(victim));
                }
                self.names.insert(
                    instance,
                    Candidate {
                        expires,
                        learned: now,
                        next_resolve: now,
                        active: None,
                        addresses: HashMap::new(),
                    },
                );
                Ok(None)
            }
            NativeEvent::Resolved { token, record } => {
                let Some((instance, candidate)) = self.names.iter_mut().find(|(_, candidate)| {
                    candidate
                        .active
                        .as_ref()
                        .is_some_and(|active| active.query.ticket.id == token)
                }) else {
                    return Ok(None);
                };
                if let Some(mut completed) = candidate.active.take() {
                    completed.query.active = false;
                }
                if candidate.expires <= now {
                    return Ok(None);
                }
                let Some(record) = record else {
                    return Ok(None);
                };
                if !record.version_ok {
                    candidate.addresses.clear();
                    return Ok(Some(Event::Goodbye(instance.clone())));
                }
                candidate.addresses.retain(|_, expiry| *expiry > now);
                for address in record.addresses {
                    candidate.addresses.insert(address, now + RESOLVED_TTL);
                }
                if candidate.addresses.len() > MAX_ADDRESSES {
                    let mut addresses: Vec<_> = candidate.addresses.drain().collect();
                    addresses.sort_unstable_by_key(|(address, deadline)| {
                        (std::cmp::Reverse(*deadline), *address)
                    });
                    candidate
                        .addresses
                        .extend(addresses.into_iter().take(MAX_ADDRESSES));
                }
                Ok(candidate.event(instance.clone(), now))
            }
        }
    }
}

#[async_trait::async_trait]
impl Discovery for DnsSd {
    async fn announce(
        &mut self,
        instance: &str,
        port: u16,
        snapshot: &Snapshot,
    ) -> anyhow::Result<()> {
        let announcement = snapshot
            .announce
            .ok_or_else(|| anyhow::anyhow!("no eligible interface for DNS-SD"))?;
        let (tx, mut rx) = mpsc::channel(1);
        let mut operation = Operation::new(&tx, Kind::Register, None, None);
        let mut registration =
            Registration::new(instance, port, announcement, operation.ticket.context())?;
        let status = registration.register(operation.cancel.as_mut());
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
        let mut query = Operation::new(
            &self.tx,
            Kind::Browse,
            Some(SERVICE_NAME),
            Some(self.overflow.clone()),
        );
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
            anyhow::ensure!(
                !self.overflow.load(Ordering::Acquire),
                "DNS-SD callback queue overflow"
            );
            if let Some(event) = self.pending.pop_front() {
                return Ok(Some(event));
            }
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
        let Some(mut registration) = self.registration.take() else {
            return;
        };
        let (tx, mut rx) = mpsc::channel(1);
        let ticket = Ticket::new(&tx, None);
        let status = registration.deregister(ticket.context());
        if status != PENDING {
            log::debug!("LAN DNS-SD deregistration could not start ({status})");
            return;
        }
        registration.free_instance = matches!(
            timeout(DEREGISTER_WAIT, rx.recv()).await,
            Ok(Some(NativeEvent::Status(0)))
        );
        if !registration.free_instance {
            log::debug!("LAN DNS-SD deregistration was not confirmed");
        }
    }

    fn interfaces_changed(&mut self, snapshot: &Snapshot) -> anyhow::Result<bool> {
        Ok(self
            .registration
            .as_ref()
            .map(|registration| registration.announcement)
            != snapshot.announce)
    }

    fn shutdown(&mut self) {
        self.browser = None;
        self.names.clear();
    }
}

impl Drop for DnsSd {
    fn drop(&mut self) {
        if let Some(mut registration) = self.registration.take() {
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

        let ticket = Ticket::new(&tx, None);
        let token = ticket.context();
        assert!(callback_sender(token).is_some());
        drop(ticket);
        assert!(callback_sender(token).is_none());
    }

    #[tokio::test]
    async fn repeated_ptrs_cannot_keep_a_stale_resolution_alive() {
        let mut backend = DnsSd::new(tokio::sync::watch::channel(Default::default()).1);
        let start = Instant::now();
        let ptr = || NativeEvent::Ptr {
            instance: "peer".to_owned(),
            ttl: 120,
        };
        assert!(backend.event(ptr(), start).unwrap().is_none());
        let candidate = backend.names.get_mut("peer").unwrap();
        candidate
            .addresses
            .insert("192.0.2.5:4680".parse().unwrap(), start + RESOLVED_TTL);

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

    #[tokio::test]
    async fn resolve_events_match_tokens_merge_addresses_and_reject_wrong_versions() {
        let mut backend = DnsSd::new(tokio::sync::watch::channel(Default::default()).1);
        let now = Instant::now();
        let name = "peer".to_owned();
        backend
            .event(
                NativeEvent::Ptr {
                    instance: name.clone(),
                    ttl: 120,
                },
                now,
            )
            .unwrap();
        let first = "192.0.2.1:4680".parse().unwrap();
        let second = "[fe80::a%2]:4680".parse().unwrap();
        for (address, valid) in [(first, true), (second, true), (second, false)] {
            let query = Operation::new(&backend.tx, Kind::Resolve, Some("peer"), None);
            let token = query.ticket.id;
            let candidate = backend.names.get_mut(&name).unwrap();
            candidate.active = Some(Resolve {
                query,
                deadline: now + RESOLVE_WAIT,
            });
            let wrong = backend
                .event(
                    NativeEvent::Resolved {
                        token: 0,
                        record: None,
                    },
                    now,
                )
                .unwrap();
            assert!(wrong.is_none());
            assert!(backend.names[&name].active.is_some());

            let event = backend
                .event(
                    NativeEvent::Resolved {
                        token,
                        record: Some(Resolved {
                            version_ok: valid,
                            addresses: vec![address],
                        }),
                    },
                    now,
                )
                .unwrap();
            assert!(backend.names[&name].active.is_none());
            if !valid {
                assert!(matches!(event, Some(Event::Goodbye(instance)) if instance == name));
                assert!(backend.names[&name].addresses.is_empty());
            } else {
                assert!(matches!(event, Some(Event::Resolved { .. })));
                assert!(backend.names[&name].addresses.contains_key(&first));
                assert!(backend.names[&name].addresses.contains_key(&address));
            }
        }
    }

    #[tokio::test]
    async fn native_name_eviction_protects_mutual_instances() {
        let (mutual, rx) = tokio::sync::watch::channel(Default::default());
        let mut backend = DnsSd::new(rx);
        let start = Instant::now();
        mutual.send_replace(["peer0".to_owned()].into());
        for index in 0..=MAX_ENDPOINTS {
            backend
                .event(
                    NativeEvent::Ptr {
                        instance: format!("peer{index}"),
                        ttl: 120,
                    },
                    start + Duration::from_millis(index as u64),
                )
                .unwrap();
        }
        assert_eq!(backend.names.len(), MAX_ENDPOINTS);
        assert!(backend.names.contains_key("peer0"));
        assert!(!backend.names.contains_key("peer1"));
        assert!(
            matches!(backend.pending.pop_front(), Some(Event::Goodbye(name)) if name == "peer1")
        );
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
