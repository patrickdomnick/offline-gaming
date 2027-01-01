# Graphics & Raytracing

`host-tv` uses **Bevy (`0.20.1`)** to render a tactile PlayLink-style 3D game-show stage that stays crisp and readable from across a living room while scaling smoothly from integrated laptop GPUs up to modern desktop raytracing hardware.

## Graphics Quality Tiers

| Tier | Rendering Features | Target Hardware |
| ---- | ------------------ | --------------- |
| **Low** | Lightweight lighting, minimal shadow overhead, crisp flat-lit materials, high readability | Older laptops, integrated GPUs, VMs, mini-PCs |
| **Medium** *(default)* | Standard PBR materials, soft directional key light, studio rim highlights, balanced shadow map | Modern laptops (Intel Iris / AMD Radeon iGPU / Apple Silicon M1–M4) |
| **High** | Full PBR studio lighting, high-resolution shadows, contact/grounding shadows, richer metallic/clearcoat sheen | Dedicated GPUs & recent Apple Silicon Pro/Max |
| **Experimental: Solari Path Tracing** | Feature-gated Bevy Solari real-time raytracing/path-tracing (`--features solari`) | RTX / modern raytracing-capable Vulkan & DX12 GPUs |

> **Important:** The phone web controller (`crates/client-web`) uses pure HTML/CSS/SVG + Web Audio and requires **zero** WebGPU or heavy 3D hardware on guest phones.

## Building & Running With Solari

Prebuilt release binaries (`-tv`) are compiled with `--features "desktop-audio,gamepad,solari"` so users can opt into the experimental raytracing mode when hardware supports it.

To build locally:

```bash
# Standard desktop host (audio + gamepad)
make run-tv

# Include experimental Solari raytracing support
make run-tv-solari
```

On Linux, install the Vulkan & windowing development headers first:

```bash
sudo apt-get install -y pkg-config libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev libvulkan-dev
```

## Hardware Compatibility Matrix

| Platform / GPU | Recommended Tier | Solari Support | Notes |
| -------------- | ---------------- | -------------- | ----- |
| **Windows — NVIDIA RTX 20/30/40/50** | High / Solari | Yes (Vulkan / DX12 RT) | Best target for experimental path tracing |
| **Windows — AMD RX 6000/7000/8000 / Intel Arc** | High | Experimental | Depends on current driver RT pipeline support |
| **Linux — NVIDIA / AMD RADV (Vulkan RT)** | High / Solari | Experimental | Requires up-to-date Vulkan RT drivers |
| **macOS — Apple Silicon (M1–M4)** | Medium / High | No (Metal fallback) | Automatically falls back cleanly to PBR |
| **Integrated GPUs (Intel UHD/Iris, older Vega)** | Low / Medium | No | Stays smooth and readable on couch TVs |
| **Raspberry Pi / Headless Server** | Use `host-headless` | N/A | Pair with `/tv` browser mirror if desired |

## Graceful Fallback

Because `solari` is strictly opt-in behind a Cargo feature flag and runtime graphics tier selector, systems without hardware raytracing support automatically remain on reliable rasterized PBR rendering without crashing.
