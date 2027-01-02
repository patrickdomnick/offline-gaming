use crate::doctor::probe_gpus;
use crate::tools::{cargo_cmd, command_output, run_cmd, target_dir};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct LocalBuildArgs<'a> {
    pub out_dir: Option<&'a Path>,
    pub solari: bool,
    pub adapter: Option<&'a str>,
    pub graphics: Option<&'a str>,
}

pub fn build_local_bundle(
    root: &Path,
    args: LocalBuildArgs<'_>,
    build_web_fn: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let gpu = probe_gpus();
    let detected_brand = gpu.preferred_discrete_brand();
    let adapter = args.adapter.or(detected_brand).unwrap_or("");
    let graphics = args.graphics.unwrap_or(if detected_brand.is_some() {
        "high"
    } else {
        "auto"
    });

    let default_out = root.join("dist").join(format!(
        "local-{}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    let out_dir = match args.out_dir {
        Some(p) if p.is_absolute() => p.to_path_buf(),
        Some(p) => root.join(p),
        None => default_out,
    };

    // 1. Ensure release WASM web client is built and embedded in crates/server/web-dist
    build_web_fn(root)?;

    // 2. Build host-headless and host-tv release binaries sequentially (friendly to 16 GB RAM)
    let mut hh = cargo_cmd(root);
    hh.args(["build", "--release", "-p", "host-headless"]);
    run_cmd(hh, "cargo build --release -p host-headless")?;

    let mut tv_features = "desktop-audio,gamepad".to_owned();
    if args.solari {
        tv_features.push_str(",solari");
    }
    let mut tv = cargo_cmd(root);
    tv.args([
        "build",
        "--release",
        "-p",
        "host-tv",
        "--features",
        &tv_features,
    ]);
    run_cmd(
        tv,
        &format!("cargo build --release -p host-tv --features {tv_features}"),
    )?;

    // 3. Stage bundle cleanly
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("failed to create {}: {e}", out_dir.display()))?;

    let exe = if cfg!(windows) { ".exe" } else { "" };
    let tdir = target_dir(root).join("release");
    let hh_name = format!("host-headless{exe}");
    let tv_name = format!("host-tv{exe}");

    let hh_dst = out_dir.join(&hh_name);
    let tv_dst = out_dir.join(&tv_name);
    std::fs::copy(tdir.join(&hh_name), &hh_dst)
        .map_err(|e| format!("failed to copy {hh_name}: {e}"))?;
    std::fs::copy(tdir.join(&tv_name), &tv_dst)
        .map_err(|e| format!("failed to copy {tv_name}: {e}"))?;

    for doc in ["LICENSE", "SECURITY.md"] {
        let src = root.join(doc);
        if src.is_file() {
            std::fs::copy(&src, out_dir.join(doc))
                .map_err(|e| format!("failed to copy {doc}: {e}"))?;
        }
    }

    // 4. Create starter hot-reloadable Visual Pack template (do not overwrite user edits)
    write_starter_pack(&out_dir)?;

    // 5. Write tailored launcher scripts
    if cfg!(windows) {
        write_windows_launchers(&out_dir, adapter, graphics)?;
    }

    // 6. Compute SHA-256 checksums and write build-manifest.json
    let hh_bytes = std::fs::read(&hh_dst).map_err(|e| format!("failed to read {hh_name}: {e}"))?;
    let tv_bytes = std::fs::read(&tv_dst).map_err(|e| format!("failed to read {tv_name}: {e}"))?;
    let hh_sha = sha256_hex(&hh_bytes);
    let tv_sha = sha256_hex(&tv_bytes);

    let git_commit = command_output("git", &["rev-parse", "--short", "HEAD"])
        .unwrap_or_else(|| "unknown".into());
    let rustc_ver = command_output("rustc", &["--version"]).unwrap_or_else(|| "unknown".into());
    let unix_ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let version = read_workspace_version(root).unwrap_or_else(|| "0.0.0".to_owned());

    let gpu_names_json: Vec<String> = gpu
        .devices
        .iter()
        .map(|d| {
            format!(
                "    \"{} ({}, Vulkan {})\"",
                json_escape(&d.name),
                json_escape(&d.device_type),
                json_escape(&d.api_version)
            )
        })
        .collect();

    let manifest = format!(
        "{{\n\
  \"version\": \"{}\",\n\
  \"git_commit\": \"{}\",\n\
  \"built_at_unix\": {unix_ts},\n\
  \"os\": \"{}\",\n\
  \"arch\": \"{}\",\n\
  \"rustc\": \"{}\",\n\
  \"tv_features\": \"{}\",\n\
  \"recommended_adapter\": \"{}\",\n\
  \"recommended_graphics\": \"{}\",\n\
  \"vulkan_rt_extensions\": {},\n\
  \"detected_gpus\": [\n{}\n  ],\n\
  \"binaries\": {{\n\
    \"{hh_name}\": {{\n\
      \"bytes\": {},\n\
      \"sha256\": \"{hh_sha}\"\n\
    }},\n\
    \"{tv_name}\": {{\n\
      \"bytes\": {},\n\
      \"sha256\": \"{tv_sha}\"\n\
    }}\n\
  }}\n\
}}\n",
        json_escape(&version),
        json_escape(&git_commit),
        json_escape(std::env::consts::OS),
        json_escape(std::env::consts::ARCH),
        json_escape(rustc_ver.lines().next().unwrap_or(&rustc_ver)),
        json_escape(&tv_features),
        json_escape(adapter),
        json_escape(graphics),
        gpu.has_rt_extensions,
        gpu_names_json.join(",\n"),
        hh_bytes.len(),
        tv_bytes.len(),
    );

    let manifest_path = out_dir.join("build-manifest.json");
    std::fs::write(&manifest_path, manifest)
        .map_err(|e| format!("failed to write {}: {e}", manifest_path.display()))?;

    println!("==> Local bundle ready at {}", out_dir.display());
    println!(
        "    host-headless: {} bytes (sha256: {hh_sha})",
        hh_bytes.len()
    );
    println!(
        "    host-tv:       {} bytes (sha256: {tv_sha})",
        tv_bytes.len()
    );
    println!("    tv features:   {tv_features}");
    println!(
        "    gpu profile:   adapter={} graphics={}",
        if adapter.is_empty() { "auto" } else { adapter },
        graphics
    );
    Ok(())
}

fn read_workspace_version(root: &Path) -> Option<String> {
    let cargo_toml = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let mut in_pkg = false;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if trimmed == "[workspace.package]" {
            in_pkg = true;
            continue;
        }
        if in_pkg && trimmed.starts_with('[') {
            break;
        }
        if in_pkg
            && let Some(rest) = trimmed.strip_prefix("version")
            && let Some(val) = rest.split('=').nth(1)
        {
            return Some(val.trim().trim_matches('"').to_owned());
        }
    }
    None
}

fn write_starter_pack(out_dir: &Path) -> Result<(), String> {
    let pack_dir = out_dir.join("packs").join("dev-sample-pack");
    std::fs::create_dir_all(&pack_dir)
        .map_err(|e| format!("failed to create {}: {e}", pack_dir.display()))?;

    let pack_json_path = pack_dir.join("pack.json");
    if !pack_json_path.exists() {
        let pack_json = r##"{
  "id": "dev-sample-pack",
  "name": "Dev Sample Pack",
  "author": "Local Dev Kit",
  "version": "1.0.0",
  "description": "Starter hot-reloadable Visual Pack template. Edit theme.json or drop cards/<key>.png while running with --watch-packs."
}
"##;
        std::fs::write(&pack_json_path, pack_json)
            .map_err(|e| format!("failed to write {}: {e}", pack_json_path.display()))?;
    }

    let theme_json_path = pack_dir.join("theme.json");
    if !theme_json_path.exists() {
        let theme_json = r##"{
  "bg_primary": "#10182b",
  "bg_secondary": "#1c2845",
  "surface": "#16213a",
  "accent_primary": "#38bdf8",
  "accent_secondary": "#f472b6",
  "accent_gold": "#facc15",
  "table_felt": "#134e4a",
  "spotlight_tint": "#e0f2fe"
}
"##;
        std::fs::write(&theme_json_path, theme_json)
            .map_err(|e| format!("failed to write {}: {e}", theme_json_path.display()))?;
    }

    let readme_path = pack_dir.join("README.txt");
    if !readme_path.exists() {
        let text = "Starter Visual Pack for local hot-reload testing.\r\n\
Edit theme.json or add cards/<card_key>.png / sfx/<cue>.wav and press F5 in host-tv (or wait ~1s with --watch-packs).\r\n\
See docs/wiki/Visual-Packs-and-Modding.md for all 250 card_key slots and 22 SFX cues.\r\n";
        std::fs::write(&readme_path, text)
            .map_err(|e| format!("failed to write {}: {e}", readme_path.display()))?;
    }

    Ok(())
}

fn write_windows_launchers(out_dir: &Path, adapter: &str, graphics: &str) -> Result<(), String> {
    let adapter_ps = if adapter.is_empty() {
        String::new()
    } else {
        format!("$env:WGPU_ADAPTER_NAME = '{adapter}'\r\n")
    };
    let adapter_cmd = if adapter.is_empty() {
        String::new()
    } else {
        format!("set WGPU_ADAPTER_NAME={adapter}\r\n")
    };

    let files: Vec<(&str, String)> = vec![
        (
            "launch-tv-vulkan.ps1",
            format!(
                "$ErrorActionPreference = 'Stop'\r\n\
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path\r\n\
$env:WGPU_BACKEND = 'vulkan'\r\n\
$env:WGPU_POWER_PREF = 'high'\r\n\
{adapter_ps}\
& (Join-Path $Here 'host-tv.exe') --graphics {graphics} --packs-dir (Join-Path $Here 'packs') --watch-packs @args\r\n"
            ),
        ),
        (
            "launch-tv-vulkan.cmd",
            format!(
                "@echo off\r\n\
setlocal\r\n\
set WGPU_BACKEND=vulkan\r\n\
set WGPU_POWER_PREF=high\r\n\
{adapter_cmd}\
\"%~dp0host-tv.exe\" --graphics {graphics} --packs-dir \"%~dp0packs\" --watch-packs %*\r\n"
            ),
        ),
        (
            "launch-tv-dx12.ps1",
            format!(
                "$ErrorActionPreference = 'Stop'\r\n\
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path\r\n\
$env:WGPU_BACKEND = 'dx12'\r\n\
$env:WGPU_POWER_PREF = 'high'\r\n\
{adapter_ps}\
& (Join-Path $Here 'host-tv.exe') --graphics {graphics} --packs-dir (Join-Path $Here 'packs') --watch-packs @args\r\n"
            ),
        ),
        (
            "launch-tv-igpu.ps1",
            "$ErrorActionPreference = 'Stop'\r\n\
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path\r\n\
$env:WGPU_BACKEND = 'vulkan'\r\n\
$env:WGPU_POWER_PREF = 'low'\r\n\
$env:WGPU_ADAPTER_NAME = 'AMD'\r\n\
& (Join-Path $Here 'host-tv.exe') --graphics medium --packs-dir (Join-Path $Here 'packs') --watch-packs @args\r\n"
                .to_owned(),
        ),
        (
            "launch-headless.ps1",
            "$ErrorActionPreference = 'Stop'\r\n\
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path\r\n\
& (Join-Path $Here 'host-headless.exe') --print-qr --packs-dir (Join-Path $Here 'packs') --watch-packs @args\r\n"
                .to_owned(),
        ),
        (
            "launch-headless.cmd",
            "@echo off\r\n\
setlocal\r\n\
\"%~dp0host-headless.exe\" --print-qr --packs-dir \"%~dp0packs\" --watch-packs %*\r\n"
                .to_owned(),
        ),
    ];

    for (name, content) in files {
        let path: PathBuf = out_dir.join(name);
        std::fs::write(&path, content)
            .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    }
    Ok(())
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Pure-Rust FIPS 180-4 SHA-256 returning lowercase hex.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.as_chunks::<64>().0 {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{word:08x}");
    }
    hex
}
