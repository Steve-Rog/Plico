//! Native DNS-SD through the Windows DNS Client. Plico opens no mDNS socket.

mod browse;
mod native;
mod registration;

pub(super) use browse::DnsSd;
