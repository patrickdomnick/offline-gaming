#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import { chromium } from 'playwright-core';

const ROOT = path.resolve(import.meta.dirname, '..', '..');
const EXE = process.platform === 'win32' ? '.exe' : '';
const VALID_GAMES = [
  'cabo',
  'uno',
  'flip7',
  'flip7-vengeance',
  'nope',
  'skyjo',
  'exploding-kittens',
  'wizard',
];

const CHROME_CANDIDATES = [
  process.env.CHROME_PATH,
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
  process.env.LOCALAPPDATA
    ? path.join(process.env.LOCALAPPDATA, 'Google', 'Chrome', 'Application', 'chrome.exe')
    : null,
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
].filter(Boolean);

function parseArgs(argv) {
  const opts = {
    tv: false,
    bin: null,
    port: null,
    game: null,
    players: 2,
    bots: 1,
    autoStart: false,
    noTvWindow: false,
    packsDir: null,
    smoke: false,
    backend: process.env.WGPU_BACKEND || 'vulkan',
    adapter: process.env.WGPU_ADAPTER_NAME || (process.platform === 'win32' ? 'NVIDIA' : null),
    graphics: 'high',
    botDelayMs: 400,
  };

  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--tv') {
      opts.tv = true;
    } else if (arg === '--bin' && argv[i + 1]) {
      opts.bin = argv[++i];
    } else if (arg === '--port' && argv[i + 1]) {
      opts.port = Number(argv[++i]);
    } else if (arg === '--game' && argv[i + 1]) {
      opts.game = argv[++i].toLowerCase();
    } else if (arg === '--players' && argv[i + 1]) {
      opts.players = Math.max(1, Math.min(8, Number(argv[++i]) || 2));
    } else if (arg === '--bots' && argv[i + 1]) {
      opts.bots = Math.max(0, Math.min(7, Number(argv[++i]) || 0));
    } else if (arg === '--auto-start') {
      opts.autoStart = true;
    } else if (arg === '--no-tv-window') {
      opts.noTvWindow = true;
    } else if (arg === '--packs-dir' && argv[i + 1]) {
      opts.packsDir = argv[++i];
    } else if (arg === '--smoke') {
      opts.smoke = true;
    } else if (arg === '--backend' && argv[i + 1]) {
      opts.backend = argv[++i];
    } else if (arg === '--adapter' && argv[i + 1]) {
      opts.adapter = argv[++i];
    } else if (arg === '--graphics' && argv[i + 1]) {
      opts.graphics = argv[++i];
    } else if (arg === '--bot-delay-ms' && argv[i + 1]) {
      opts.botDelayMs = Number(argv[++i]) || 400;
    } else if (arg === '--help' || arg === '-h') {
      console.log(
        [
          'Usage: node tests/e2e/playtest-sandbox.mjs [options]',
          '',
          'Options:',
          '  --tv                 Launch native Bevy 3D host-tv instead of host-headless',
          '  --bin <path>         Override server binary path',
          '  --port <port>        Server port (default 8080, or 0 in --smoke mode)',
          `  --game <id>          Auto-select game (${VALID_GAMES.join(', ')})`,
          '  --players <N>        Number of phone controller windows to open (default 2)',
          '  --bots <N>           Number of bots to add after Host joins (default 1)',
          '  --auto-start         Automatically start the match after setup',
          '  --no-tv-window       Do not open the /tv browser mirror window',
          '  --packs-dir <dir>    Enable --watch-packs on the given Visual Packs directory',
          '  --backend <name>     WGPU backend for --tv (default vulkan)',
          '  --adapter <name>     WGPU adapter filter for --tv (default NVIDIA on Windows)',
          '  --graphics <tier>    Graphics tier for --tv (default high)',
          '  --bot-delay-ms <ms>  Bot move delay in ms (default 400)',
          '  --smoke              Headless non-interactive verification mode',
        ].join('\n')
      );
      process.exit(0);
    }
  }

  if (opts.port === null) {
    opts.port = opts.smoke ? 0 : 8080;
  }
  if (opts.game && !VALID_GAMES.includes(opts.game)) {
    throw new Error(`Invalid --game '${opts.game}'. Valid games: ${VALID_GAMES.join(', ')}`);
  }
  return opts;
}

function stripAnsi(s) {
  return s.replace(/\x1B\[[0-9;]*[a-zA-Z]/g, '');
}

async function findExisting(candidates, label) {
  for (const p of candidates) {
    try {
      await fs.access(p);
      return p;
    } catch {
      // continue
    }
  }
  throw new Error(`Could not find ${label}. Tried: ${candidates.join(', ')}`);
}

function resolveBinCandidates(opts) {
  if (opts.bin) return [path.resolve(opts.bin)];
  const role = opts.tv ? 'host-tv' : 'host-headless';
  const localDistDir = path.join(
    ROOT,
    'dist',
    `local-${process.platform === 'win32' ? 'windows' : process.platform}-${
      process.arch === 'x64' ? 'x86_64' : process.arch
    }`
  );
  return [
    process.env[opts.tv ? 'HOST_TV_BIN' : 'HOST_HEADLESS_BIN'],
    path.join(localDistDir, `${role}${EXE}`),
    path.join(ROOT, 'target', 'release', `${role}${EXE}`),
    path.join(ROOT, 'target', 'debug', `${role}${EXE}`),
  ].filter(Boolean);
}

async function killTree(proc) {
  if (!proc || proc.exitCode !== null) return;
  if (process.platform === 'win32') {
    spawnSync('taskkill', ['/PID', String(proc.pid), '/T', '/F'], { stdio: 'ignore' });
  } else {
    try {
      proc.kill('SIGTERM');
    } catch {
      // ignore
    }
  }
  await new Promise((r) => {
    if (proc.exitCode !== null) return r();
    proc.once('exit', r);
    setTimeout(r, 4000);
  });
}

function buildServerEnv(binPath, opts) {
  const env = { ...process.env, NO_COLOR: '1' };
  if (opts.tv) {
    if (opts.backend && opts.backend !== 'auto') {
      env.WGPU_BACKEND = opts.backend;
    }
    env.WGPU_POWER_PREF = 'high';
    if (opts.adapter) {
      env.WGPU_ADAPTER_NAME = opts.adapter;
    }
  }
  if (process.platform === 'win32') {
    const binDir = path.dirname(binPath);
    const depsDirs = [
      path.join(binDir, 'deps'),
      path.join(ROOT, 'target', 'debug', 'deps'),
      path.join(ROOT, 'target', 'release', 'deps'),
    ];
    const pathKey = Object.keys(env).find((k) => k.toLowerCase() === 'path') || 'PATH';
    env[pathKey] = [...depsDirs, env[pathKey] || ''].join(';');
  }
  return env;
}

async function spawnServer(binPath, opts) {
  const dataDir = await fs.mkdtemp(path.join(os.tmpdir(), 'og-playtest-'));
  const args = [
    '--bind',
    '127.0.0.1',
    '--port',
    String(opts.port),
    '--no-mdns',
    '--bot-delay-ms',
    String(opts.botDelayMs),
    '--data-dir',
    dataDir,
  ];
  if (opts.tv) {
    args.push('--graphics', opts.graphics);
  }
  if (opts.packsDir) {
    args.push('--packs-dir', path.resolve(opts.packsDir), '--watch-packs');
  }

  console.log(`==> Launching ${binPath}`);
  console.log(`    args: ${args.join(' ')}`);
  const proc = spawn(binPath, args, {
    env: buildServerEnv(binPath, opts),
    stdio: ['ignore', 'pipe', 'pipe'],
  });

  let readyUrl = null;
  let roomCode = null;
  const recentLines = [];

  const readyPromise = new Promise((resolve, reject) => {
    const timer = setTimeout(
      () =>
        reject(
          new Error(`Timed out waiting for READY line.\n${recentLines.slice(-25).join('\n')}`)
        ),
      30000
    );

    const onLine = (raw) => {
      const line = stripAnsi(raw);
      recentLines.push(line);
      if (recentLines.length > 80) recentLines.shift();
      if (!opts.smoke) console.log(`    [server] ${line}`);
      const m = line.match(/^READY\s+(http:\/\/\S+)(?:\s+room=(\S+))?/);
      if (m && !readyUrl) {
        readyUrl = m[1];
        roomCode = m[2] || null;
        clearTimeout(timer);
        resolve({ readyUrl, roomCode });
      }
    };

    readline.createInterface({ input: proc.stdout }).on('line', onLine);
    readline.createInterface({ input: proc.stderr }).on('line', onLine);
    proc.on('exit', (code) => {
      if (!readyUrl) {
        clearTimeout(timer);
        reject(
          new Error(
            `Server exited early with code ${code}.\n${recentLines.slice(-25).join('\n')}`
          )
        );
      }
    });
  });

  const info = await readyPromise;
  const stop = async () => {
    await killTree(proc);
    await fs.rm(dataDir, { recursive: true, force: true });
  };
  return { ...info, proc, stop };
}

async function joinPhone(page, baseUrl, name, avatarIdx) {
  await page.goto(baseUrl, { waitUntil: 'networkidle' });
  const input = page.getByTestId('name-input');
  await input.waitFor({ state: 'visible', timeout: 15000 });
  await input.fill(name);
  const avatar = page.getByTestId(`avatar-option-${avatarIdx}`);
  if ((await avatar.count()) > 0) {
    await avatar.click();
  }
  await page.getByTestId('join-btn').click();
  await page.getByTestId('room-code').waitFor({ state: 'visible', timeout: 15000 });
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const startedAt = new Date().toISOString();
  const binPath = await findExisting(
    resolveBinCandidates(opts),
    opts.tv ? 'host-tv binary' : 'host-headless binary'
  );
  const chromePath = await findExisting(CHROME_CANDIDATES, 'Chrome/Chromium binary');
  const server = await spawnServer(binPath, opts);

  const errors = [];
  let browser = null;
  let shuttingDown = false;

  const cleanup = async () => {
    if (shuttingDown) return;
    shuttingDown = true;
    if (browser) {
      await browser.close().catch(() => {});
      browser = null;
    }
    await server.stop().catch(() => {});
  };

  process.on('SIGINT', async () => {
    console.log('\n==> Shutting down playtest sandbox...');
    await cleanup();
    process.exit(0);
  });
  process.on('SIGTERM', async () => {
    await cleanup();
    process.exit(0);
  });

  try {
    const launchArgs = opts.smoke
      ? [
          '--headless=new',
          '--no-sandbox',
          '--disable-setuid-sandbox',
          '--disable-dev-shm-usage',
          '--disable-gpu',
        ]
      : ['--no-first-run', '--no-default-browser-check'];

    browser = await chromium.launch({
      executablePath: chromePath,
      headless: opts.smoke,
      args: launchArgs,
    });

    const attachErrorHooks = (page, label) => {
      page.on('pageerror', (err) => errors.push(`${label} pageerror: ${err.message}`));
      page.on('console', (msg) => {
        if (msg.type() === 'error') {
          errors.push(`${label} console.error: ${msg.text()}`);
        }
      });
    };

    let tvPage = null;
    if (!opts.noTvWindow) {
      const tvCtx = await browser.newContext({
        viewport: { width: 1280, height: 720 },
      });
      tvPage = await tvCtx.newPage();
      attachErrorHooks(tvPage, 'tv');
      await tvPage.goto(`${server.readyUrl}/tv`, { waitUntil: 'networkidle' });
      await tvPage.getByTestId('tv-room-code').waitFor({ state: 'visible', timeout: 15000 });
    }

    const phonePages = [];
    for (let i = 0; i < opts.players; i++) {
      const ctx = await browser.newContext({
        viewport: { width: 390, height: 844 },
        hasTouch: true,
      });
      const page = await ctx.newPage();
      attachErrorHooks(page, `phone-${i + 1}`);
      await joinPhone(page, server.readyUrl, `Player${i + 1}`, i % 8);
      phonePages.push(page);
    }

    const hostPage = phonePages[0];
    const selectedGame = opts.game || (opts.smoke ? 'cabo' : null);
    if (hostPage && selectedGame) {
      const btn = hostPage.getByTestId(`game-select-${selectedGame}`);
      await btn.waitFor({ state: 'visible', timeout: 10000 });
      await btn.click();
    }

    if (hostPage && opts.bots > 0) {
      const addBot = hostPage.getByTestId('add-bot-btn');
      await addBot.waitFor({ state: 'visible', timeout: 10000 });
      for (let b = 0; b < opts.bots; b++) {
        await addBot.click();
        await hostPage.waitForTimeout(150);
      }
    }

    if (hostPage && opts.autoStart) {
      await hostPage.waitForFunction(
        () => {
          const btn = document.querySelector('[data-testid="start-game-btn"]');
          return btn && !btn.hasAttribute('disabled');
        },
        null,
        { timeout: 10000 }
      );
      await hostPage.getByTestId('start-game-btn').click();
    }

    if (opts.smoke) {
      const roomCodeText = (await hostPage.getByTestId('room-code').innerText()).trim();
      assert(roomCodeText.length >= 4, `Expected valid room code, got '${roomCodeText}'`);
      assert.equal(errors.length, 0, `Console/page errors detected:\n${errors.join('\n')}`);

      const resultsDir = path.join(ROOT, 'test-results');
      await fs.mkdir(resultsDir, { recursive: true });
      const summary = {
        startedAt,
        finishedAt: new Date().toISOString(),
        passed: true,
        binPath,
        baseUrl: server.readyUrl,
        roomCode: roomCodeText,
        playersJoined: phonePages.length,
        botsAdded: opts.bots,
        selectedGame,
        tvMirrorChecked: Boolean(tvPage),
        errors,
      };
      const outPath = path.join(resultsDir, 'playtest-sandbox-smoke.json');
      await fs.writeFile(outPath, JSON.stringify(summary, null, 2));
      console.log(
        `==> Playtest sandbox SMOKE PASSED (room=${roomCodeText}, players=${phonePages.length}, bots=${opts.bots}, game=${selectedGame})`
      );
      console.log(`    Summary: ${outPath}`);
      await cleanup();
      process.exit(0);
    }

    console.log('');
    console.log('=== Offline Gaming Playtest Sandbox READY ===');
    console.log(`  URL      : ${server.readyUrl}`);
    console.log(`  TV Stage : ${server.readyUrl}/tv`);
    if (server.roomCode) console.log(`  Room     : ${server.roomCode}`);
    console.log(`  Players  : ${phonePages.length} phone windows + ${opts.bots} bot(s)`);
    console.log('  Press Ctrl+C to stop the sandbox and clean up.');
    console.log('');

    // Keep alive until interrupted or server exits.
    await new Promise((resolve) => {
      server.proc.once('exit', resolve);
    });
  } finally {
    await cleanup();
  }
}

main().catch((err) => {
  console.error('==> Playtest sandbox FAILED:', err);
  process.exit(1);
});
