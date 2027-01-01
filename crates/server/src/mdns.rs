use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::net::Ipv4Addr;

const SERVICE_TYPE: &str = "_offlinegaming._tcp.local.";

/// Active mDNS/Bonjour advertisement handle unregistered cleanly on shutdown.
pub struct MdnsHandle {
    daemon: ServiceDaemon,
    service_fullname: String,
    pub url: String,
}

impl MdnsHandle {
    pub fn shutdown(self) {
        if let Err(err) = self.daemon.unregister(&self.service_fullname) {
            tracing::debug!(error = %err, "mDNS unregister returned non-fatal error");
        }
        if let Err(err) = self.daemon.shutdown() {
            tracing::debug!(error = %err, "mDNS daemon shutdown returned non-fatal error");
        }
    }
}

/// Registers `_offlinegaming._tcp.local.` and `<hostname>.local` pointing to `ip`.
/// Returns `None` (with a warning log) if multicast is unavailable in the host environment.
pub fn register_mdns(
    hostname: &str,
    ip: Ipv4Addr,
    port: u16,
    room_code: &str,
) -> Option<MdnsHandle> {
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(err) => {
            tracing::warn!(error = %err, "mDNS disabled: failed to initialize ServiceDaemon");
            return None;
        }
    };

    let instance_name = format!("OfflineGaming-{room_code}");
    let host_fqdn = format!("{hostname}.local.");
    let properties = [("room", room_code), ("path", "/")];

    let service_info = match ServiceInfo::new(
        SERVICE_TYPE,
        &instance_name,
        &host_fqdn,
        std::net::IpAddr::V4(ip),
        port,
        &properties[..],
    ) {
        Ok(info) => info,
        Err(err) => {
            tracing::warn!(error = %err, "mDNS disabled: failed to construct ServiceInfo");
            let _ = daemon.shutdown();
            return None;
        }
    };

    let service_fullname = service_info.get_fullname().to_owned();
    if let Err(err) = daemon.register(service_info) {
        tracing::warn!(error = %err, "mDNS disabled: failed to register service beacon");
        let _ = daemon.shutdown();
        return None;
    }

    let url = format!("http://{hostname}.local:{port}");
    tracing::info!(
        %url,
        %ip,
        service = SERVICE_TYPE,
        "Registered mDNS discovery beacon"
    );

    Some(MdnsHandle {
        daemon,
        service_fullname,
        url,
    })
}
