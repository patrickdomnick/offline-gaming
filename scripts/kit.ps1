<#
.SYNOPSIS
  Local DevX & Testing Kit entry point for Windows 11 + Ryzen 5 4600H + NVIDIA GTX 1650.
.DESCRIPTION
  Wraps `cargo xtask`, local release bundle launchers, and interactive Playwright sandboxes
  using PowerShell 5.1-compatible syntax.
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Command = "help",

    [Parameter(Position = 1)]
    [string]$Arg1 = "",

    [string]$Game = "",
    [int]$Players = 2,
    [int]$Bots = 1,
    [switch]$Tv,
    [switch]$AutoStart,
    [switch]$Smoke,
    [switch]$IncludeSolari,
    [switch]$KeepDocScreenshots
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$DistDir = Join-Path $RepoRoot "dist\local-windows-x86_64"
$DefaultAdapter = "NVIDIA"
$DefaultGraphics = "high"

function Invoke-Checked {
    param(
        [string]$FilePath,
        [string[]]$Arguments
    )
    Push-Location $RepoRoot
    try {
        & $FilePath @Arguments
        if ($LASTEXITCODE -ne 0) {
            throw "Command failed (exit $LASTEXITCODE): $FilePath $($Arguments -join ' ')"
        }
    } finally {
        Pop-Location
    }
}

function Show-Help {
    Write-Host "Offline Gaming Arena - Local DevX & Testing Kit" -ForegroundColor Cyan
    Write-Host "Profile: Windows 11 x64 | Ryzen 5 4600H | NVIDIA GTX 1650 (Vulkan High PBR, no HW RT)"
    Write-Host ""
    Write-Host "Usage: .\scripts\kit.ps1 <command> [options]"
    Write-Host ""
    Write-Host "Environment & Build:" -ForegroundColor Yellow
    Write-Host "  doctor                Inspect toolchain, dev tools, caches, browsers, and GPUs"
    Write-Host "  setup                 Install wasm32, wasm-bindgen 0.2.132, dev tools, and playwright-core"
    Write-Host "  precache              Fetch all crates and precompile dev, test, WASM, headless & host-tv"
    Write-Host "  build-local           Build dist\local-windows-x86_64\ bundle with GPU launcher scripts"
    Write-Host ""
    Write-Host "Live Dev Servers:" -ForegroundColor Yellow
    Write-Host "  dev-headless          Start host-headless + Trunk live reload (if installed)"
    Write-Host "  dev-tv                Start host-tv (dev dylib, Vulkan, NVIDIA High PBR, --watch-packs)"
    Write-Host ""
    Write-Host "Run Built Local Bundle:" -ForegroundColor Yellow
    Write-Host "  run-local-tv          Launch dist\local-windows-x86_64\launch-tv-vulkan.ps1"
    Write-Host "  run-local-tv-dx12     Launch dist\local-windows-x86_64\launch-tv-dx12.ps1"
    Write-Host "  run-local-tv-igpu     Launch dist\local-windows-x86_64\launch-tv-igpu.ps1 (AMD iGPU)"
    Write-Host "  run-local-headless    Launch dist\local-windows-x86_64\launch-headless.ps1"
    Write-Host ""
    Write-Host "Testing Kit:" -ForegroundColor Yellow
    Write-Host "  test-quick            Contracts + Dependabot self-test + fmt + clippy + nextest/test"
    Write-Host "  test-game <id>        Clippy + tests for a single game crate (e.g. cabo, uno, wizard)"
    Write-Host "  test-e2e              Playwright Chrome GPU E2E (saves to test-results\e2e-screenshots\)"
    Write-Host "  test-tv-gpu           Native Bevy 3D host-tv GPU E2E (Vulkan High + DX12 + Solari fallback)"
    Write-Host "  test-all              Full verification + browser GPU E2E + native host-tv GPU E2E"
    Write-Host "  playtest              Interactive sandbox (-Game, -Players, -Bots, -Tv, -AutoStart, -Smoke)"
    Write-Host ""
    Write-Host "Examples:" -ForegroundColor Yellow
    Write-Host "  .\scripts\kit.ps1 doctor"
    Write-Host "  .\scripts\kit.ps1 test-game uno"
    Write-Host "  .\scripts\kit.ps1 playtest -Game cabo -Players 2 -Bots 2 -AutoStart"
    Write-Host "  .\scripts\kit.ps1 playtest -Smoke"
}

switch ($Command.ToLowerInvariant()) {
    "doctor" {
        Invoke-Checked "cargo" @("xtask", "doctor")
    }
    "setup" {
        Invoke-Checked "cargo" @("xtask", "setup", "--dev-tools")
    }
    "precache" {
        $xargs = @("xtask", "precache")
        if ($IncludeSolari) { $xargs += "--include-solari" }
        Invoke-Checked "cargo" $xargs
    }
    "build-local" {
        $xargs = @("xtask", "build-local", "--adapter", $DefaultAdapter, "--graphics", $DefaultGraphics)
        if ($IncludeSolari) { $xargs += "--solari" }
        Invoke-Checked "cargo" $xargs
    }
    "dev-headless" {
        Invoke-Checked "cargo" @("xtask", "dev", "--watch-packs", "--print-qr")
    }
    "dev-tv" {
        Invoke-Checked "cargo" @(
            "xtask", "dev", "--tv", "--watch-packs",
            "--backend", "vulkan", "--adapter", $DefaultAdapter, "--graphics", $DefaultGraphics
        )
    }
    "run-local-tv" {
        & (Join-Path $DistDir "launch-tv-vulkan.ps1")
    }
    "run-local-tv-dx12" {
        & (Join-Path $DistDir "launch-tv-dx12.ps1")
    }
    "run-local-tv-igpu" {
        & (Join-Path $DistDir "launch-tv-igpu.ps1")
    }
    "run-local-headless" {
        & (Join-Path $DistDir "launch-headless.ps1")
    }
    "test-quick" {
        Invoke-Checked "cargo" @("xtask", "test-kit", "--scope", "quick")
    }
    "test-game" {
        $gameId = if ($Game) { $Game } else { $Arg1 }
        if (-not $gameId) {
            throw "Specify a game ID: .\scripts\kit.ps1 test-game <cabo|uno|flip7|flip7-vengeance|nope|skyjo|exploding-kittens|wizard>"
        }
        Invoke-Checked "cargo" @("xtask", "test-kit", "--scope", "game", "--game", $gameId)
    }
    "test-e2e" {
        $xargs = @("xtask", "test-kit", "--scope", "web", "--gpu")
        if ($KeepDocScreenshots) { $xargs += "--keep-doc-screenshots" }
        Invoke-Checked "cargo" $xargs
    }
    "test-tv-gpu" {
        Invoke-Checked "cargo" @("xtask", "test-kit", "--scope", "tv", "--adapter", $DefaultAdapter)
    }
    "test-all" {
        $xargs = @("xtask", "test-kit", "--scope", "full", "--gpu", "--tv-gpu", "--adapter", $DefaultAdapter)
        if ($KeepDocScreenshots) { $xargs += "--keep-doc-screenshots" }
        Invoke-Checked "cargo" $xargs
    }
    "playtest" {
        $nargs = @("tests/e2e/playtest-sandbox.mjs", "--players", "$Players", "--bots", "$Bots")
        $gameId = if ($Game) { $Game } else { $Arg1 }
        if ($gameId) { $nargs += @("--game", $gameId) }
        if ($Tv) { $nargs += @("--tv", "--adapter", $DefaultAdapter, "--graphics", $DefaultGraphics) }
        if ($AutoStart) { $nargs += "--auto-start" }
        if ($Smoke) { $nargs += "--smoke" }
        Invoke-Checked "node" $nargs
    }
    "help" {
        Show-Help
    }
    default {
        Write-Warning "Unknown command: $Command"
        Show-Help
        exit 1
    }
}
