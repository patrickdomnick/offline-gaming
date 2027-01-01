# ADR 0003: Offline LAN HTTP & Zero-Config Discovery

- **Status:** Accepted
- **Date:** 2027-01-01

## Context

Guests bring mixed iOS and Android phones to a living room, cabin, train, or vacation rental where internet access may be unavailable or unreliable. Modern mobile browsers enforce strict rules around HTTPS, Web APIs, captive-portal detection, cellular fallback, and Wi-Fi AP/client isolation.

## Decision

1. **Serve plain HTTP + WebSocket on LAN (`http://<lan-ip>:<port>`, `ws://<lan-ip>:<port>/ws`)**
   - Avoid self-signed HTTPS certificates because guests cannot safely click through certificate warnings on WebSocket upgrades without installing custom root CAs.
   - Strictly avoid browser APIs requiring secure contexts (`https://`) or COOP/COEP headers: no `SharedArrayBuffer`, no `navigator.gpu` (WebGPU), no `serviceWorker`, and no clipboard-only flows.
2. **Multi-layer zero-config discovery**
   - **SVG QR code** rendered offline directly on the TV lobby using `qrcode` (`0.15.0`) pointing to the host's primary reachable LAN IPv4 URL (never `127.0.0.1` when a LAN interface exists).
   - **Explicit fallback URL list** shown on the TV stage for laptops with multiple network adapters (Ethernet, Wi-Fi, hotspot, virtual VPN adapters).
   - **mDNS advertising** via `mdns-sd` (`0.23.1`): friendly `.local` hostname (e.g., `http://offline-gaming.local:<port>`) plus `_offlinegaming._tcp.local.` service beacon for future native Android/iOS companion discovery.
3. **Resilient reconnection & offline UX**
   - Persist `SessionToken` in `localStorage` so locking a phone, switching apps, or briefly toggling cellular data automatically rejoins the same seat without losing turn state.
   - Document practical field workarounds (disable cellular assist/private DNS/VPN, watch for router/hotspot client isolation) prominently in `docs/wiki/Getting-Started.md`.

## Consequences

### Positive
- True zero-install, zero-internet join flow: point camera at TV QR code, tap banner, play immediately.
- Zero reliance on external DNS, STUN/TURN servers, or cloud relays.

### Trade-offs
- Traffic is unencrypted on the local network; acceptable for trusted home/hotspot party play (explicitly documented in `SECURITY.md`).
- Some corporate/hotel Wi-Fi networks enable AP client isolation, requiring either a personal phone hotspot or a travel router.
