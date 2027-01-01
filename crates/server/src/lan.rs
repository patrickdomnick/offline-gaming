use qrcode::render::svg;
use qrcode::{Color, QrCode};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};

/// Sanitizes an mDNS hostname label (without `.local`).
pub fn sanitize_mdns_hostname(raw: &str) -> String {
    let stripped = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    let without_local = stripped.strip_suffix(".local").unwrap_or(&stripped);
    let cleaned: String = without_local
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "play".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Detects usable local LAN IPv4 addresses, putting the default-route interface first.
pub fn detect_lan_ipv4_addrs() -> Vec<Ipv4Addr> {
    let mut addrs = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(IpAddr::V4(primary)) = local_ip_address::local_ip()
        && is_usable_lan_ipv4(primary)
        && seen.insert(primary)
    {
        addrs.push(primary);
    }

    if let Ok(interfaces) = local_ip_address::list_afinet_netifas() {
        let mut private_extras = Vec::new();
        let mut other_extras = Vec::new();

        for (_name, ip) in interfaces {
            if let IpAddr::V4(v4) = ip
                && is_usable_lan_ipv4(v4)
                && seen.insert(v4)
            {
                if v4.is_private() {
                    private_extras.push(v4);
                } else {
                    other_extras.push(v4);
                }
            }
        }

        addrs.extend(private_extras);
        addrs.extend(other_extras);
    }

    if addrs.is_empty() {
        addrs.push(Ipv4Addr::LOCALHOST);
    }

    addrs
}

fn is_usable_lan_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() && !ip.is_multicast()
}

/// Formats an HTTP base URL for an IP address and port.
pub fn format_http_url(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V4(v4) => format!("http://{v4}:{port}"),
        IpAddr::V6(v6) => format!("http://[{v6}]:{port}"),
    }
}

/// Builds reachable phone join URLs and selects the primary URL (raw IPv4 for broad phone support).
pub fn build_host_urls(bind_addr: IpAddr, port: u16) -> (Vec<String>, Option<Ipv4Addr>) {
    if bind_addr.is_unspecified() {
        let lan_ips = detect_lan_ipv4_addrs();
        let primary_v4 = lan_ips.iter().copied().find(|ip| is_usable_lan_ipv4(*ip));
        let urls = lan_ips
            .into_iter()
            .map(|ip| format_http_url(IpAddr::V4(ip), port))
            .collect();
        (urls, primary_v4)
    } else {
        let primary_v4 = match bind_addr {
            IpAddr::V4(v4) if is_usable_lan_ipv4(v4) => Some(v4),
            _ => None,
        };
        (vec![format_http_url(bind_addr, port)], primary_v4)
    }
}

/// Renders a crisp dark-on-white SVG QR code with quiet zone for reliable phone scanning.
pub fn render_qr_svg(url: &str) -> String {
    match QrCode::new(url.as_bytes()) {
        Ok(code) => code
            .render::<svg::Color<'_>>()
            .min_dimensions(240, 240)
            .quiet_zone(true)
            .dark_color(svg::Color("#0f172a"))
            .light_color(svg::Color("#ffffff"))
            .build(),
        Err(_) => String::new(),
    }
}

/// Renders a compact Unicode half-block QR code suitable for dark terminal banners.
pub fn render_terminal_qr(url: &str) -> String {
    let Ok(code) = QrCode::new(url.as_bytes()) else {
        return String::new();
    };

    let width = code.width();
    let colors = code.to_colors();
    let quiet = 2usize;
    let total = width + quiet * 2;

    let is_light = |x: usize, y: usize| -> bool {
        if x < quiet || y < quiet || x >= width + quiet || y >= width + quiet {
            return true;
        }
        let inner_x = x - quiet;
        let inner_y = y - quiet;
        matches!(colors[inner_y * width + inner_x], Color::Light)
    };

    let mut out = String::new();
    let mut y = 0usize;
    while y < total {
        for x in 0..total {
            let top = is_light(x, y);
            let bottom = if y + 1 < total {
                is_light(x, y + 1)
            } else {
                true
            };
            let ch = match (top, bottom) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            };
            out.push(ch);
        }
        if y + 2 < total {
            out.push('\n');
        }
        y += 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_mdns_hostname() {
        assert_eq!(sanitize_mdns_hostname("Play.local."), "play");
        assert_eq!(sanitize_mdns_hostname("  game_night! "), "gamenight");
        assert_eq!(sanitize_mdns_hostname("---"), "play");
        assert_eq!(sanitize_mdns_hostname("Party-TV.LOCAL"), "party-tv");
    }

    #[test]
    fn renders_svg_and_terminal_qr() {
        let svg = render_qr_svg("http://192.168.1.42:8080");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));

        let term = render_terminal_qr("http://192.168.1.42:8080");
        assert!(term.contains('█'));
        assert!(term.lines().count() > 5);
    }
}
