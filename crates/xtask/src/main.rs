mod doctor;
mod local_build;
mod tools;

use clap::{Parser, Subcommand, ValueEnum};
use flate2::Compression;
use flate2::write::GzEncoder;
use local_build::{LocalBuildArgs, build_local_bundle};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::time::Instant;
use tools::{
    cargo_bin_dir, cargo_cmd, command_exists, dir_size_bytes, format_bytes, install_bacon,
    install_cargo_deny, install_cargo_nextest, install_trunk, install_wasm_bindgen, npm_cmd,
    run_cmd, target_dir,
};

const DEFAULT_MAX_GZIP_KB: u64 = 2500;
const KNOWN_GAMES: &[&str] = &[
    "cabo",
    "uno",
    "flip7",
    "flip7-vengeance",
    "nope",
    "skyjo",
    "exploding-kittens",
    "wizard",
];

#[derive(Debug, Parser)]
#[command(
    name = "xtask",
    about = "Cross-platform workspace task runner for Offline Gaming Arena"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Task,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum TestScope {
    Quick,
    Game,
    Web,
    Tv,
    Full,
}

#[derive(Debug, Subcommand)]
enum Task {
    /// Install wasm32 target, pinned wasm-bindgen-cli, Node E2E deps, and optional dev tools.
    Setup {
        /// Also install prebuilt cargo-nextest, trunk, bacon, and cargo-deny.
        #[arg(long)]
        dev_tools: bool,
    },
    /// Inspect local toolchain, dev tools, cached artifacts, browsers, and GPU capabilities.
    Doctor,
    /// Fetch all crates and precompile dev, test, WASM, headless, and host-tv artifacts.
    Precache {
        /// Include the `solari` feature when building release `host-tv`.
        #[arg(long)]
        include_solari: bool,
        /// Skip building the release `host-tv` binary during precaching.
        #[arg(long)]
        skip_tv_release: bool,
        /// Optional CARGO_BUILD_JOBS limit for memory-constrained machines.
        #[arg(long)]
        jobs: Option<u32>,
    },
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
    /// Build a self-contained hardware-tailored local release bundle with launcher scripts.
    BuildLocal {
        /// Output directory (defaults to dist/local-<os>-<arch>).
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// Include experimental Solari ray-tracing feature in host-tv.
        #[arg(long)]
        solari: bool,
        /// Preferred GPU adapter substring (auto-detected from vulkaninfo if omitted).
        #[arg(long)]
        adapter: Option<String>,
        /// Default graphics tier for host-tv launchers (auto, low, medium, high, solari).
        #[arg(long)]
        graphics: Option<String>,
    },
    /// Run targeted or full local verification using the testing kit.
    TestKit {
        /// Verification scope to run.
        #[arg(long, value_enum, default_value_t = TestScope::Quick)]
        scope: TestScope,
        /// Game ID (required for --scope game).
        #[arg(long)]
        game: Option<String>,
        /// Enable real GPU acceleration in headless Chrome (`E2E_GPU=1`).
        #[arg(long)]
        gpu: bool,
        /// Include native Bevy 3D host-tv GPU E2E when running --scope full.
        #[arg(long)]
        tv_gpu: bool,
        /// Preferred GPU adapter substring for host-tv GPU E2E.
        #[arg(long)]
        adapter: Option<String>,
        /// Skip the vulkan-solari probe in host-tv GPU E2E.
        #[arg(long)]
        skip_solari: bool,
        /// Override modes CSV passed to run-tv-gpu-e2e.mjs.
        #[arg(long)]
        modes: Option<String>,
        /// Write E2E screenshots into docs/reports/screenshots/ instead of test-results/.
        #[arg(long)]
        keep_doc_screenshots: bool,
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
        /// Graphics tier passed to host-tv (auto, low, medium, high, solari).
        #[arg(long)]
        graphics: Option<String>,
        /// WGPU backend for host-tv (vulkan, dx12, auto).
        #[arg(long)]
        backend: Option<String>,
        /// Preferred GPU adapter substring (sets WGPU_ADAPTER_NAME and WGPU_POWER_PREF=high).
        #[arg(long)]
        adapter: Option<String>,
        /// Do not auto-spawn `trunk serve`.
        #[arg(long)]
        no_trunk: bool,
        /// Optional override for bot move delay in milliseconds.
        #[arg(long)]
        bot_delay_ms: Option<u64>,
        /// Optional custom visual packs directory.
        #[arg(long)]
        packs_dir: Option<PathBuf>,
        /// Print a terminal QR code (forwarded to host-headless).
        #[arg(long)]
        print_qr: bool,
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
        Task::Setup { dev_tools } => cmd_setup(root, dev_tools),
        Task::Doctor => doctor::cmd_doctor(root),
        Task::Precache {
            include_solari,
            skip_tv_release,
            jobs,
        } => cmd_precache(root, include_solari, skip_tv_release, jobs),
        Task::BuildWeb {
            dev,
            release: _,
            out_dir,
            max_gzip_kb,
        } => cmd_build_web(root, dev, &out_dir, max_gzip_kb),
        Task::BuildLocal {
            out_dir,
            solari,
            adapter,
            graphics,
        } => build_local_bundle(
            root,
            LocalBuildArgs {
                out_dir: out_dir.as_deref(),
                solari,
                adapter: adapter.as_deref(),
                graphics: graphics.as_deref(),
            },
            |r| {
                cmd_build_web(
                    r,
                    false,
                    Path::new("crates/server/web-dist"),
                    DEFAULT_MAX_GZIP_KB,
                )
            },
        ),
        Task::TestKit {
            scope,
            game,
            gpu,
            tv_gpu,
            adapter,
            skip_solari,
            modes,
            keep_doc_screenshots,
        } => cmd_test_kit(
            root,
            TestKitOpts {
                scope,
                game,
                gpu,
                tv_gpu,
                adapter,
                skip_solari,
                modes,
                keep_doc_screenshots,
            },
        ),
        Task::VerifyFast => cmd_verify_fast(root),
        Task::VerifyFull { gpu, tv_gpu } => cmd_verify_full(root, gpu, tv_gpu),
        Task::E2e { gpu, tv } => cmd_e2e(root, gpu, tv, None, false, None, true),
        Task::Dev {
            tv,
            watch_packs,
            port,
            graphics,
            backend,
            adapter,
            no_trunk,
            bot_delay_ms,
            packs_dir,
            print_qr,
        } => cmd_dev(
            root,
            DevOpts {
                tv,
                watch_packs,
                port,
                graphics,
                backend,
                adapter,
                no_trunk,
                bot_delay_ms,
                packs_dir,
                print_qr,
            },
        ),
        Task::PublishWiki { url } => cmd_publish_wiki(root, &url),
    }
}

fn cmd_setup(root: &Path, dev_tools: bool) -> Result<(), String> {
    let mut rustup = Command::new("rustup");
    rustup.args(["target", "add", "wasm32-unknown-unknown"]);
    run_cmd(rustup, "rustup target add wasm32-unknown-unknown")?;

    let install_dir = cargo_bin_dir()?;
    std::fs::create_dir_all(&install_dir)
        .map_err(|e| format!("failed to create {}: {e}", install_dir.display()))?;

    install_wasm_bindgen(&install_dir)?;

    if dev_tools {
        install_cargo_nextest(&install_dir)?;
        install_trunk(&install_dir)?;
        install_bacon(&install_dir)?;
        install_cargo_deny(&install_dir)?;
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

fn apply_jobs(cmd: &mut Command, jobs: Option<u32>) {
    if let Some(j) = jobs {
        cmd.env("CARGO_BUILD_JOBS", j.to_string());
    }
}

fn cmd_precache(
    root: &Path,
    include_solari: bool,
    skip_tv_release: bool,
    jobs: Option<u32>,
) -> Result<(), String> {
    let started = Instant::now();

    let mut fetch = cargo_cmd(root);
    fetch.args(["fetch", "--locked"]);
    run_cmd(fetch, "cargo fetch --locked")?;

    if root.join("package.json").is_file()
        && !root.join("node_modules/playwright-core").is_dir()
        && command_exists(if cfg!(windows) { "npm.cmd" } else { "npm" })
    {
        let mut npm = npm_cmd(root);
        npm.env("PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD", "1")
            .args(["ci", "--no-audit", "--no-fund"]);
        run_cmd(npm, "npm ci (playwright-core, skipping browser download)")?;
    }

    // Cache both WASM profiles sequentially (leaves release WASM in web-dist).
    cmd_build_web(
        root,
        true,
        Path::new("crates/server/web-dist"),
        DEFAULT_MAX_GZIP_KB,
    )?;
    cmd_build_web(
        root,
        false,
        Path::new("crates/server/web-dist"),
        DEFAULT_MAX_GZIP_KB,
    )?;

    let mut clippy = cargo_cmd(root);
    apply_jobs(&mut clippy, jobs);
    clippy.args(["clippy", "--all-targets", "--", "-D", "warnings"]);
    run_cmd(clippy, "cargo clippy --all-targets -- -D warnings")?;

    let mut tests = cargo_cmd(root);
    apply_jobs(&mut tests, jobs);
    tests.args(["test", "--no-run"]);
    run_cmd(tests, "cargo test --no-run")?;

    let mut hh_dev = cargo_cmd(root);
    apply_jobs(&mut hh_dev, jobs);
    hh_dev.args(["build", "-p", "host-headless"]);
    run_cmd(hh_dev, "cargo build -p host-headless")?;

    let mut hh_rel = cargo_cmd(root);
    apply_jobs(&mut hh_rel, jobs);
    hh_rel.args(["build", "-p", "host-headless", "--release"]);
    run_cmd(hh_rel, "cargo build -p host-headless --release")?;

    let mut tv_dev = cargo_cmd(root);
    apply_jobs(&mut tv_dev, jobs);
    tv_dev.args([
        "build",
        "-p",
        "host-tv",
        "--features",
        "desktop-audio,gamepad,dev",
    ]);
    run_cmd(
        tv_dev,
        "cargo build -p host-tv --features desktop-audio,gamepad,dev",
    )?;

    let mut tv_tests = cargo_cmd(root);
    apply_jobs(&mut tv_tests, jobs);
    tv_tests.args(["test", "-p", "host-tv", "--no-run"]);
    run_cmd(tv_tests, "cargo test -p host-tv --no-run")?;

    let mut tv_solari_check = cargo_cmd(root);
    apply_jobs(&mut tv_solari_check, jobs);
    tv_solari_check.args([
        "check",
        "-p",
        "host-tv",
        "--features",
        "desktop-audio,gamepad,solari",
    ]);
    run_cmd(
        tv_solari_check,
        "cargo check -p host-tv --features desktop-audio,gamepad,solari",
    )?;

    if !skip_tv_release {
        let features = if include_solari {
            "desktop-audio,gamepad,solari"
        } else {
            "desktop-audio,gamepad"
        };
        let mut tv_rel = cargo_cmd(root);
        apply_jobs(&mut tv_rel, jobs);
        tv_rel.args([
            "build",
            "-p",
            "host-tv",
            "--release",
            "--features",
            features,
        ]);
        run_cmd(
            tv_rel,
            &format!("cargo build -p host-tv --release --features {features}"),
        )?;
    }

    let elapsed = started.elapsed();
    let tdir = target_dir(root);
    println!("==> Precache complete in {:.1}s", elapsed.as_secs_f64());
    println!(
        "    target/ cache size: {}",
        format_bytes(dir_size_bytes(&tdir))
    );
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

struct TestKitOpts {
    scope: TestScope,
    game: Option<String>,
    gpu: bool,
    tv_gpu: bool,
    adapter: Option<String>,
    skip_solari: bool,
    modes: Option<String>,
    keep_doc_screenshots: bool,
}

fn cmd_test_kit(root: &Path, opts: TestKitOpts) -> Result<(), String> {
    match opts.scope {
        TestScope::Quick => cmd_verify_fast(root),
        TestScope::Game => {
            let game = opts.game.as_deref().ok_or_else(|| {
                format!("--game is required (choices: {})", KNOWN_GAMES.join(", "))
            })?;
            if !KNOWN_GAMES.contains(&game) {
                return Err(format!(
                    "unknown game '{game}' (choices: {})",
                    KNOWN_GAMES.join(", ")
                ));
            }
            let pkg = format!("game-{game}");
            let mut clippy = cargo_cmd(root);
            clippy.args([
                "clippy",
                "-p",
                &pkg,
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ]);
            run_cmd(
                clippy,
                &format!("cargo clippy -p {pkg} --all-targets -- -D warnings"),
            )?;
            if command_exists("cargo-nextest") {
                let mut test = cargo_cmd(root);
                test.args(["nextest", "run", "-p", &pkg]);
                run_cmd(test, &format!("cargo nextest run -p {pkg}"))?;
            } else {
                let mut test = cargo_cmd(root);
                test.args(["test", "-p", &pkg]);
                run_cmd(test, &format!("cargo test -p {pkg}"))?;
            }
            println!("==> test-kit (game={game}) PASSED");
            Ok(())
        }
        TestScope::Web => {
            let mut e2e = Command::new("node");
            e2e.current_dir(root).arg("tests/e2e/run-e2e.mjs");
            if opts.gpu {
                e2e.env("E2E_GPU", "1");
            }
            if !opts.keep_doc_screenshots {
                e2e.env(
                    "E2E_SCREENSHOT_DIR",
                    root.join("test-results/e2e-screenshots"),
                );
            }
            run_cmd(
                e2e,
                if opts.gpu {
                    "browser E2E (GPU)"
                } else {
                    "browser E2E (CPU)"
                },
            )?;
            println!("==> test-kit (web) PASSED");
            Ok(())
        }
        TestScope::Tv => {
            run_tv_gpu_e2e(
                root,
                opts.adapter.as_deref(),
                opts.skip_solari,
                opts.modes.as_deref(),
            )?;
            println!("==> test-kit (tv) PASSED");
            Ok(())
        }
        TestScope::Full => {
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

            cmd_e2e(
                root,
                opts.gpu,
                opts.tv_gpu,
                opts.adapter.as_deref(),
                opts.skip_solari,
                opts.modes.as_deref(),
                opts.keep_doc_screenshots,
            )?;

            if command_exists("cargo-deny") {
                let mut deny = cargo_cmd(root);
                deny.args(["deny", "check", "advisories", "licenses", "bans", "sources"]);
                if let Err(err) = run_cmd(deny, "cargo deny check") {
                    eprintln!("WARN: {err}");
                }
            }

            println!("==> test-kit (full) PASSED");
            Ok(())
        }
    }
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
    cmd_test_kit(
        root,
        TestKitOpts {
            scope: TestScope::Full,
            game: None,
            gpu,
            tv_gpu,
            adapter: None,
            skip_solari: false,
            modes: None,
            keep_doc_screenshots: true,
        },
    )
}

fn run_tv_gpu_e2e(
    root: &Path,
    adapter: Option<&str>,
    skip_solari: bool,
    modes: Option<&str>,
) -> Result<(), String> {
    let mut tv_e2e = Command::new("node");
    tv_e2e.current_dir(root).arg("tests/e2e/run-tv-gpu-e2e.mjs");
    if let Some(a) = adapter {
        tv_e2e.args(["--adapter", a]);
    }
    if skip_solari {
        tv_e2e.arg("--skip-solari");
    }
    if let Some(m) = modes {
        tv_e2e.args(["--modes", m]);
    }
    run_cmd(tv_e2e, "Bevy 3D host-tv GPU E2E")
}

fn cmd_e2e(
    root: &Path,
    gpu: bool,
    tv: bool,
    adapter: Option<&str>,
    skip_solari: bool,
    modes: Option<&str>,
    keep_doc_screenshots: bool,
) -> Result<(), String> {
    let mut e2e = Command::new("node");
    e2e.current_dir(root).arg("tests/e2e/run-e2e.mjs");
    if gpu {
        e2e.env("E2E_GPU", "1");
    }
    if !keep_doc_screenshots {
        e2e.env(
            "E2E_SCREENSHOT_DIR",
            root.join("test-results/e2e-screenshots"),
        );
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
        run_tv_gpu_e2e(root, adapter, skip_solari, modes)?;
    }
    Ok(())
}

struct DevOpts {
    tv: bool,
    watch_packs: bool,
    port: u16,
    graphics: Option<String>,
    backend: Option<String>,
    adapter: Option<String>,
    no_trunk: bool,
    bot_delay_ms: Option<u64>,
    packs_dir: Option<PathBuf>,
    print_qr: bool,
}

fn cmd_dev(root: &Path, opts: DevOpts) -> Result<(), String> {
    cmd_build_web(
        root,
        true,
        Path::new("crates/server/web-dist"),
        DEFAULT_MAX_GZIP_KB,
    )?;

    let mut children: Vec<Child> = Vec::new();
    let has_trunk = !opts.no_trunk && command_exists("trunk");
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
    } else if !opts.no_trunk {
        eprintln!(
            "==> Tip: install `trunk` (`cargo xtask setup --dev-tools`) for live reload on :8081."
        );
    }

    let mut host = cargo_cmd(root);
    if opts.tv {
        host.args([
            "run",
            "-p",
            "host-tv",
            "--features",
            "desktop-audio,gamepad,dev",
            "--",
        ]);
        if let Some(backend) = opts.backend.as_deref()
            && !backend.eq_ignore_ascii_case("auto")
        {
            host.env("WGPU_BACKEND", backend);
        }
        if std::env::var_os("WGPU_POWER_PREF").is_none() || opts.adapter.is_some() {
            host.env("WGPU_POWER_PREF", "high");
        }
        if let Some(adapter) = opts.adapter.as_deref() {
            host.env("WGPU_ADAPTER_NAME", adapter);
        }
    } else {
        host.args(["run", "-p", "host-headless", "--"]);
    }
    host.args([
        "--port",
        &opts.port.to_string(),
        "--no-mdns",
        "--web-dir",
        "crates/server/web-dist",
    ]);
    if opts.tv
        && let Some(gfx) = opts.graphics.as_deref()
    {
        host.args(["--graphics", gfx]);
    }
    if !opts.tv && opts.print_qr {
        host.arg("--print-qr");
    }
    if let Some(delay) = opts.bot_delay_ms {
        host.args(["--bot-delay-ms", &delay.to_string()]);
    }
    if let Some(packs_dir) = opts.packs_dir.as_deref() {
        host.arg("--packs-dir").arg(packs_dir);
    }
    if opts.watch_packs {
        host.arg("--watch-packs");
    }

    eprintln!(
        "==> Starting {} on http://127.0.0.1:{}",
        if opts.tv {
            "host-tv (dev)"
        } else {
            "host-headless"
        },
        opts.port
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
