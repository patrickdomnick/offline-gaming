# Getting Started

## 1. Run the Host

### Option A: 3D TV Host (`host-tv`) — Recommended for Living Rooms

Download the `-tv` archive for your OS from [Releases](https://github.com/patrickdomnick/offline-gaming/releases), extract it, and run:

- **macOS / Linux**: `./host-tv`
- **Windows**: `host-tv.exe`

Optional custom directories (for persisted presets and zero-code [Visual Packs](Visual-Packs-and-Modding.md)):

```bash
./host-tv --data-dir ./data --packs-dir ./packs
```

From source (cross-platform via `cargo xtask` on Windows, macOS, and Linux):

```bash
cargo xtask setup
cargo xtask dev --watch-packs          # Headless LAN server + auto Trunk live reload on :8081 if installed
cargo xtask dev --tv --watch-packs     # Fast incremental 3D TV host (dynamic_linking)
# Or launch Bevy Solari path tracing directly (use WGPU_BACKEND=vulkan on Windows NVIDIA):
cargo run -p host-tv --features "desktop-audio,gamepad,solari" -- --graphics solari --watch-packs
```

On macOS/Linux with `make`, `make setup`, `make run-tv`, and `make run-tv-solari` are also available.

### Option B: Headless LAN Host (`host-headless`) — No GPU Needed

Great for mini-PCs, Raspberry Pi, or displaying the browser mirror at `http://<lan-ip>:<port>/tv`:

- **macOS / Linux**: `./host-headless`
- **Windows**: `host-headless.exe`

With optional custom Visual Packs directory (defaults to `<data_dir>/packs`, or the OS config directory when neither flag is set):

```bash
./host-headless --data-dir ./data --packs-dir ./packs
```

From source:

```bash
make run-headless
```

### Firewall Prompt

On first launch, **Windows Defender Firewall** or **macOS Firewall** may ask whether to allow incoming connections on your local network. Click **Allow** for **Private networks** so guests' phones can reach the HTTP/WebSocket port.

## 2. Connect Guest Phones

1. Connect the TV host and every player's phone to the **same local Wi-Fi network** (or a personal mobile hotspot / travel router).
2. Point any phone camera at the **QR code** displayed on the TV lobby.
3. Tap the opened `http://...` banner — the embedded Leptos WASM controller loads instantly with zero app install.
4. Pick a name and one of the 8 PlayLink studio avatars (Nova, Blaze, Volt, Mint, Orbit, Coral, Frost, Spark), then tap **Join**.
5. Optional: If a phone has trouble scanning, type one of the fallback URLs listed below the QR code (or the mDNS address `http://play.local:<port>`).

## 3. Switch Games, Seats & Visual Packs

- **8 Games, Up to 8 Seats (`MAX_ROOM_SEATS = 8`):** Choose any of the 8 built-in titles (`cabo`, `uno`, `flip7`, `flip7-vengeance`, `nope`, `skyjo`, `exploding-kittens`, `wizard`) from the lobby. See [Game Catalog & Rules](Game-Catalog-and-Rules.md).
- **Automatic Spectator Balancing:** Switching to a game with a smaller player cap trims excess bots first and demotes excess human players (non-host from the back) to **Spectator**. Switching to a larger-cap game automatically promotes waiting Spectators in join order.
- **Zero-Code Visual Packs:** From the Host phone lobby, select an installed theme per game, upload a `.zip` pack, hot-reload `--packs-dir`, or delete packs. See [Visual Packs & Modding](Visual-Packs-and-Modding.md).

## 4. Offline Wi-Fi & Hotspot Troubleshooting

Offline LAN party setups occasionally hit quirks on modern smartphones. Here is the quick fix list:

| Symptom | Cause | Fix |
| ------- | ----- | --- |
| QR link loads forever on iOS/Android | **Cellular Assist / Wi-Fi Assist** or **Adaptive Wi-Fi** routes HTTP over mobile data because the Wi-Fi has no internet | Temporarily enable **Airplane Mode**, then turn **Wi-Fi back ON** (or disable Wi-Fi Assist / Switch to mobile data automatically). |
| `http://192.168.x.x` fails to connect | **Active VPN / Tailscale / Corporate Tunnel** hijacking private subnet traffic | Pause any VPN on both the host and affected phone for the game night. |
| One phone connects, another times out | **AP / Client Isolation** enabled on hotel, dorm, cafe, or guest Wi-Fi | Switch to a **primary home SSID** (disable "Guest Network" isolation), use a cheap travel router, or turn on a **phone Personal Hotspot** (the host laptop joins it too). |
| Host displays wrong IP (`10.x`, `172.x`, Docker, WSL) | Multiple virtual network adapters present | Try the alternate LAN URLs shown on the TV lobby, usually `192.168.x.x` or `172.20.10.x` (iPhone hotspot). |
| `http://play.local` doesn't resolve | Android/router blocks multicast DNS (`.local`) | Use the numeric IPv4 URL or scan the QR code directly. |
| Locked phone kicked me out? | Browser suspended WebSocket | Unlock and reopen the tab — your opaque `SessionToken` in `localStorage` automatically reclaims your seat. |
| No sound on phone | Mobile browser autoplay policy | Tap any button once (Web Audio unlocks on the first user gesture) and check the mute switch on iOS. |

## 5. Playing Solo or Testing With Bots

Need extra seats? Click **Add Bot** in the TV lobby (or from the host player's phone) to fill up to the active game's player limit with smart AI bots across all 8 games.
