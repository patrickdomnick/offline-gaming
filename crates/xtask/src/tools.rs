use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const WASM_BINDGEN_VERSION: &str = "0.2.132";
pub const CARGO_DENY_VERSION: &str = "0.22.3";

pub fn run_cmd(mut cmd: Command, label: &str) -> Result<(), String> {
    eprintln!("==> {label}");
    let status = cmd
        .status()
        .map_err(|e| format!("failed to spawn `{label}`: {e}"))?;
    if !status.success() {
        return Err(format!("`{label}` failed with exit status {status}"));
    }
    Ok(())
}

pub fn command_exists(name: &str) -> bool {
    let mut probe = if cfg!(windows) {
        let mut c = Command::new("where");
        c.arg(name);
        c
    } else {
        let mut c = Command::new("which");
        c.arg(name);
        c
    };
    probe
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if text.is_empty() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        if err.is_empty() { None } else { Some(err) }
    } else {
        Some(text)
    }
}

pub fn cargo_bin_dir() -> Result<PathBuf, String> {
    std::env::var_os("CARGO_HOME")
        .map(|p| PathBuf::from(p).join("bin"))
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|p| PathBuf::from(p).join(".cargo").join("bin"))
        })
        .ok_or_else(|| "could not determine Cargo bin directory".to_owned())
}

pub fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"))
}

pub fn cargo_cmd(root: &Path) -> Command {
    let mut c = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()));
    c.current_dir(root);
    c
}

pub fn npm_cmd(root: &Path) -> Command {
    let bin = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let mut c = Command::new(bin);
    c.current_dir(root);
    c
}

fn curl_bin() -> &'static str {
    if cfg!(windows) { "curl.exe" } else { "curl" }
}

fn tar_bin() -> &'static str {
    if cfg!(windows) { "tar.exe" } else { "tar" }
}

fn exe_ext() -> &'static str {
    if cfg!(windows) { ".exe" } else { "" }
}

fn make_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("{prefix}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("failed to create temp dir: {e}"))?;
    Ok(dir)
}

fn download_file(url: &str, dest: &Path, label: &str) -> Result<(), String> {
    let mut curl = Command::new(curl_bin());
    curl.args(["-fsSL", "-o"]).arg(dest).arg(url);
    run_cmd(curl, label)
}

fn extract_archive(archive: &Path, dest: &Path, label: &str) -> Result<(), String> {
    let mut tar = Command::new(tar_bin());
    tar.args(["-xf"]).arg(archive).args(["-C"]).arg(dest);
    if run_cmd(tar, label).is_ok() {
        return Ok(());
    }
    if cfg!(windows)
        && archive
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        let mut ps = Command::new("powershell.exe");
        ps.args([
            "-NoProfile",
            "-Command",
            &format!(
                "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                archive.display(),
                dest.display()
            ),
        ]);
        return run_cmd(ps, &format!("{label} (Expand-Archive fallback)"));
    }
    Err(format!("failed to extract {}", archive.display()))
}

fn find_file_recursive(dir: &Path, file_name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file_recursive(&path, file_name) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(file_name))
        {
            return Some(path);
        }
    }
    None
}

fn install_binary_from_archive(
    url: &str,
    archive_name: &str,
    bin_file_name: &str,
    install_dir: &Path,
    label: &str,
) -> Result<PathBuf, String> {
    let tmp_dir = make_temp_dir(&format!("xtask-{}", bin_file_name.replace('.', "-")))?;
    let archive = tmp_dir.join(archive_name);
    let result = (|| -> Result<PathBuf, String> {
        download_file(url, &archive, &format!("download {label}"))?;
        extract_archive(&archive, &tmp_dir, &format!("extract {label}"))?;
        let src = find_file_recursive(&tmp_dir, bin_file_name).ok_or_else(|| {
            format!("could not locate '{bin_file_name}' inside archive from {url}")
        })?;
        let dst = install_dir.join(bin_file_name);
        std::fs::copy(&src, &dst)
            .map_err(|e| format!("failed to copy {} -> {}: {e}", src.display(), dst.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&dst)
                .map_err(|e| e.to_string())?
                .permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&dst, perms).map_err(|e| e.to_string())?;
        }
        Ok(dst)
    })();
    let _ = std::fs::remove_dir_all(&tmp_dir);
    result
}

fn resolve_github_latest_tag(repo: &str) -> Result<String, String> {
    let url = format!("https://github.com/{repo}/releases/latest");
    let null_out = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let out = Command::new(curl_bin())
        .args(["-fsSL", "-o", null_out, "-w", "%{url_effective}", &url])
        .output()
        .map_err(|e| format!("failed to resolve latest tag for {repo}: {e}"))?;
    if !out.status.success() {
        return Err(format!("could not query latest release for {repo}"));
    }
    let effective = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let tag = effective
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && *s != "latest")
        .ok_or_else(|| format!("unexpected redirect URL for {repo}: {effective}"))?;
    Ok(tag.to_owned())
}

fn host_triple_msvc_musl() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("x86_64-pc-windows-msvc"),
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-musl"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        (os, arch) => Err(format!(
            "unsupported platform for prebuilt tools: {os}/{arch}"
        )),
    }
}

pub fn install_wasm_bindgen(install_dir: &Path) -> Result<(), String> {
    let installed = command_output("wasm-bindgen", &["--version"])
        .is_some_and(|v| v.contains(WASM_BINDGEN_VERSION));
    if installed {
        eprintln!("==> wasm-bindgen {WASM_BINDGEN_VERSION} already installed");
        return Ok(());
    }
    let triple = host_triple_msvc_musl()?;
    let url = format!(
        "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/{WASM_BINDGEN_VERSION}/wasm-bindgen-{WASM_BINDGEN_VERSION}-{triple}.tar.gz"
    );
    let bin = format!("wasm-bindgen{}", exe_ext());
    let dst = install_binary_from_archive(
        &url,
        "wbg.tar.gz",
        &bin,
        install_dir,
        &format!("wasm-bindgen-cli {WASM_BINDGEN_VERSION}"),
    )?;
    eprintln!(
        "==> Installed wasm-bindgen {WASM_BINDGEN_VERSION} to {}",
        dst.display()
    );
    Ok(())
}

pub fn install_cargo_deny(install_dir: &Path) -> Result<(), String> {
    if command_output("cargo-deny", &["--version"]).is_some_and(|v| v.contains(CARGO_DENY_VERSION))
    {
        eprintln!("==> cargo-deny {CARGO_DENY_VERSION} already installed");
        return Ok(());
    }
    let triple = host_triple_msvc_musl()?;
    let url = format!(
        "https://github.com/EmbarkStudios/cargo-deny/releases/download/{CARGO_DENY_VERSION}/cargo-deny-{CARGO_DENY_VERSION}-{triple}.tar.gz"
    );
    let bin = format!("cargo-deny{}", exe_ext());
    let dst = install_binary_from_archive(
        &url,
        "cargo-deny.tar.gz",
        &bin,
        install_dir,
        &format!("cargo-deny {CARGO_DENY_VERSION}"),
    )?;
    eprintln!(
        "==> Installed cargo-deny {CARGO_DENY_VERSION} to {}",
        dst.display()
    );
    Ok(())
}

pub fn install_cargo_nextest(install_dir: &Path) -> Result<(), String> {
    if let Some(ver) = command_output("cargo-nextest", &["--version"]) {
        eprintln!(
            "==> cargo-nextest already installed ({})",
            ver.lines().next().unwrap_or(&ver)
        );
        return Ok(());
    }
    let target = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-tar",
        ("linux", "x86_64") => "linux",
        ("macos", _) => "mac",
        (os, arch) => {
            return Err(format!(
                "unsupported platform for prebuilt cargo-nextest: {os}/{arch}"
            ));
        }
    };
    let url = format!("https://get.nexte.st/latest/{target}");
    let bin = format!("cargo-nextest{}", exe_ext());
    let dst = install_binary_from_archive(
        &url,
        "cargo-nextest.tar.gz",
        &bin,
        install_dir,
        "cargo-nextest",
    )?;
    eprintln!("==> Installed cargo-nextest to {}", dst.display());
    Ok(())
}

pub fn install_trunk(install_dir: &Path) -> Result<(), String> {
    if let Some(ver) = command_output("trunk", &["--version"]) {
        eprintln!("==> trunk already installed ({ver})");
        return Ok(());
    }
    let tag = resolve_github_latest_tag("trunk-rs/trunk")?;
    let (asset, archive_name) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => ("trunk-x86_64-pc-windows-msvc.zip", "trunk.zip"),
        ("linux", "x86_64") => ("trunk-x86_64-unknown-linux-musl.tar.gz", "trunk.tar.gz"),
        ("macos", "aarch64") => ("trunk-aarch64-apple-darwin.tar.gz", "trunk.tar.gz"),
        ("macos", "x86_64") => ("trunk-x86_64-apple-darwin.tar.gz", "trunk.tar.gz"),
        (os, arch) => {
            return Err(format!(
                "unsupported platform for prebuilt trunk: {os}/{arch}"
            ));
        }
    };
    let url = format!("https://github.com/trunk-rs/trunk/releases/download/{tag}/{asset}");
    let bin = format!("trunk{}", exe_ext());
    let dst = install_binary_from_archive(
        &url,
        archive_name,
        &bin,
        install_dir,
        &format!("trunk {tag}"),
    )?;
    eprintln!("==> Installed trunk {tag} to {}", dst.display());
    Ok(())
}

pub fn install_bacon(install_dir: &Path) -> Result<(), String> {
    if let Some(ver) = command_output("bacon", &["--version"]) {
        eprintln!("==> bacon already installed ({ver})");
        return Ok(());
    }
    let tag = resolve_github_latest_tag("Canop/bacon")?;
    let (asset, archive_name) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => (
            format!("bacon-{tag}-x86_64-pc-windows-gnu.zip"),
            "bacon.zip",
        ),
        ("linux", "x86_64") => (
            format!("bacon-{tag}-x86_64-unknown-linux-musl.tar.gz"),
            "bacon.tar.gz",
        ),
        ("macos", "aarch64") => (
            format!("bacon-{tag}-aarch64-apple-darwin.tar.gz"),
            "bacon.tar.gz",
        ),
        ("macos", "x86_64") => (
            format!("bacon-{tag}-x86_64-apple-darwin.tar.gz"),
            "bacon.tar.gz",
        ),
        (os, arch) => {
            return Err(format!(
                "unsupported platform for prebuilt bacon: {os}/{arch}"
            ));
        }
    };
    let url = format!("https://github.com/Canop/bacon/releases/download/{tag}/{asset}");
    let bin = format!("bacon{}", exe_ext());
    let dst = install_binary_from_archive(
        &url,
        archive_name,
        &bin,
        install_dir,
        &format!("bacon {tag}"),
    )?;
    eprintln!("==> Installed bacon {tag} to {}", dst.display());
    Ok(())
}

pub fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        total = total.saturating_add(dir_size_bytes(&entry.path()));
    }
    total
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub fn find_browser_executable() -> Option<PathBuf> {
    if let Some(custom) = std::env::var_os("CHROME_PATH") {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut candidates = vec![
        PathBuf::from("/usr/bin/google-chrome"),
        PathBuf::from("/usr/bin/chromium"),
        PathBuf::from("/usr/bin/chromium-browser"),
        PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
    ];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join(r"Google\Chrome\Application\chrome.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}
