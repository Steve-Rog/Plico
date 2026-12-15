//! Registration request and instance ownership for the Windows DNS Client.

use std::ffi::c_void;
use std::ptr;
use std::time::Duration;

use anyhow::Context as _;
use tokio::sync::mpsc;
use tokio::time::timeout;
use windows_sys::Win32::NetworkManagement::Dns::{
    DnsServiceConstructInstance, DnsServiceDeRegister, DnsServiceFreeInstance, DnsServiceRegister,
    DNS_QUERY_REQUEST_VERSION1, DNS_SERVICE_CANCEL, DNS_SERVICE_REGISTER_REQUEST, IP6_ADDRESS,
};

use super::super::{SERVICE_NAME, VERSION};
use super::native::{on_status, wide, NativeEvent, Operation, Ticket, PENDING};
use crate::lan::interfaces::Announcement;

// Registration can take most of a second on a busy DNS Client. Startup is independently
// cancellable.
const REGISTER_WAIT: Duration = Duration::from_secs(5);
const DEREGISTER_WAIT: Duration = Duration::from_millis(1_250);
/// `ERROR_SUCCESS`, kept local: the direct windows-sys dependency has no Foundation feature.
const SUCCESS: u32 = 0;

/// Keeps the published instance and both requests alive through deregistration.
pub(super) struct Registration {
    pub(super) announcement: Announcement,
    requests: Option<Box<RegistrationRequests>>,
    free_instance: bool,
}

struct RegistrationRequests {
    start: DNS_SERVICE_REGISTER_REQUEST,
    stop: DNS_SERVICE_REGISTER_REQUEST,
}

impl Registration {
    /// Stores the registration before waiting so cancellation during startup can withdraw it.
    pub(super) async fn announce(
        slot: &mut Option<Self>,
        instance: &str,
        port: u16,
        announcement: Announcement,
        pairing: Option<&crate::lan::wire::DeviceName>,
    ) -> anyhow::Result<()> {
        let (tx, mut rx) = mpsc::channel(1);
        let mut operation = Operation::new(&tx, None, None);
        let mut registration = Self::new(
            instance,
            port,
            announcement,
            pairing,
            operation.ticket.context(),
        )?;
        let status = registration.register(operation.cancel.as_mut());
        operation.started(status)?;
        *slot = Some(registration);
        let event = timeout(REGISTER_WAIT, rx.recv()).await?;
        operation.active = false;
        anyhow::ensure!(
            matches!(event, Some(NativeEvent::Status(0))),
            "DNS-SD registration failed"
        );
        Ok(())
    }

    /// Waits for acknowledgement when Windows accepted the deregistration request.
    pub(super) async fn withdraw(mut self) -> anyhow::Result<()> {
        let (tx, mut rx) = mpsc::channel(1);
        let ticket = Ticket::new(&tx, None);
        let status = self.deregister(ticket.context());
        anyhow::ensure!(
            status == PENDING,
            "DNS-SD deregistration could not start ({status})"
        );
        self.free_instance = matches!(
            timeout(DEREGISTER_WAIT, rx.recv()).await,
            Ok(Some(NativeEvent::Status(0)))
        );
        anyhow::ensure!(
            self.free_instance,
            "DNS-SD deregistration was not confirmed"
        );
        Ok(())
    }

    /// Requests withdrawal during an abrupt drop, when waiting for a callback is impossible.
    pub(super) fn withdraw_on_drop(mut self) {
        self.deregister(ptr::null_mut());
    }

    /// Constructs stable register and deregister requests for one eligible interface.
    fn new(
        label: &str,
        port: u16,
        announcement: Announcement,
        pairing: Option<&crate::lan::wire::DeviceName>,
        context: *mut c_void,
    ) -> anyhow::Result<Self> {
        let ipv4 = announcement.v4.map(|ip| u32::from_ne_bytes(ip.octets()));
        let ipv6 = announcement.v6.map(|ip| IP6_ADDRESS {
            IP6Byte: ip.octets(),
        });
        let fullname = wide(&format!("{label}.{SERVICE_NAME}"));
        // The DNS Client answers address queries only for the computer's own name. With any other
        // host a peer gets the port but no address, and mdns-sd drops the service. So this name is
        // visible for as long as Plico announces, unlike the pairing name in the TXT record.
        let computer = whoami::hostname().context("computer name for DNS-SD")?;
        let host = wide(&format!("{computer}.local"));
        let mut txt = vec![(wide("v"), wide(VERSION))];
        if let Some(name) = pairing {
            txt.extend([(wide("pair"), wide("1")), (wide("n"), wide(name.as_str()))]);
        }
        let keys: Vec<_> = txt.iter().map(|(key, _)| key.as_ptr()).collect();
        let values: Vec<_> = txt.iter().map(|(_, value)| value.as_ptr()).collect();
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
                txt.len() as u32,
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

    /// Starts the native registration. A non-pending status means the API did not take
    /// ownership of the instance, so it can be freed.
    fn register(&mut self, cancel: &mut DNS_SERVICE_CANCEL) -> u32 {
        let Some(requests) = &self.requests else {
            return 0;
        };
        // SAFETY: The request and instance have stable storage while the API owns the operation.
        let status = unsafe { DnsServiceRegister(&requests.start, cancel) };
        self.free_instance = status != PENDING;
        status
    }

    /// Requests the goodbye. Only a synchronous success releases the instance here: an error
    /// can follow a register that was cancelled without confirmation, which may still own it.
    fn deregister(&mut self, context: *mut c_void) -> u32 {
        let Some(requests) = &mut self.requests else {
            return 0;
        };
        requests.stop.pQueryContext = context;
        // SAFETY: Both request records and their instance remain live until confirmation.
        let status = unsafe { DnsServiceDeRegister(&requests.stop, ptr::null_mut()) };
        self.free_instance = status == SUCCESS;
        status
    }
}

// SAFETY: The registration exclusively owns the native request storage and instance. Callbacks
// use opaque tokens. Unverified on Windows: the callback receives a separate instance copy.
unsafe impl Send for Registration {}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Some(requests) = self.requests.take() {
            if self.free_instance {
                // SAFETY: No unconfirmed native operation can still use the instance.
                unsafe { DnsServiceFreeInstance(requests.start.pServiceInstance) };
            } else {
                // Keep both requests and their instance alive if deregistration was unconfirmed.
                // Unverified on Windows: when the DNS Client copies this storage.
                std::mem::forget(requests);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::native::read_wide;
    use super::*;

    #[test]
    fn announcement_uses_the_computer_name_as_host() {
        let announcement = Announcement {
            index: 1,
            v4: Some("192.0.2.1".parse().unwrap()),
            v6: None,
        };
        let registration =
            Registration::new("p0123", 4321, announcement, None, ptr::null_mut()).unwrap();
        let requests = registration.requests.as_ref().unwrap();
        // SAFETY: The registration owns the instance and its null-terminated names.
        let (instance, host) = unsafe {
            let instance = &*requests.start.pServiceInstance;
            (
                read_wide(instance.pszInstanceName, 255),
                read_wide(instance.pszHostName, 255),
            )
        };

        assert_eq!(instance, Some(format!("p0123.{SERVICE_NAME}")));
        assert_eq!(host, Some(format!("{}.local", whoami::hostname().unwrap())));
    }
}
