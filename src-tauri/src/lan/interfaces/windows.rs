//! Windows IP Helper metadata used to qualify shared interface snapshots.

use std::collections::HashMap;
use std::ffi::CStr;
use std::io;
use std::mem::{size_of, MaybeUninit};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};
use std::ptr;

use if_addrs::Interface;
use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GetIfEntry2, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IF_TYPE_PPP, IF_TYPE_PPPMULTILINKBUNDLE,
    IF_TYPE_PROP_VIRTUAL, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
    MIB_IF_ROW2,
};
use windows_sys::Win32::Networking::WinSock::{
    IpDadStatePreferred, IpSuffixOriginRandom, AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN,
    SOCKADDR_IN6, SOCKET_ADDRESS,
};

use super::{eligible, Announcement, Snapshot};

const EXCLUDED_DESCRIPTION: &[&str] = &[
    "wi-fi direct",
    "zerotier",
    "anyconnect",
    "personal area network",
    "wintun",
    "wireguard",
    "tailscale",
    "openvpn",
    "tap-",
    "tap adapter",
    "vethernet",
    "hyper-v",
    "virtualbox",
    "vmware",
    "host-only",
    "virtual ethernet",
    "loopback",
    "vpn",
];

// The first bit of MIB_IF_ROW2.InterfaceAndOperStatusFlags is HardwareInterface.
const HARDWARE_INTERFACE: u8 = 1;

#[derive(Default)]
struct Adapter {
    allowed: bool,
    gateways: Vec<IpAddr>,
    ipv4_metric: u32,
    ipv6_metric: u32,
    preferred_v6: HashMap<Ipv6Addr, bool>,
}

/// Applies IP Helper scope policy and picks the Windows registration addresses.
pub(super) fn configure(snapshot: &mut Snapshot) -> io::Result<()> {
    let adapters = adapters()?;
    snapshot.interfaces.retain(|interface| {
        eligible(interface)
            && adapters
                .get(&interface.adapter_name)
                .is_some_and(|adapter| adapter.allowed)
    });
    snapshot.gateways = adapters
        .values()
        .flat_map(|adapter| adapter.gateways.iter().copied())
        .collect();
    // A UDP connect only selects a route and source address. It sends no datagram.
    let multicast_source = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| {
            socket.connect((Ipv4Addr::new(224, 0, 0, 251), 5353))?;
            socket.local_addr()
        })
        .ok()
        .map(|address| address.ip());
    snapshot.announce = choose(&snapshot.interfaces, &adapters, multicast_source);
    Ok(())
}

/// Prefers the multicast route, then a gateway adapter, then an eligible isolated link.
fn choose(
    interfaces: &[Interface],
    adapters: &HashMap<String, Adapter>,
    source: Option<IpAddr>,
) -> Option<Announcement> {
    let indexed = || {
        interfaces.iter().filter_map(|interface| {
            let index = interface.index.filter(|index| *index != 0)?;
            let adapter = adapters
                .get(&interface.adapter_name)
                .filter(|adapter| adapter.allowed)?;
            Some((interface, index, adapter))
        })
    };
    let (primary, index, adapter) = indexed()
        .find(|(interface, _, _)| Some(interface.ip()) == source)
        .or_else(|| {
            indexed().min_by_key(|(interface, index, adapter)| {
                (
                    adapter.gateways.is_empty(),
                    if interface.ip().is_ipv6() {
                        adapter.ipv6_metric
                    } else {
                        adapter.ipv4_metric
                    },
                    interface.ip().is_ipv6(),
                    *index,
                    &interface.adapter_name,
                )
            })
        })?;

    let ips = || {
        interfaces
            .iter()
            .filter(|interface| interface.adapter_name == primary.adapter_name)
            .map(Interface::ip)
    };
    let v4 = ips()
        .filter_map(|ip| match ip {
            IpAddr::V4(ip) => Some(ip),
            _ => None,
        })
        .min_by_key(|ip| (Some(IpAddr::V4(*ip)) != source, ip.is_link_local(), *ip));
    let v6 = ips()
        .filter_map(|ip| match ip {
            IpAddr::V6(ip) => Some(ip),
            _ => None,
        })
        .min_by_key(|ip| {
            (
                !adapter.preferred_v6.get(ip).copied().unwrap_or(false),
                !ip.is_unicast_link_local(),
                *ip,
            )
        });
    Some(Announcement { index, v4, v6 })
}

/// Collects bounded, aligned IP Helper storage and copies only the metadata we need.
fn adapters() -> io::Result<HashMap<String, Adapter>> {
    let mut bytes = 15_000;
    for _ in 0..3 {
        let mut buffer = vec![
            MaybeUninit::<IP_ADAPTER_ADDRESSES_LH>::zeroed();
            (bytes as usize).div_ceil(size_of::<IP_ADAPTER_ADDRESSES_LH>())
        ];
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: The aligned buffer has at least bytes writable bytes and lives through parsing.
        let status = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC as u32,
                GAA_FLAG_INCLUDE_GATEWAYS
                    | GAA_FLAG_SKIP_ANYCAST
                    | GAA_FLAG_SKIP_MULTICAST
                    | GAA_FLAG_SKIP_DNS_SERVER,
                ptr::null(),
                first,
                &mut bytes,
            )
        };
        match status {
            ERROR_BUFFER_OVERFLOW if bytes <= 1024 * 1024 => continue,
            ERROR_NO_DATA => return Ok(HashMap::new()),
            0 => {
                // SAFETY: Success returned a linked list into buffer, valid until it is dropped.
                return Ok(unsafe { copy_adapters(first) });
            }
            status => return Err(io::Error::from_raw_os_error(status as i32)),
        }
    }
    Err(io::Error::from_raw_os_error(ERROR_BUFFER_OVERFLOW as i32))
}

/// Accepts physical links and excludes known virtual or tunnel drivers in a second pass.
fn allowed(hardware: bool, kind: u32, description: &str, name: &str) -> bool {
    if !hardware
        || matches!(
            kind,
            IF_TYPE_PPP
                | IF_TYPE_PPPMULTILINKBUNDLE
                | IF_TYPE_PROP_VIRTUAL
                | IF_TYPE_SOFTWARE_LOOPBACK
                | IF_TYPE_TUNNEL
        )
    {
        return false;
    }
    let names = [description.to_ascii_lowercase(), name.to_ascii_lowercase()];
    !EXCLUDED_DESCRIPTION
        .iter()
        .any(|token| names.iter().any(|name| name.contains(token)))
}

/// Copies text and linked address lists from a successful GetAdaptersAddresses call.
///
/// # Safety
///
/// The linked list and all child pointers belong to the live native buffer.
unsafe fn copy_adapters(mut entry: *const IP_ADAPTER_ADDRESSES_LH) -> HashMap<String, Adapter> {
    let mut adapters = HashMap::new();
    // SAFETY: The caller guarantees the linked list is valid.
    while let Some(record) = unsafe { entry.as_ref() } {
        entry = record.Next;
        if record.AdapterName.is_null() {
            continue;
        }
        // SAFETY: IP Helper supplies NUL-terminated adapter names and descriptions.
        let (key, description, name) = unsafe {
            (
                CStr::from_ptr(record.AdapterName.cast())
                    .to_string_lossy()
                    .into_owned(),
                wide(record.Description),
                wide(record.FriendlyName),
            )
        };
        let mut row = MIB_IF_ROW2 {
            InterfaceLuid: record.Luid,
            ..Default::default()
        };
        // SAFETY: The writable row has the adapter LUID from GetAdaptersAddresses.
        let hardware = unsafe { GetIfEntry2(&mut row) } == 0
            && row.InterfaceAndOperStatusFlags._bitfield & HARDWARE_INTERFACE != 0;
        let mut adapter = Adapter {
            allowed: allowed(hardware, record.IfType, &description, &name),
            ipv4_metric: record.Ipv4Metric,
            ipv6_metric: record.Ipv6Metric,
            ..Adapter::default()
        };
        let mut gateway = record.FirstGatewayAddress;
        // SAFETY: These child nodes and the socket addresses belong to the same native buffer.
        while let Some(current) = unsafe { gateway.as_ref() } {
            // SAFETY: The gateway node's socket address lives in the same native buffer.
            let ip = unsafe { socket_ip(&current.Address) };
            adapter.gateways.extend(ip);
            gateway = current.Next;
        }
        let mut unicast = record.FirstUnicastAddress;
        // SAFETY: These child nodes and the socket addresses belong to the same native buffer.
        while let Some(current) = unsafe { unicast.as_ref() } {
            // SAFETY: The unicast node's socket address lives in the same native buffer.
            if let Some(IpAddr::V6(ip)) = unsafe { socket_ip(&current.Address) } {
                let temporary = current.SuffixOrigin == IpSuffixOriginRandom
                    && current.DadState == IpDadStatePreferred;
                adapter.preferred_v6.insert(ip, temporary);
            }
            unicast = current.Next;
        }
        adapters.insert(key, adapter);
    }
    adapters
}

/// # Safety
///
/// Value is null or an IP Helper NUL-terminated UTF-16 string.
unsafe fn wide(value: *const u16) -> String {
    if value.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: IP Helper's string extends through its NUL terminator.
    while unsafe { *value.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: len excludes the terminator and lies inside the native string.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(value, len) })
}

/// # Safety
///
/// The non-null socket pointer is valid for its native length.
unsafe fn socket_ip(address: &SOCKET_ADDRESS) -> Option<IpAddr> {
    if address.lpSockaddr.is_null() || address.iSockaddrLength < size_of::<u16>() as i32 {
        return None;
    }
    // SAFETY: The native address has at least the family prefix. Check sizes before casting.
    let family = unsafe { (*address.lpSockaddr).sa_family };
    match family {
        AF_INET if address.iSockaddrLength >= size_of::<SOCKADDR_IN>() as i32 => {
            // SAFETY: Family and length establish the native IPv4 layout.
            let v4 = unsafe {
                (*address.lpSockaddr.cast::<SOCKADDR_IN>())
                    .sin_addr
                    .S_un
                    .S_addr
            };
            Some(Ipv4Addr::from(v4.to_ne_bytes()).into())
        }
        AF_INET6 if address.iSockaddrLength >= size_of::<SOCKADDR_IN6>() as i32 => {
            // SAFETY: Family and length establish the native IPv6 layout.
            let v6 = unsafe {
                (*address.lpSockaddr.cast::<SOCKADDR_IN6>())
                    .sin6_addr
                    .u
                    .Byte
            };
            Some(Ipv6Addr::from(v6).to_canonical())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use if_addrs::{IfAddr, IfOperStatus, Ifv4Addr, Ifv6Addr};

    fn interface(name: &str, index: u32, ip: &str) -> Interface {
        let addr = match ip.parse().unwrap() {
            IpAddr::V4(ip) => IfAddr::V4(Ifv4Addr {
                ip,
                netmask: Ipv4Addr::BROADCAST,
                prefixlen: 32,
                broadcast: None,
            }),
            IpAddr::V6(ip) => IfAddr::V6(Ifv6Addr {
                ip,
                netmask: Ipv6Addr::UNSPECIFIED,
                prefixlen: 64,
                broadcast: None,
            }),
        };
        Interface {
            name: name.into(),
            adapter_name: name.into(),
            index: Some(index),
            addr,
            oper_status: IfOperStatus::Up,
            is_p2p: false,
        }
    }

    #[test]
    fn windows_virtual_adapters_are_rejected_by_type_or_description() {
        assert!(!allowed(true, IF_TYPE_PROP_VIRTUAL, "ordinary", "Ethernet"));
        assert!(!allowed(true, 6, "Wintun Userspace Tunnel", "Ethernet"));
        assert!(!allowed(true, 6, "TAP-Windows Adapter V9", "Ethernet"));
        assert!(!allowed(
            true,
            6,
            "Hyper-V Virtual Ethernet Adapter",
            "Ethernet"
        ));
        assert!(!allowed(true, 6, "ordinary", "vEthernet (WSL)"));
        assert!(!allowed(
            true,
            6,
            "VMware Virtual Ethernet Adapter",
            "Ethernet"
        ));
        assert!(!allowed(
            true,
            71,
            "Microsoft Wi-Fi Direct Virtual Adapter",
            "Wi-Fi"
        ));
        assert!(!allowed(false, 6, "ordinary", "Ethernet"));
        assert!(allowed(true, 6, "Realtek controller", "Ethernet"));
    }

    #[test]
    fn fallback_ignores_metrics_for_address_families_that_are_absent() {
        let interfaces = [
            interface("slower", 2, "192.0.2.2"),
            interface("faster", 3, "192.0.2.3"),
        ];
        let adapters = HashMap::from([
            (
                "slower".to_owned(),
                Adapter {
                    allowed: true,
                    gateways: vec!["192.0.2.1".parse().unwrap()],
                    ipv4_metric: 50,
                    ipv6_metric: 0,
                    ..Adapter::default()
                },
            ),
            (
                "faster".to_owned(),
                Adapter {
                    allowed: true,
                    gateways: vec!["192.0.2.1".parse().unwrap()],
                    ipv4_metric: 10,
                    ipv6_metric: 10,
                    ..Adapter::default()
                },
            ),
        ]);
        assert_eq!(choose(&interfaces, &adapters, None).unwrap().index, 3);
    }

    #[test]
    fn isolated_ipv6_link_can_announce_without_a_gateway() {
        let interfaces = [
            interface("excluded", 2, "fe80::2"),
            interface("wired", 4, "fe80::4"),
        ];
        let adapters = HashMap::from([
            ("excluded".to_owned(), Adapter::default()),
            (
                "wired".to_owned(),
                Adapter {
                    allowed: true,
                    ..Adapter::default()
                },
            ),
        ]);

        let announcement = choose(&interfaces, &adapters, None).unwrap();
        assert_eq!(announcement.index, 4);
        assert_eq!(announcement.v4, None);
        assert_eq!(announcement.v6, Some("fe80::4".parse().unwrap()));
    }

    #[test]
    fn route_wins_then_eligible_gateway_and_temporary_ipv6() {
        let interfaces = [
            interface("virtual", 1, "172.20.0.1"),
            interface("wired", 2, "192.0.2.10"),
            interface("wifi", 3, "198.51.100.10"),
            interface("wifi", 3, "fe80::a"),
            interface("wifi", 3, "2001:db8::1"),
            interface("wifi", 3, "2001:db8::2"),
        ];
        let adapters = HashMap::from([
            ("virtual".to_owned(), Adapter::default()),
            (
                "wired".to_owned(),
                Adapter {
                    allowed: true,
                    gateways: vec!["192.0.2.1".parse().unwrap()],
                    ipv4_metric: 10,
                    ..Adapter::default()
                },
            ),
            (
                "wifi".to_owned(),
                Adapter {
                    allowed: true,
                    preferred_v6: [("2001:db8::2".parse().unwrap(), true)].into(),
                    ..Adapter::default()
                },
            ),
        ]);
        let wifi = choose(&interfaces, &adapters, Some(interfaces[2].ip())).unwrap();
        assert_eq!(wifi.index, 3);
        assert_eq!(wifi.v6, Some("2001:db8::2".parse().unwrap()));
        assert_eq!(
            choose(&interfaces, &adapters, Some(interfaces[0].ip()))
                .unwrap()
                .index,
            2
        );
        assert_eq!(choose(&interfaces, &adapters, None).unwrap().index, 2);
    }
}
