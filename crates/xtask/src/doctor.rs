use crate::tools::{
    CARGO_DENY_VERSION, WASM_BINDGEN_VERSION, command_output, dir_size_bytes,
    find_browser_executable, format_bytes, target_dir,
};
use flate2::Compression;
use flate2::write::GzEncoder;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct GpuDevice {
    pub name: String,
    pub device_type: String,
    pub api_version: String,
}

#[derive(Debug, Clone, Default)]
pub struct GpuReport {
    pub devices: Vec<GpuDevice>,
    pub has_rt_extensions: bool,
}

impl GpuReport {
    pub fn preferred_discrete_brand(&self) -> Option<&'static str> {
        for dev in &self.devices {
            if dev.device_type.contains("DISCRETE") {
                let lower = dev.name.to_ascii_lowercase();
                if lower.contains("nvidia") || lower.contains("geforce") {
                    return Some("NVIDIA");
                }
                if lower.contains("amd") || lower.contains("radeon") {
                    return Some("AMD");
                }
                if lower.contains("intel") || lower.contains("arc") {
                    return Some("Intel");
                }
            }
        }
        None
    }
}

pub fn probe_gpus() -> GpuReport {
    let mut report = GpuReport::default();
    let Some(summary) = command_output("vulkaninfo", &["--summary"]) else {
        return report;
    };

    let mut cur_name: Option<String> = None;
    let mut cur_type: Option<String> = None;
    let mut cur_api: Option<String> = None;

    let flush = |report: &mut GpuReport,
                 name: &mut Option<String>,
                 dtype: &mut Option<String>,
                 api: &mut Option<String>| {
        if let Some(n) = name.take() {
            report.devices.push(GpuDevice {
                name: n,
                device_type: dtype.take().unwrap_or_else(|| "UNKNOWN".to_owned()),
                api_version: api.take().unwrap_or_else(|| "unknown".to_owned()),
            });
        }
    };

    for raw in summary.lines() {
        let line = raw.trim();
        if line.starts_with("GPU") && line.ends_with(':') {
            flush(&mut report, &mut cur_name, &mut cur_type, &mut cur_api);
        } else if let Some(val) = line.strip_prefix("apiVersion") {
            cur_api = val.split('=').nth(1).map(|s| s.trim().to_owned());
        } else if let Some(val) = line.strip_prefix("deviceType") {
            cur_type = val
                .split('=')
                .nth(1)
                .map(|s| s.trim().replace("PHYSICAL_DEVICE_TYPE_", ""));
        } else if let Some(val) = line.strip_prefix("deviceName") {
            cur_name = val.split('=').nth(1).map(|s| s.trim().to_owned());
        }
    }
    flush(&mut report, &mut cur_name, &mut cur_type, &mut cur_api);

    if let Some(full) = command_output("vulkaninfo", &[]) {
        report.has_rt_extensions = full.contains("VK_KHR_ray_tracing_pipeline")
            || full.contains("VK_KHR_ray_query")
            || full.contains("VK_KHR_acceleration_structure");
    }

    report
}

fn print_status(ok: bool, label: &str, detail: &str) {
    let tag = if ok { "OK  " } else { "MISS" };
    println!("  [{tag}] {label:<24} {detail}");
}

fn print_info(label: &str, detail: &str) {
    println!("  [INFO] {label:<24} {detail}");
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or(s).trim()
}

pub fn cmd_doctor(root: &Path) -> Result<(), String> {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    println!("=== Offline Gaming Arena — Environment Doctor ===");
    println!(
        "Host: {}/{} | Logical CPUs: {cores}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );

    println!("\n-- Rust Toolchain --");
    match command_output("rustc", &["--version"]) {
        Some(v) => print_status(true, "rustc", first_line(&v)),
        None => print_status(false, "rustc", "not found on PATH"),
    }
    match command_output("cargo", &["--version"]) {
        Some(v) => print_status(true, "cargo", first_line(&v)),
        None => print_status(false, "cargo", "not found on PATH"),
    }
    let targets = command_output("rustup", &["target", "list", "--installed"]).unwrap_or_default();
    let has_wasm = targets
        .lines()
        .any(|l| l.trim() == "wasm32-unknown-unknown");
    print_status(
        has_wasm,
        "wasm32-unknown-unknown",
        if has_wasm {
            "installed"
        } else {
            "run `cargo xtask setup`"
        },
    );
    let comps = command_output("rustup", &["component", "list", "--installed"]).unwrap_or_default();
    let has_rustfmt = comps.lines().any(|l| l.trim().starts_with("rustfmt"));
    let has_clippy = comps.lines().any(|l| l.trim().starts_with("clippy"));
    print_status(
        has_rustfmt,
        "rustfmt",
        if has_rustfmt { "installed" } else { "missing" },
    );
    print_status(
        has_clippy,
        "clippy",
        if has_clippy { "installed" } else { "missing" },
    );

    println!("\n-- Build & Dev Tools --");
    let wbg = command_output("wasm-bindgen", &["--version"]);
    match &wbg {
        Some(v) if v.contains(WASM_BINDGEN_VERSION) => {
            print_status(true, "wasm-bindgen", first_line(v))
        }
        Some(v) => print_status(
            false,
            "wasm-bindgen",
            &format!("{} (expected {WASM_BINDGEN_VERSION})", first_line(v)),
        ),
        None => print_status(
            false,
            "wasm-bindgen",
            &format!("missing (expected {WASM_BINDGEN_VERSION})"),
        ),
    }
    match command_output("wasm-opt", &["--version"]) {
        Some(v) => print_status(true, "wasm-opt", first_line(&v)),
        None => print_status(false, "wasm-opt", "optional"),
    }
    match command_output("trunk", &["--version"]) {
        Some(v) => print_status(true, "trunk", first_line(&v)),
        None => print_status(false, "trunk", "optional (`cargo xtask setup --dev-tools`)"),
    }
    match command_output("bacon", &["--version"]) {
        Some(v) => print_status(true, "bacon", first_line(&v)),
        None => print_status(false, "bacon", "optional (`cargo xtask setup --dev-tools`)"),
    }
    match command_output("cargo-nextest", &["--version"]) {
        Some(v) => print_status(true, "cargo-nextest", first_line(&v)),
        None => print_status(
            false,
            "cargo-nextest",
            "optional (`cargo xtask setup --dev-tools`)",
        ),
    }
    match command_output("cargo-deny", &["--version"]) {
        Some(v) if v.contains(CARGO_DENY_VERSION) => {
            print_status(true, "cargo-deny", first_line(&v))
        }
        Some(v) => print_status(
            true,
            "cargo-deny",
            &format!("{} (repo pins {CARGO_DENY_VERSION})", first_line(&v)),
        ),
        None => print_status(
            false,
            "cargo-deny",
            "optional (`cargo xtask setup --dev-tools`)",
        ),
    }

    println!("\n-- Web & E2E Tooling --");
    match command_output("node", &["--version"]) {
        Some(v) => print_status(true, "node", first_line(&v)),
        None => print_status(false, "node", "not found on PATH"),
    }
    let npm_bin = if cfg!(windows) { "npm.cmd" } else { "npm" };
    match command_output(npm_bin, &["--version"]) {
        Some(v) => print_status(true, "npm", first_line(&v)),
        None => print_status(false, "npm", "not found on PATH"),
    }
    let has_node_modules = root.join("node_modules/playwright-core").is_dir();
    print_status(
        has_node_modules,
        "playwright-core",
        if has_node_modules {
            "node_modules/playwright-core ready"
        } else {
            "missing (`cargo xtask setup`)"
        },
    );
    match find_browser_executable() {
        Some(p) => print_status(true, "Chrome/Edge", &p.display().to_string()),
        None => print_status(false, "Chrome/Edge", "no system Chrome or Edge found"),
    }

    println!("\n-- Cached Artifacts --");
    let web_wasm = root.join("crates/server/web-dist/pkg/client_web_bg.wasm");
    if web_wasm.is_file() {
        let raw = std::fs::read(&web_wasm).unwrap_or_default();
        let mut enc = GzEncoder::new(Vec::new(), Compression::best());
        let _ = enc.write_all(&raw);
        let gz = enc.finish().unwrap_or_default();
        print_status(
            true,
            "web-dist WASM",
            &format!(
                "{} raw / {} gz",
                format_bytes(raw.len() as u64),
                format_bytes(gz.len() as u64)
            ),
        );
    } else {
        print_status(false, "web-dist WASM", "not built yet");
    }

    let exe = if cfg!(windows) { ".exe" } else { "" };
    let tdir = target_dir(root);
    for (label, rel) in [
        ("host-headless (debug)", format!("debug/host-headless{exe}")),
        (
            "host-headless (release)",
            format!("release/host-headless{exe}"),
        ),
        ("host-tv (debug)", format!("debug/host-tv{exe}")),
        ("host-tv (release)", format!("release/host-tv{exe}")),
    ] {
        let p = tdir.join(&rel);
        if p.is_file() {
            let sz = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            print_status(true, label, &format_bytes(sz));
        } else {
            print_status(false, label, "not built yet");
        }
    }

    let dist_dir = root.join("dist").join(format!(
        "local-{}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    let manifest_path = dist_dir.join("build-manifest.json");
    if manifest_path.is_file() {
        print_status(true, "local bundle", &dist_dir.display().to_string());
    } else {
        print_status(
            false,
            "local bundle",
            "not built (`cargo xtask build-local`)",
        );
    }

    if tdir.is_dir() {
        print_info("target/ size", &format_bytes(dir_size_bytes(&tdir)));
    }

    println!("\n-- GPU / Graphics Profile --");
    let gpu = probe_gpus();
    if gpu.devices.is_empty() {
        print_info("Vulkan GPUs", "vulkaninfo unavailable or no devices found");
    } else {
        for (idx, dev) in gpu.devices.iter().enumerate() {
            print_info(
                &format!("GPU{idx}"),
                &format!(
                    "{} ({}, Vulkan {})",
                    dev.name, dev.device_type, dev.api_version
                ),
            );
        }
        print_info(
            "Vulkan RT Extensions",
            if gpu.has_rt_extensions {
                "supported (Solari path tracing eligible)"
            } else {
                "absent (use High PBR; Solari gracefully falls back to High)"
            },
        );
    }

    println!("\n-- Recommended host-tv Profile --");
    match gpu.preferred_discrete_brand() {
        Some(brand) => {
            if cfg!(windows) {
                println!(
                    "  PowerShell: $env:WGPU_BACKEND='vulkan'; $env:WGPU_POWER_PREF='high'; $env:WGPU_ADAPTER_NAME='{brand}'"
                );
            } else {
                println!(
                    "  Env: WGPU_BACKEND=vulkan WGPU_POWER_PREF=high WGPU_ADAPTER_NAME={brand}"
                );
            }
            if gpu.has_rt_extensions {
                println!(
                    "  Command:    cargo xtask dev --tv --watch-packs --backend vulkan --adapter {brand} --graphics solari"
                );
            } else {
                println!(
                    "  Command:    cargo xtask dev --tv --watch-packs --backend vulkan --adapter {brand} --graphics high"
                );
            }
        }
        None => {
            println!("  Command:    cargo xtask dev --tv --watch-packs --graphics auto");
        }
    }

    Ok(())
}
