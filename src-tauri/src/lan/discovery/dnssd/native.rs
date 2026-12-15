//! Windows DNS Client callbacks and stable storage for outstanding requests.

use std::collections::HashMap;
use std::ffi::c_void;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use tokio::sync::mpsc;
use windows_sys::Win32::Foundation::{DNS_INFO_NO_RECORDS, DNS_REQUEST_PENDING, ERROR_CANCELLED};
use windows_sys::Win32::NetworkManagement::Dns::{
    DnsFree, DnsFreeRecordList, DnsServiceBrowse, DnsServiceBrowseCancel, DnsServiceFreeInstance,
    DnsServiceRegisterCancel, DnsServiceResolve, DnsServiceResolveCancel,
    DNS_QUERY_REQUEST_VERSION1, DNS_RECORDW, DNS_SERVICE_BROWSE_REQUEST, DNS_SERVICE_CANCEL,
    DNS_SERVICE_INSTANCE, DNS_SERVICE_RESOLVE_REQUEST, DNS_TYPE_PTR,
};

use super::super::{instance_key, MAX_DNS_NAME, SERVICE_NAME, VERSION};
use crate::core::sync::LockExt;

pub(super) const PENDING: u32 = DNS_REQUEST_PENDING as u32;
const MAX_RECORDS: usize = 64;
const MAX_TXT_PROPERTIES: u32 = 32;
const MAX_TXT_KEY: usize = 63;
const MAX_VERSION_VALUE: usize = 1;

/// Browse health shared with the native callback: shed hints and the first browse error.
#[derive(Default)]
pub(super) struct BrowseStatus {
    pub(super) dropped: AtomicUsize,
    pub(super) error: AtomicU32,
}

/// Owned data copied from a DNS Client callback before its native result is released.
pub(super) enum NativeEvent {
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

/// The TXT metadata and socket addresses copied from one resolved instance.
pub(super) struct Resolved {
    pub(super) version_ok: bool,
    pub(super) pairing: Option<crate::lan::wire::DeviceName>,
    pub(super) addresses: Vec<SocketAddr>,
}

// The native API treats pQueryContext as an opaque value. Use a unique integer token,
// never a dereferenceable pointer. The operation owns the registry entry and removes it
// exactly once on drop. A late callback either holds its own Sender clone or finds no entry.
static CALLBACKS: LazyLock<Mutex<HashMap<usize, Callback>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_TOKEN: AtomicUsize = AtomicUsize::new(1);

/// Carries callback results without borrowing the worker or the live native operation.
#[derive(Clone)]
struct Callback {
    tx: mpsc::Sender<NativeEvent>,
    completed: Arc<AtomicBool>,
    status: Option<Arc<BrowseStatus>>,
}

impl Callback {
    fn send(&self, event: NativeEvent) {
        if matches!(
            self.tx.try_send(event),
            Err(mpsc::error::TrySendError::Full(_))
        ) {
            if let Some(status) = &self.status {
                status.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Owns the token registry entry until a native operation finishes or is cancelled.
pub(super) struct Ticket {
    pub(super) id: usize,
    completed: Arc<AtomicBool>,
}

impl Ticket {
    pub(super) fn new(tx: &mpsc::Sender<NativeEvent>, status: Option<Arc<BrowseStatus>>) -> Self {
        let id = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let completed = Arc::new(AtomicBool::new(false));
        CALLBACKS.lock_or_recover().insert(
            id,
            Callback {
                tx: tx.clone(),
                completed: completed.clone(),
                status,
            },
        );
        Self { id, completed }
    }

    pub(super) fn context(&self) -> *mut c_void {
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

pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Reads a DNS string with a limit on the UTF-16 code units copied.
///
/// # Safety
///
/// The pointer is null or a NUL-terminated native DNS string.
pub(super) unsafe fn read_wide(value: *const u16, max: usize) -> Option<String> {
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

/// Register and deregister completion: forwards the status to the operation's ticket.
pub(super) unsafe extern "system" fn on_status(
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

/// Browse results: copies bounded PTRs, or records the browse error for the driver.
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
            if let Some(browse) = tx.status.as_ref() {
                // Keep actual backend errors visible even if the bounded hint queue is full.
                browse.error.store(status, Ordering::Release);
                tx.send(NativeEvent::Status(status));
            }
        }
    }
    if !records.is_null() {
        // SAFETY: The callback transfers ownership of this list to the caller.
        unsafe { DnsFree(records.cast(), DnsFreeRecordList) };
    }
}

/// Copies only bounded, relevant PTRs before releasing the native record list.
///
/// # Safety
///
/// Records is null or a pointer to a valid DNS Client result list.
unsafe fn queue_ptrs(mut records: *const DNS_RECORDW, callback: &Callback) {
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
        callback.send(NativeEvent::Ptr {
            instance,
            ttl: record.dwTtl,
        });
    }
}

/// Resolve completion: marks the one-shot ticket, then forwards the parsed instance.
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
/// # Safety
///
/// Instance and its non-null fields are a valid DNS Client result.
unsafe fn parse_instance(instance: &DNS_SERVICE_INSTANCE) -> Resolved {
    let mut version_ok = None;
    let mut pairing_flag = None;
    let mut name = None;
    if !instance.keys.is_null() && !instance.values.is_null() {
        for index in 0..instance.dwPropertyCount.min(MAX_TXT_PROPERTIES) as usize {
            // SAFETY: Both arrays contain dwPropertyCount native strings.
            let key = unsafe { read_wide(*instance.keys.add(index), MAX_TXT_KEY) };
            let Some(key) = key else { continue };
            // SAFETY: The matching value pointer belongs to the same native TXT arrays.
            let value = unsafe { *instance.values.add(index) };
            if key.eq_ignore_ascii_case("v") && version_ok.is_none() {
                // SAFETY: The TXT string remains valid for the duration of this call.
                version_ok = Some(
                    unsafe { read_wide(value, MAX_VERSION_VALUE) }.as_deref() == Some(VERSION),
                );
            } else if key.eq_ignore_ascii_case("pair") && pairing_flag.is_none() {
                // SAFETY: The TXT string remains valid for the duration of this call.
                pairing_flag = Some(unsafe { read_wide(value, 1) }.as_deref() == Some("1"));
            } else if key.eq_ignore_ascii_case("n") && name.is_none() {
                // SAFETY: The TXT string remains valid for the duration of this call.
                name = Some(
                    unsafe { read_wide(value, 64) }
                        .and_then(|name| crate::lan::wire::DeviceName::from_pairing(&name)),
                );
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
        version_ok: version_ok == Some(true),
        pairing: if pairing_flag == Some(true) {
            name.flatten()
        } else {
            None
        },
        addresses,
    }
}

/// Owns the token and cancellation storage. Register and resolve are treated as one-shot
/// completions; their callbacks mark the ticket before queuing the result. Browse stays
/// pending until cancelled. Unverified on Windows: one-shot resolve completion and when
/// the DNS Client releases the boxed request storage.
pub(super) struct Operation {
    pub(super) ticket: Ticket,
    pub(super) cancel: Box<DNS_SERVICE_CANCEL>,
    pub(super) active: bool,
    // These allocations stay stable through the call and until cancellation.
    name: Vec<u16>,
    request: Option<QueryRequest>,
}

enum QueryRequest {
    Browse {
        _request: Box<DNS_SERVICE_BROWSE_REQUEST>,
    },
    Resolve {
        _request: Box<DNS_SERVICE_RESOLVE_REQUEST>,
    },
}

impl Operation {
    pub(super) fn new(
        tx: &mpsc::Sender<NativeEvent>,
        name: Option<&str>,
        status: Option<Arc<BrowseStatus>>,
    ) -> Self {
        Self {
            ticket: Ticket::new(tx, status),
            cancel: Box::default(),
            active: false,
            name: name.map_or_else(Vec::new, wide),
            request: None,
        }
    }

    /// Starts a browse on every interface so a second eligible physical link can
    /// discover peers. The shared scope check filters remote sockets before TLS.
    pub(super) fn browse(
        tx: &mpsc::Sender<NativeEvent>,
        status: Arc<BrowseStatus>,
    ) -> anyhow::Result<Self> {
        let mut query = Self::new(tx, Some(SERVICE_NAME), Some(status));
        let mut request = Box::new(DNS_SERVICE_BROWSE_REQUEST {
            Version: DNS_QUERY_REQUEST_VERSION1,
            QueryName: query.name.as_ptr(),
            pQueryContext: query.ticket.context(),
            ..Default::default()
        });
        request.Anonymous.pBrowseCallback = Some(on_browse);
        // SAFETY: The boxed request, query name, token and cancel storage stay live.
        let result = unsafe { DnsServiceBrowse(request.as_ref(), query.cancel.as_mut()) };
        query.request = Some(QueryRequest::Browse { _request: request });
        query.started(result as u32)?;
        Ok(query)
    }

    /// Resolves across the same interfaces as browse, using the returned link-local zone.
    pub(super) fn resolve(
        tx: &mpsc::Sender<NativeEvent>,
        status: Arc<BrowseStatus>,
        fullname: &str,
    ) -> anyhow::Result<Self> {
        let mut query = Self::new(tx, Some(fullname), Some(status));
        let request = Box::new(DNS_SERVICE_RESOLVE_REQUEST {
            Version: DNS_QUERY_REQUEST_VERSION1,
            QueryName: query.name.as_mut_ptr(),
            pResolveCompletionCallback: Some(on_resolve),
            pQueryContext: query.ticket.context(),
            ..Default::default()
        });
        // SAFETY: The boxed request, query name, token and cancel storage stay live.
        let result = unsafe { DnsServiceResolve(request.as_ref(), query.cancel.as_mut()) };
        query.request = Some(QueryRequest::Resolve { _request: request });
        query.started(result as u32)?;
        Ok(query)
    }

    /// The cancel handle is valid only for a native operation that returned pending.
    pub(super) fn started(&mut self, status: u32) -> anyhow::Result<()> {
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
            match &self.request {
                Some(QueryRequest::Browse { .. }) => {
                    DnsServiceBrowseCancel(self.cancel.as_ref());
                }
                Some(QueryRequest::Resolve { .. }) => {
                    DnsServiceResolveCancel(self.cancel.as_ref());
                }
                None => {
                    DnsServiceRegisterCancel(self.cancel.as_ref());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::NetworkManagement::Dns::{DNS_PTR_DATAW, IP6_ADDRESS};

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
        let status = Arc::new(BrowseStatus::default());
        let ticket = Ticket::new(&tx, Some(status.clone()));
        let callback = callback_sender(ticket.context()).unwrap();
        // SAFETY: A single synthetic native record with a live NUL-terminated name.
        unsafe {
            queue_ptrs(&record, &callback);
            queue_ptrs(&record, &callback);
        }
        assert!(
            matches!(rx.try_recv(), Ok(NativeEvent::Ptr { instance, ttl: 0 }) if instance == "p123")
        );
        assert!(rx.try_recv().is_err());

        assert_eq!(status.dropped.load(Ordering::Relaxed), 1);
        let token = ticket.context();
        assert!(callback_sender(token).is_some());
        drop(ticket);
        assert!(callback_sender(token).is_none());
    }

    #[test]
    fn native_txt_requires_the_pairing_flag_and_a_valid_name() {
        let cases = [
            (
                vec![("V", "1"), ("PAIR", "1"), ("n", "Synthetic device")],
                true,
            ),
            (vec![("v", "1"), ("n", "Synthetic device")], false),
            (vec![("v", "1"), ("pair", "1"), ("n", "Name\nBreak")], false),
            (vec![("v", "1"), ("pair", "1")], false),
        ];
        for (txt, expected) in cases {
            let mut wide_txt: Vec<_> = txt
                .into_iter()
                .map(|(key, value)| (wide(key), wide(value)))
                .collect();
            let (mut keys, mut values): (Vec<_>, Vec<_>) = wide_txt
                .iter_mut()
                .map(|(key, value)| (key.as_mut_ptr(), value.as_mut_ptr()))
                .unzip();
            let instance = DNS_SERVICE_INSTANCE {
                dwPropertyCount: keys.len() as u32,
                keys: keys.as_mut_ptr(),
                values: values.as_mut_ptr(),
                ..Default::default()
            };
            // SAFETY: All pointers refer to NUL-terminated buffers kept alive above.
            let parsed = unsafe { parse_instance(&instance) };
            assert!(parsed.version_ok);
            assert_eq!(parsed.pairing.is_some(), expected);
        }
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
