use clap::{Parser, Subcommand};
use flate2::Compression;
use flate2::write::GzEncoder;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};

const WASM_BINDGEN_VERSION: &str = "0.2.132";
const DEFAULT_MAX_GZIP_KB: u64 = 2500;

#[derive(Debug, Parser)]
#[command(
    name = "xtask",
    about = "Cross-platform workspace task runner for Offline Gaming Arena"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Task,
}

#[derive(Debug, Subcommand)]
enum Task {
    /// Install wasm32 target, pinned wasm-bindgen-cli, and Node E2E dependencies.
    Setup,
    /// Build crates/client-web WASM bundle and copy static assets to web-dist.
    BuildWeb {
        /// Use fast incremental wasm-dev profile (skips gzip budget failure).
        #[arg(long)]
        dev: bool,
        /// Use optimized wasm-release profile (default).
        #[arg(long, conflicts_with = "dev")]
        release: bool,
        /// Output directory for built web assets.
        #[arg(long, default_value = "crates/server/web-dist")]
        out_dir: PathBuf,
        /// Maximum allowed gzipped WASM size in KiB for release builds.
        #[arg(long, default_value_t = DEFAULT_MAX_GZIP_KB)]
        max_gzip_kb: u64,
    },
    /// Run fast contracts, dependabot self-test, rustfmt, clippy, and unit/integration tests.
    VerifyFast,
    /// Run full verification: verify-fast, WASM release build, host-tv checks, E2E, and optional cargo-deny.
    VerifyFull {
        /// Run Chrome Playwright E2E with hardware GPU enabled.
        #[arg(long)]
        gpu: bool,
        /// Also run the native Bevy 3D host-tv GPU E2E suite.
        #[arg(long)]
        tv_gpu: bool,
    },
    /// Run Playwright browser E2E suite (and optionally Bevy 3D host-tv GPU E2E).
    E2e {
        /// Enable real GPU acceleration in headless Chrome (`E2E_GPU=1`).
        #[arg(long)]
        gpu: bool,
        /// Also run the real GPU E2E suite for Bevy 3D `host-tv`.
        #[arg(long)]
        tv: bool,
    },
    /// Start local dev server (optional 3D host-tv, --watch-packs, and Trunk live reload if installed).
    Dev {
        /// Launch Bevy 3D host-tv (with `desktop-audio,gamepad,dev`) instead of host-headless.
        #[arg(long)]
        tv: bool,
        /// Watch visual packs directory for live reloads.
        #[arg(long)]
        watch_packs: bool,
        /// HTTP/WebSocket port for the backend server.
        #[arg(long, default_value_t = 8080)]
        port: u16,
    },
    /// Sync docs/wiki/*.md to the GitHub Wiki repository (rewriting relative screenshot URLs).
    PublishWiki {
        /// Optional override URL for the wiki Git repository.
        #[arg(
            long,
            default_value = "https://github.com/patrickdomnick/offline-gaming.wiki.git"
        )]
        url: String,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = repo_root();
    match run_task(&root, cli.cmd) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("xtask error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/xtask must live two levels under workspace root")
        .to_path_buf()
}

fn run_task(root: &Path, task: Task) -> Result<(), String> {
    match task {
        Task::Setup => cmd_setup(root),
        Task::BuildWeb {
            dev,
            release: _,
            out_dir,
            max_gzip_kb,
        } => cmd_build_web(root, dev, &out_dir, max_gzip_kb),
        Task::VerifyFast => cmd_verify_fast(root),
        Task::VerifyFull { gpu, tv_gpu } => cmd_verify_full(root, gpu, tv_gpu),
        Task::E2e { gpu, tv } => cmd_e2e(root, gpu, tv),
        Task::Dev {
            tv,
            watch_packs,
            port,
        } => cmd_dev(root, tv, watch_packs, port),
        Task::PublishWiki { url } => cmd_publish_wiki(root, &url),
    }
}

fn run_cmd(mut cmd: Command, label: &str) -> Result<(), String> {
    eprintln!("==> {label}");
    let status = cmd
        .status()
        .map_err(|e| format!("failed to spawn `{label}`: {e}"))?;
    if !status.success() {
        return Err(format!("`{label}` failed with exit status {status}"));
    }
    Ok(())
}

fn command_exists(name: &str) -> bool {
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

fn cargo_cmd(root: &Path) -> Command {
    let mut c = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()));
    c.current_dir(root);
    c
}

fn npm_cmd(root: &Path) -> Command {
    let bin = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let mut c = Command::new(bin);
    c.current_dir(root);
    c
}

fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"))
}

fn wbg_triple() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("x86_64-pc-windows-msvc"),
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-musl"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        (os, arch) => Err(format!(
            "unsupported platform for prebuilt wasm-bindgen-cli: {os}/{arch} (install via `cargo install --locked wasm-bindgen-cli@{WASM_BINDGEN_VERSION}`)"
        )),
    }
}

fn cmd_setup(root: &Path) -> Result<(), String> {
    let mut rustup = Command::new("rustup");
    rustup.args(["target", "add", "wasm32-unknown-unknown"]);
    run_cmd(rustup, "rustup target add wasm32-unknown-unknown")?;

    let wbg_ok = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .is_some_and(|v| v.contains(WASM_BINDGEN_VERSION));

    if wbg_ok {
        eprintln!("==> wasm-bindgen {WASM_BINDGEN_VERSION} already installed");
    } else {
        let triple = wbg_triple()?;
        let exe_ext = if cfg!(windows) { ".exe" } else { "" };
        let url = format!(
            "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/{WASM_BINDGEN_VERSION}/wasm-bindgen-{WASM_BINDGEN_VERSION}-{triple}.tar.gz"
        );
        let install_dir = std::env::var_os("CARGO_HOME")
            .map(|p| PathBuf::from(p).join("bin"))
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .or_else(|| std::env::var_os("HOME"))
                    .map(|p| PathBuf::from(p).join(".cargo").join("bin"))
            })
            .ok_or_else(|| "could not determine Cargo bin directory".to_owned())?;
        std::fs::create_dir_all(&install_dir)
            .map_err(|e| format!("failed to create {}: {e}", install_dir.display()))?;

        let tmp_dir = std::env::temp_dir().join(format!("xtask-wbg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).map_err(|e| format!("failed to create temp dir: {e}"))?;
        let archive = tmp_dir.join("wbg.tar.gz");

        let mut curl = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        curl.args(["-fsSL", "-o"]).arg(&archive).arg(&url);
        run_cmd(curl, "download prebuilt wasm-bindgen-cli")?;

        let mut tar = Command::new(if cfg!(windows) { "tar.exe" } else { "tar" });
        tar.args(["-xzf"]).arg(&archive).args(["-C"]).arg(&tmp_dir);
        run_cmd(tar, "extract wasm-bindgen-cli archive")?;

        let src = tmp_dir
            .join(format!("wasm-bindgen-{WASM_BINDGEN_VERSION}-{triple}"))
            .join(format!("wasm-bindgen{exe_ext}"));
        let dst = install_dir.join(format!("wasm-bindgen{exe_ext}"));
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
        let _ = std::fs::remove_dir_all(&tmp_dir);
        eprintln!(
            "==> Installed wasm-bindgen {WASM_BINDGEN_VERSION} to {}",
            dst.display()
        );
    }

    if root.join("package.json").is_file()
        && command_exists(if cfg!(windows) { "npm.cmd" } else { "npm" })
    {
        let mut npm = npm_cmd(root);
        npm.env("PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD", "1")
            .args(["ci", "--no-audit", "--no-fund"]);
        run_cmd(npm, "npm ci (playwright-core, skipping browser download)")?;
    }

    Ok(())
}

fn cmd_build_web(root: &Path, dev: bool, out_dir: &Path, max_gzip_kb: u64) -> Result<(), String> {
    let profile = if dev { "wasm-dev" } else { "wasm-release" };
    let mut build = cargo_cmd(root);
    build.args([
        "build",
        "-p",
        "client-web",
        "--target",
        "wasm32-unknown-unknown",
        "--profile",
        profile,
    ]);
    run_cmd(build, &format!("cargo build client-web ({profile})"))?;

    let abs_out = if out_dir.is_absolute() {
        out_dir.to_path_buf()
    } else {
        root.join(out_dir)
    };
    let pkg_dir = abs_out.join("pkg");
    // Update in place rather than deleting `web-dist/` to avoid Windows file locks.
    std::fs::create_dir_all(&pkg_dir)
        .map_err(|e| format!("failed to create {}: {e}", pkg_dir.display()))?;

    let wasm_in = target_dir(root)
        .join("wasm32-unknown-unknown")
        .join(profile)
        .join("client_web.wasm");
    let mut wbg = Command::new("wasm-bindgen");
    wbg.current_dir(root)
        .args(["--target", "web", "--no-typescript", "--out-dir"])
        .arg(&pkg_dir)
        .arg(&wasm_in);
    run_cmd(wbg, "wasm-bindgen")?;

    for asset in ["index.html", "style.css"] {
        std::fs::copy(
            root.join("crates/client-web").join(asset),
            abs_out.join(asset),
        )
        .map_err(|e| format!("failed to copy {asset}: {e}"))?;
    }

    let wasm_out = pkg_dir.join("client_web_bg.wasm");
    let raw_bytes = std::fs::read(&wasm_out)
        .map_err(|e| format!("failed to read {}: {e}", wasm_out.display()))?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(&raw_bytes)
        .map_err(|e| format!("gzip compression failed: {e}"))?;
    let gz_bytes = encoder
        .finish()
        .map_err(|e| format!("gzip finish failed: {e}"))?;

    let raw_kb = (raw_bytes.len() as u64).div_ceil(1024);
    let gz_kb = (gz_bytes.len() as u64).div_ceil(1024);
    println!("==> Built {}", wasm_out.display());
    println!("    Profile:   {profile}");
    println!("    Raw size:  {} bytes ({raw_kb} KB)", raw_bytes.len());
    println!("    Gzip size: {} bytes ({gz_kb} KB)", gz_bytes.len());

    if !dev {
        println!("    Budget:    <= {max_gzip_kb} KB gzipped");
        if gz_kb > max_gzip_kb {
            return Err(format!(
                "Gzipped WASM size ({gz_kb} KB) exceeds budget ({max_gzip_kb} KB)"
            ));
        }
    }
    Ok(())
}

fn cmd_verify_fast(root: &Path) -> Result<(), String> {
    let mut contracts = Command::new("node");
    contracts
        .current_dir(root)
        .arg("scripts/check-contracts.mjs");
    run_cmd(contracts, "node scripts/check-contracts.mjs")?;

    let mut dep = Command::new("node");
    dep.current_dir(root)
        .args(["scripts/classify-dependabot-pr.mjs", "--self-test"]);
    run_cmd(dep, "node scripts/classify-dependabot-pr.mjs --self-test")?;

    let mut fmt = cargo_cmd(root);
    fmt.args(["fmt", "--all", "--", "--check"]);
    run_cmd(fmt, "cargo fmt --all -- --check")?;

    let mut clippy = cargo_cmd(root);
    clippy.args(["clippy", "--all-targets", "--", "-D", "warnings"]);
    run_cmd(clippy, "cargo clippy --all-targets -- -D warnings")?;

    if command_exists("cargo-nextest") {
        let mut test = cargo_cmd(root);
        test.args(["nextest", "run"]);
        run_cmd(test, "cargo nextest run")?;
    } else {
        let mut test = cargo_cmd(root);
        test.arg("test");
        run_cmd(test, "cargo test")?;
    }

    println!("==> verify-fast PASSED");
    Ok(())
}

fn cmd_verify_full(root: &Path, gpu: bool, tv_gpu: bool) -> Result<(), String> {
    cmd_verify_fast(root)?;
    cmd_build_web(
        root,
        false,
        Path::new("crates/server/web-dist"),
        DEFAULT_MAX_GZIP_KB,
    )?;

    let mut tv_test = cargo_cmd(root);
    tv_test.args(["test", "-p", "host-tv"]);
    run_cmd(tv_test, "cargo test -p host-tv")?;

    let mut tv_solari = cargo_cmd(root);
    tv_solari.args(["check", "-p", "host-tv", "--features", "solari"]);
    run_cmd(tv_solari, "cargo check -p host-tv --features solari")?;

    let mut tv_clippy = cargo_cmd(root);
    tv_clippy.args([
        "clippy",
        "-p",
        "host-tv",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ]);
    run_cmd(
        tv_clippy,
        "cargo clippy -p host-tv --all-targets -- -D warnings",
    )?;

    let mut hh_build = cargo_cmd(root);
    hh_build.args(["build", "-p", "host-headless", "--release"]);
    run_cmd(hh_build, "cargo build -p host-headless --release")?;

    cmd_e2e(root, gpu, tv_gpu)?;

    if command_exists("cargo-deny") {
        let mut deny = cargo_cmd(root);
        deny.args(["deny", "check", "advisories", "licenses", "bans", "sources"]);
        if let Err(err) = run_cmd(deny, "cargo deny check") {
            eprintln!("WARN: {err}");
        }
    }

    println!("==> verify-full PASSED");
    Ok(())
}

fn cmd_e2e(root: &Path, gpu: bool, tv: bool) -> Result<(), String> {
    let mut e2e = Command::new("node");
    e2e.current_dir(root).arg("tests/e2e/run-e2e.mjs");
    if gpu {
        e2e.env("E2E_GPU", "1");
    }
    run_cmd(
        e2e,
        if gpu {
            "browser E2E (GPU)"
        } else {
            "browser E2E (CPU)"
        },
    )?;

    if tv {
        let mut tv_e2e = Command::new("node");
        tv_e2e.current_dir(root).arg("tests/e2e/run-tv-gpu-e2e.mjs");
        run_cmd(tv_e2e, "Bevy 3D host-tv GPU E2E")?;
    }
    Ok(())
}

fn cmd_dev(root: &Path, tv: bool, watch_packs: bool, port: u16) -> Result<(), String> {
    cmd_build_web(
        root,
        true,
        Path::new("crates/server/web-dist"),
        DEFAULT_MAX_GZIP_KB,
    )?;

    let mut children: Vec<Child> = Vec::new();
    let has_trunk = command_exists("trunk");
    if has_trunk {
        let mut trunk = Command::new("trunk");
        trunk
            .current_dir(root.join("crates/client-web"))
            .arg("serve");
        eprintln!("==> Starting Trunk live-reload dev server at http://127.0.0.1:8081");
        let child = trunk
            .spawn()
            .map_err(|e| format!("failed to spawn trunk serve: {e}"))?;
        children.push(child);
    } else {
        eprintln!("==> Tip: install `trunk` for instant CSS/WASM live reload on :8081.");
    }

    let mut host = cargo_cmd(root);
    if tv {
        host.args([
            "run",
            "-p",
            "host-tv",
            "--features",
            "desktop-audio,gamepad,dev",
            "--",
        ]);
    } else {
        host.args(["run", "-p", "host-headless", "--"]);
    }
    host.args([
        "--port",
        &port.to_string(),
        "--no-mdns",
        "--web-dir",
        "crates/server/web-dist",
    ]);
    if watch_packs {
        host.arg("--watch-packs");
    }

    eprintln!(
        "==> Starting {} on http://127.0.0.1:{port}",
        if tv { "host-tv (dev)" } else { "host-headless" }
    );
    let status = host
        .status()
        .map_err(|e| format!("failed to spawn host process: {e}"))?;

    for mut child in children {
        let _ = child.kill();
        let _ = child.wait();
    }

    if !status.success() {
        return Err(format!("dev host exited with status {status}"));
    }
    Ok(())
}

fn cmd_publish_wiki(root: &Path, url: &str) -> Result<(), String> {
    const RAW_SHOTS_BASE: &str = "https://raw.githubusercontent.com/patrickdomnick/offline-gaming/main/docs/reports/screenshots/";

    let wiki_src = root.join("docs/wiki");
    if !wiki_src.is_dir() {
        return Err(format!(
            "wiki source directory not found: {}",
            wiki_src.display()
        ));
    }

    let tmp_dir = std::env::temp_dir().join(format!("xtask-wiki-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).map_err(|e| format!("failed to create temp dir: {e}"))?;
    let wiki_dir = tmp_dir.join("wiki");

    eprintln!("==> Cloning wiki repository: {url}");
    let clone_out = Command::new("git")
        .args(["clone", "--depth", "1", url])
        .arg(&wiki_dir)
        .output()
        .map_err(|e| format!("failed to run git clone: {e}"))?;

    if !clone_out.status.success() {
        let stderr = String::from_utf8_lossy(&clone_out.stderr);
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let lower = stderr.to_ascii_lowercase();
        if lower.contains("not found") || lower.contains("does not appear to be a git repository") {
            eprintln!("note: The GitHub Wiki repository has not been initialized yet ({url}).");
            eprintln!();
            eprintln!("To initialize it once:");
            eprintln!("  1. Open https://github.com/patrickdomnick/offline-gaming/wiki");
            eprintln!("  2. Click \"Create the first page\" and save a placeholder page.");
            eprintln!("  3. Re-run: cargo xtask publish-wiki");
            return Ok(());
        }
        return Err(format!("git clone failed: {stderr}"));
    }

    eprintln!("==> Syncing docs/wiki/*.md (rewriting relative screenshot paths)");
    let entries = std::fs::read_dir(&wiki_src).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("md") {
            let name = path
                .file_name()
                .ok_or_else(|| "invalid wiki markdown filename".to_owned())?;
            let content = std::fs::read_to_string(&path)
                .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
            let rewritten = content.replace("../reports/screenshots/", RAW_SHOTS_BASE);
            std::fs::write(wiki_dir.join(name), rewritten)
                .map_err(|e| format!("failed to write wiki page: {e}"))?;
        }
    }

    let mut add = Command::new("git");
    add.current_dir(&wiki_dir).args(["add", "-A"]);
    run_cmd(add, "git add -A (wiki)")?;

    let diff_clean = Command::new("git")
        .current_dir(&wiki_dir)
        .args(["diff", "--cached", "--quiet"])
        .status()
        .map_err(|e| e.to_string())?
        .success();

    if diff_clean {
        eprintln!("==> Wiki is already up to date; no changes to push.");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return Ok(());
    }

    let mut commit = Command::new("git");
    commit.current_dir(&wiki_dir).args([
        "commit",
        "-m",
        "docs(wiki): sync pages from repository docs/wiki",
    ]);
    run_cmd(commit, "git commit (wiki)")?;

    let mut push = Command::new("git");
    push.current_dir(&wiki_dir).args(["push", "origin", "HEAD"]);
    run_cmd(push, "git push (wiki)")?;

    let _ = std::fs::remove_dir_all(&tmp_dir);
    eprintln!("==> Wiki published successfully.");
    Ok(())
}
