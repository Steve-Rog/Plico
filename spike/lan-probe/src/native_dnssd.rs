//! Windows native DNS-SD (`DnsServiceRegister` / `DnsServiceBrowse` / `DnsServiceResolve`).
//!
//! Spike only. Goes through the DNS Client service, which owns UDP 5353 and its firewall rule,
//! so the probe itself opens no mDNS socket. Context pointers are leaked on purpose: the probe
//! runs once and exits, and a callback may still fire after a cancel.

use std::{
    collections::HashSet,
    ffi::c_void,
    net::{IpAddr, Ipv4Addr},
    ptr,
    sync::{mpsc::Sender, Mutex},
};

use windows_sys::Win32::Foundation::DNS_REQUEST_PENDING;
use windows_sys::Win32::NetworkManagement::Dns::{
    DnsFree, DnsFreeRecordList, DnsServiceBrowse, DnsServiceConstructInstance,
    DnsServiceDeRegister, DnsServiceFreeInstance, DnsServiceRegister, DnsServiceResolve,
    DNS_QUERY_REQUEST_VERSION1, DNS_RECORDW, DNS_SERVICE_BROWSE_REQUEST, DNS_SERVICE_CANCEL,
    DNS_SERVICE_INSTANCE, DNS_SERVICE_REGISTER_REQUEST, DNS_SERVICE_RESOLVE_REQUEST, DNS_TYPE_PTR,
};

use crate::{normalize, Event, Resolved};

/// Null-terminated UTF-16 copy of `text`.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Reads a null-terminated UTF-16 string; empty for a null pointer.
///
/// # Safety
/// `ptr` is null or points to a null-terminated UTF-16 string.
unsafe fn from_wide(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

struct BrowseCtx {
    tx: Sender<Event>,
    service: String,
    /// Instances already reported: the DNS Client repeats each PTR on every callback.
    seen: Mutex<HashSet<String>>,
}

struct ResolveCtx {
    tx: Sender<Event>,
    service: String,
    fullname: String,
}

unsafe extern "system" fn on_register(
    status: u32,
    ctx: *const c_void,
    instance: *const DNS_SERVICE_INSTANCE,
) {
    let tx = &*(ctx as *const Sender<Event>);
    let name = if instance.is_null() {
        String::new()
    } else {
        from_wide((*instance).pszInstanceName)
    };
    let _ = tx.send(Event::Log(format!(
        "native register callback: status {status} instance {name:?}"
    )));
    if !instance.is_null() {
        DnsServiceFreeInstance(instance);
    }
}

unsafe extern "system" fn on_resolve(
    status: u32,
    ctx: *const c_void,
    instance: *const DNS_SERVICE_INSTANCE,
) {
    let ctx = &*(ctx as *const ResolveCtx);
    if status != 0 || instance.is_null() {
        let _ = ctx.tx.send(Event::Log(format!(
            "native resolve {} failed: status {status}",
            ctx.fullname
        )));
        return;
    }
    let inst = &*instance;
    let mut addrs = Vec::new();
    if !inst.ip4Address.is_null() {
        addrs.push(IpAddr::V4(Ipv4Addr::from((*inst.ip4Address).to_ne_bytes())));
    }
    let _ = ctx.tx.send(Event::Resolved(Resolved {
        fullname: normalize(&ctx.fullname),
        host: from_wide(inst.pszHostName),
        port: inst.wPort,
        addrs,
        service: ctx.service.clone(),
        interface: inst.dwInterfaceIndex,
    }));
    DnsServiceFreeInstance(instance);
}

/// Starts one resolve for a browsed instance name; the result arrives as an `Event`.
fn resolve(tx: Sender<Event>, service: String, fullname: String) {
    let name: &'static mut [u16] = Box::leak(wide(&fullname).into_boxed_slice());
    let ctx: &'static ResolveCtx = Box::leak(Box::new(ResolveCtx {
        tx: tx.clone(),
        service,
        fullname: fullname.clone(),
    }));
    let request = DNS_SERVICE_RESOLVE_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1,
        InterfaceIndex: 0,
        QueryName: name.as_mut_ptr(),
        pResolveCompletionCallback: Some(on_resolve),
        pQueryContext: ctx as *const ResolveCtx as *mut c_void,
    };
    let cancel: &'static mut DNS_SERVICE_CANCEL = Box::leak(Box::default());
    // SAFETY: the request, name and context are leaked and outlive the async call.
    let status = unsafe { DnsServiceResolve(&request, cancel) };
    if status != DNS_REQUEST_PENDING {
        let _ = tx.send(Event::Log(format!(
            "native resolve {fullname} not started: status {status}"
        )));
    }
}

unsafe extern "system" fn on_browse(status: u32, ctx: *const c_void, records: *const DNS_RECORDW) {
    let ctx = &*(ctx as *const BrowseCtx);
    if status != 0 {
        let _ = ctx.tx.send(Event::Log(format!(
            "native browse {} callback: status {status}",
            ctx.service
        )));
    }
    let mut record = records;
    while !record.is_null() {
        let rec = &*record;
        if rec.wType == DNS_TYPE_PTR {
            let target = from_wide(rec.Data.PTR.pNameHost);
            let goodbye = rec.dwTtl == 0;
            let fresh = ctx.seen.lock().is_ok_and(|mut seen| {
                if goodbye {
                    seen.remove(&target)
                } else {
                    seen.insert(target.clone())
                }
            });
            if !fresh {
                record = rec.pNext;
                continue;
            }
            let _ = ctx.tx.send(Event::Log(format!(
                "native browse {}: ptr {target} ttl {}",
                ctx.service, rec.dwTtl
            )));
            // A TTL of 0 is a goodbye packet: the instance went away.
            if !goodbye {
                resolve(ctx.tx.clone(), ctx.service.clone(), target);
            }
        }
        record = rec.pNext;
    }
    if !records.is_null() {
        DnsFree(records as *const c_void, DnsFreeRecordList);
    }
}

/// Starts a continuous browse for `service` (e.g. `_plico._tcp.local`).
pub fn browse(tx: Sender<Event>, service: &str) {
    let name: &'static [u16] = Box::leak(wide(service).into_boxed_slice());
    let ctx: &'static BrowseCtx = Box::leak(Box::new(BrowseCtx {
        tx: tx.clone(),
        service: service.to_string(),
        seen: Mutex::default(),
    }));
    let mut request = DNS_SERVICE_BROWSE_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1,
        InterfaceIndex: 0,
        QueryName: name.as_ptr(),
        pQueryContext: ctx as *const BrowseCtx as *mut c_void,
        ..Default::default()
    };
    request.Anonymous.pBrowseCallback = Some(on_browse);
    let cancel: &'static mut DNS_SERVICE_CANCEL = Box::leak(Box::default());
    // SAFETY: the request, name and context are leaked and outlive the async call.
    let status = unsafe { DnsServiceBrowse(&request, cancel) };
    let line = if status == DNS_REQUEST_PENDING {
        format!("native browse {service} started")
    } else {
        format!("native browse {service} not started: status {status}")
    };
    let _ = tx.send(Event::Log(line));
}

/// Registered service, kept to deregister it on exit.
pub struct Registration {
    request: DNS_SERVICE_REGISTER_REQUEST,
}

/// Registers `<instance>.<service>` on `host` with `ip4` and `port`.
pub fn register(
    tx: Sender<Event>,
    service: &str,
    instance: &str,
    host: &str,
    ip4: Option<Ipv4Addr>,
    port: u16,
) -> Option<Registration> {
    let fullname = wide(&format!("{instance}.{service}"));
    let host = wide(host);
    let key = wide("v");
    let value = wide("0");
    let keys = [key.as_ptr()];
    let values = [value.as_ptr()];
    let ip = ip4.map(|ip| u32::from_ne_bytes(ip.octets()));
    // SAFETY: all strings are null-terminated and live across the call, which copies them.
    let inst = unsafe {
        DnsServiceConstructInstance(
            fullname.as_ptr(),
            host.as_ptr(),
            ip.as_ref().map_or(ptr::null(), |ip| ip as *const u32),
            ptr::null(),
            port,
            0,
            0,
            1,
            keys.as_ptr(),
            values.as_ptr(),
        )
    };
    if inst.is_null() {
        let _ = tx.send(Event::Log("native construct instance failed".into()));
        return None;
    }
    let ctx: &'static Sender<Event> = Box::leak(Box::new(tx.clone()));
    let request = DNS_SERVICE_REGISTER_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1,
        InterfaceIndex: 0,
        pServiceInstance: inst,
        pRegisterCompletionCallback: Some(on_register),
        pQueryContext: ctx as *const Sender<Event> as *mut c_void,
        hCredentials: ptr::null_mut(),
        unicastEnabled: 0,
    };
    let cancel: &'static mut DNS_SERVICE_CANCEL = Box::leak(Box::default());
    // SAFETY: the instance stays allocated until deregister; the context is leaked.
    let status = unsafe { DnsServiceRegister(&request, cancel) };
    let _ = tx.send(Event::Log(format!(
        "native register {instance}.{service}: status {status}{}",
        if status == DNS_REQUEST_PENDING as u32 {
            " (pending)"
        } else {
            ""
        }
    )));
    (status == DNS_REQUEST_PENDING as u32).then_some(Registration { request })
}

/// Deregisters the service so peers see it leave.
pub fn deregister(tx: &Sender<Event>, registration: Registration) {
    let cancel: &'static mut DNS_SERVICE_CANCEL = Box::leak(Box::default());
    // SAFETY: the request still points to the instance built in `register`.
    let status = unsafe { DnsServiceDeRegister(&registration.request, cancel) };
    let _ = tx.send(Event::Log(format!("native deregister: status {status}")));
}
