import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';

// ---------------------------------------------------------------------------
// Pure-Node binary builders (zero external npm dependencies)
// ---------------------------------------------------------------------------

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(buf) {
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    crc = CRC_TABLE[(crc ^ buf[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

/**
 * Builds an uncompressed (STORE) .zip archive with strictly matching
 * Local File Header and Central Directory fields for `zip v9.10.1`.
 */
function buildZip(entries) {
  const localParts = [];
  const centralParts = [];
  let offset = 0;

  for (const { name, data } of entries) {
    const nameBuf = Buffer.from(name, 'utf8');
    const content = Buffer.isBuffer(data) ? data : Buffer.from(data);
    const crc = crc32(content);
    const size = content.length;

    // Local File Header (30 bytes + filename)
    const lfh = Buffer.alloc(30);
    lfh.writeUInt32LE(0x04034b50, 0);
    lfh.writeUInt16LE(20, 4); // version needed to extract
    lfh.writeUInt16LE(0, 6); // general purpose bit flag
    lfh.writeUInt16LE(0, 8); // compression method: STORE
    lfh.writeUInt16LE(0, 10); // mod time
    lfh.writeUInt16LE(0x5421, 12); // mod date
    lfh.writeUInt32LE(crc, 14);
    lfh.writeUInt32LE(size, 18); // compressed size
    lfh.writeUInt32LE(size, 22); // uncompressed size
    lfh.writeUInt16LE(nameBuf.length, 26);
    lfh.writeUInt16LE(0, 28); // extra field length
    localParts.push(lfh, nameBuf, content);

    // Central Directory File Header (46 bytes + filename)
    const cdh = Buffer.alloc(46);
    cdh.writeUInt32LE(0x02014b50, 0);
    cdh.writeUInt16LE(20, 4); // version made by
    cdh.writeUInt16LE(20, 6); // version needed to extract
    cdh.writeUInt16LE(0, 8); // general purpose bit flag
    cdh.writeUInt16LE(0, 10); // compression method: STORE
    cdh.writeUInt16LE(0, 12); // mod time
    cdh.writeUInt16LE(0x5421, 14); // mod date
    cdh.writeUInt32LE(crc, 16);
    cdh.writeUInt32LE(size, 20); // compressed size
    cdh.writeUInt32LE(size, 24); // uncompressed size
    cdh.writeUInt16LE(nameBuf.length, 28);
    cdh.writeUInt16LE(0, 30); // extra field length
    cdh.writeUInt16LE(0, 32); // file comment length
    cdh.writeUInt16LE(0, 34); // disk number start
    cdh.writeUInt16LE(0, 36); // internal file attributes
    cdh.writeUInt32LE(0, 38); // external file attributes
    cdh.writeUInt32LE(offset, 42); // relative offset of local header
    centralParts.push(cdh, nameBuf);

    offset += lfh.length + nameBuf.length + content.length;
  }

  const centralBuf = Buffer.concat(centralParts);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4); // disk number
  eocd.writeUInt16LE(0, 6); // disk with central dir
  eocd.writeUInt16LE(entries.length, 8);
  eocd.writeUInt16LE(entries.length, 10);
  eocd.writeUInt32LE(centralBuf.length, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20); // comment length

  return Buffer.concat([...localParts, centralBuf, eocd]);
}

function pngChunk(type, data) {
  const typeBuf = Buffer.from(type, 'ascii');
  const lenBuf = Buffer.alloc(4);
  lenBuf.writeUInt32BE(data.length, 0);
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([lenBuf, typeBuf, data, crcBuf]);
}

/**
 * Generates a valid RGB 8-bit PNG buffer using node:zlib.
 */
function buildPng(width, height, drawFn) {
  const stride = 1 + width * 3;
  const raw = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const rowStart = y * stride;
    raw[rowStart] = 0; // filter type 0 (None)
    for (let x = 0; x < width; x++) {
      const [r, g, b] = drawFn(x, y, width, height);
      const px = rowStart + 1 + x * 3;
      raw[px] = r & 0xff;
      raw[px + 1] = g & 0xff;
      raw[px + 2] = b & 0xff;
    }
  }
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 2; // color type: RGB
  ihdr[10] = 0; // compression
  ihdr[11] = 0; // filter
  ihdr[12] = 0; // interlace
  const idat = zlib.deflateSync(raw);
  return Buffer.concat([signature, pngChunk('IHDR', ihdr), pngChunk('IDAT', idat), pngChunk('IEND', Buffer.alloc(0))]);
}

/**
 * Generates a valid mono 16-bit PCM RIFF/WAVE audio file.
 */
function buildWav(sampleRate = 8000, durationMs = 50, freqHz = 520) {
  const numSamples = Math.max(1, Math.floor((sampleRate * durationMs) / 1000));
  const dataSize = numSamples * 2;
  const buf = Buffer.alloc(44 + dataSize);
  buf.write('RIFF', 0, 'ascii');
  buf.writeUInt32LE(36 + dataSize, 4);
  buf.write('WAVE', 8, 'ascii');
  buf.write('fmt ', 12, 'ascii');
  buf.writeUInt32LE(16, 16); // PCM chunk size
  buf.writeUInt16LE(1, 20); // audio format: PCM
  buf.writeUInt16LE(1, 22); // mono
  buf.writeUInt32LE(sampleRate, 24);
  buf.writeUInt32LE(sampleRate * 2, 28); // byte rate
  buf.writeUInt16LE(2, 32); // block align
  buf.writeUInt16LE(16, 34); // bits per sample
  buf.write('data', 36, 'ascii');
  buf.writeUInt32LE(dataSize, 40);
  for (let i = 0; i < numSamples; i++) {
    const env = 1 - i / numSamples;
    const sample = Math.round(Math.sin((2 * Math.PI * freqHz * i) / sampleRate) * 12000 * env);
    buf.writeInt16LE(sample, 44 + i * 2);
  }
  return buf;
}

function makeCardBackPng() {
  return buildPng(64, 96, (x, y, w, h) => {
    const border = x < 4 || x >= w - 4 || y < 4 || y >= h - 4;
    if (border) return [255, 230, 0]; // vivid gold border
    const innerBorder = x < 7 || x >= w - 7 || y < 7 || y >= h - 7;
    if (innerBorder) return [255, 42, 133]; // neon magenta inner frame
    const dx = Math.abs(x - w / 2);
    const dy = Math.abs(y - h / 2);
    if (Math.abs(dx * 1.4 + dy - 22) < 4) return [0, 245, 212]; // bright cyan diamond ring
    if (dx * 1.4 + dy < 10) return [255, 42, 133]; // center magenta gem
    const stripe = (x + y) % 12 < 3;
    return stripe ? [34, 18, 84] : [14, 72, 92];
  });
}

function makeFaceCardPng(primary, secondary, seed = 0) {
  return buildPng(64, 96, (x, y, w, h) => {
    const border = x < 4 || x >= w - 4 || y < 4 || y >= h - 4;
    if (border) return primary;
    const band = y >= 14 && y < 30;
    if (band) return secondary;
    const dx = x - w / 2;
    const dy = y - (h / 2 + 8);
    const dist = Math.hypot(dx, dy);
    if (dist < 14 + (seed % 5)) return primary;
    if (dist < 18 + (seed % 5)) return [255, 255, 255];
    const grid = (x + y + seed * 3) % 14 < 2;
    return grid ? secondary : [22, 12, 42];
  });
}

async function buildModPackZip(baseUrl) {
  // Fetch official CABO preset values dynamically so bundled preset always matches schema.
  const presetsResp = await fetch(`${baseUrl}/api/presets`);
  assert.equal(presetsResp.status, 200, 'GET /api/presets should return 200');
  const presets = await presetsResp.json();
  const baseCabo = presets.find((p) => p.game_id === 'cabo' && p.built_in);
  assert(baseCabo, 'expected a built-in CABO preset');
  const blitzValues = {
    ...baseCabo.values,
    end_mode: { type: 'enum', value: 'fixed_rounds' },
    fixed_rounds: { type: 'int', value: 1 },
  };

  const entries = [
    {
      name: 'pack.json',
      data: JSON.stringify({
        id: 'neon-mod',
        name: 'Neon Mod Pack',
        author: 'E2E Runner',
        version: '1.0.0',
        description: 'High-contrast PNG art, neon theme, custom title, WAV audio, and preset',
        game_id: null,
      }),
    },
    {
      name: 'theme.json',
      data: JSON.stringify({
        bg_primary: '#120422',
        bg_secondary: '#2b0945',
        surface: '#240a3d',
        accent_primary: '#ff2a85',
        accent_secondary: '#00f5d4',
        accent_gold: '#ffe600',
        table_felt: '#0f3d3e',
        card_radius_px: 16,
      }),
    },
    {
      name: 'strings.json',
      data: JSON.stringify({
        game_title: 'NEON ARENA MOD',
        tagline: 'Custom Visual Pack Active',
      }),
    },
    {
      name: 'presets/mod_blitz.json',
      data: JSON.stringify({
        id: 'mod-blitz',
        game_id: 'cabo',
        name: 'Neon 1-Round',
        description: 'Pack-bundled preset',
        built_in: false,
        values: blitzValues,
      }),
    },
    { name: 'sfx/button_tap.wav', data: buildWav() },
    { name: 'cards/back.png', data: makeCardBackPng() },
  ];

  // CABO rank art overrides
  for (let r = 0; r <= 13; r++) {
    entries.push({
      name: `cards/rank_${r}.png`,
      data: makeFaceCardPng([255, 42, 133], [0, 245, 212], r),
    });
  }

  // UNO color & wild card overrides so EVERY card visible during the mod-pack UNO stage uses custom PNGs
  const unoColors = {
    red: [255, 56, 100],
    yellow: [255, 214, 10],
    green: [6, 214, 160],
    blue: [17, 138, 255],
  };
  for (const [color, rgb] of Object.entries(unoColors)) {
    for (let n = 0; n <= 9; n++) {
      entries.push({
        name: `cards/${color}_${n}.png`,
        data: makeFaceCardPng(rgb, [255, 230, 0], n),
      });
    }
    for (const [idx, kind] of ['skip', 'reverse', 'draw2'].entries()) {
      entries.push({
        name: `cards/${color}_${kind}.png`,
        data: makeFaceCardPng(rgb, [255, 42, 133], idx + 10),
      });
    }
  }
  entries.push({ name: 'cards/wild.png', data: makeFaceCardPng([255, 42, 133], [0, 245, 212], 3) });
  entries.push({ name: 'cards/wild_draw4.png', data: makeFaceCardPng([255, 230, 0], [255, 42, 133], 4) });

  return buildZip(entries);
}

// ---------------------------------------------------------------------------
// Playwright helpers
// ---------------------------------------------------------------------------

async function waitForTestId(page, testId, timeout = 15000) {
  const loc = page.getByTestId(testId);
  await loc.waitFor({ state: 'visible', timeout });
  return loc;
}

async function isVisible(page, testId) {
  const loc = page.getByTestId(testId);
  return (await loc.count()) > 0 && (await loc.first().isVisible());
}

async function isEnabled(page, testId) {
  const loc = page.getByTestId(testId);
  return (await loc.count()) > 0 && (await loc.first().isVisible()) && (await loc.first().isEnabled());
}

async function clickIfVisible(page, testId) {
  const loc = page.getByTestId(testId);
  if ((await loc.count()) > 0 && (await loc.first().isVisible()) && (await loc.first().isEnabled())) {
    await loc.first().click();
    return true;
  }
  return false;
}

async function clickFirstEnabled(page, selector) {
  const loc = page.locator(selector);
  const count = await loc.count();
  for (let i = 0; i < count; i++) {
    const el = loc.nth(i);
    if ((await el.isVisible()) && (await el.isEnabled())) {
      await el.click();
      return true;
    }
  }
  return false;
}

async function setupRoomSession({ browser, baseUrl, errors, externalRequests, bots = 2 }) {
  const attachGuards = (context, label) => {
    context.on('page', (page) => {
      page.on('console', (msg) => {
        if (msg.type() === 'error') {
          errors.push(`[${label} console.error] ${msg.text()}`);
        }
      });
      page.on('pageerror', (err) => {
        errors.push(`[${label} pageerror] ${err.message}`);
      });
      page.on('request', (req) => {
        const u = req.url();
        if (
          (u.startsWith('http://') || u.startsWith('https://') || u.startsWith('ws://') || u.startsWith('wss://')) &&
          !u.startsWith(baseUrl) &&
          !u.startsWith(baseUrl.replace('http://', 'ws://'))
        ) {
          externalRequests.push(`[${label}] ${u}`);
        }
      });
    });
  };

  const tvCtx = await browser.newContext({ viewport: { width: 1280, height: 720 } });
  const aliceCtx = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true });
  attachGuards(tvCtx, `TV@${baseUrl}`);
  attachGuards(aliceCtx, `Alice@${baseUrl}`);

  const tvPage = await tvCtx.newPage();
  const alicePage = await aliceCtx.newPage();

  await tvPage.goto(`${baseUrl}/tv`, { waitUntil: 'networkidle' });
  await waitForTestId(tvPage, 'tv-lobby');

  await alicePage.goto(baseUrl, { waitUntil: 'networkidle' });
  await waitForTestId(alicePage, 'name-input');
  await alicePage.getByTestId('name-input').fill('Alice');
  await alicePage.getByTestId('avatar-option-0').click();
  await alicePage.getByTestId('join-btn').click();
  await waitForTestId(alicePage, 'room-code');
  await waitForTestId(alicePage, 'game-selector-grid');

  for (let i = 0; i < bots; i++) {
    await alicePage.getByTestId('add-bot-btn').click();
    await alicePage.waitForTimeout(120);
  }

  return {
    tvCtx,
    aliceCtx,
    tvPage,
    alicePage,
    close: async () => {
      await tvCtx.close();
      await aliceCtx.close();
    },
  };
}

async function selectGameAndStart(alicePage, tvPage, gameId, phoneStageId, tvStageId, extraBotsAfterSelect = 0) {
  await waitForTestId(alicePage, 'game-selector-grid');
  await alicePage.getByTestId(`game-select-${gameId}`).click();
  await alicePage.waitForTimeout(180);
  for (let i = 0; i < extraBotsAfterSelect; i++) {
    await alicePage.getByTestId('add-bot-btn').click();
    await alicePage.waitForTimeout(120);
  }
  const startBtn = await waitForTestId(alicePage, 'start-game-btn');
  await startBtn.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await startBtn.isEnabled(), true, `start-game-btn should be enabled for ${gameId}`);
  await startBtn.click();
  await waitForTestId(alicePage, phoneStageId);
  await waitForTestId(tvPage, tvStageId);
}

// ---------------------------------------------------------------------------
// Visual Pack upload, live mod rendering, persistence, reset & delete test
// ---------------------------------------------------------------------------

async function testVisualPackLifecycle({ browser, spawnServer, screenshotDir, metrics, errors, externalRequests }) {
  const sharedDataDir = await fs.mkdtemp(path.join(os.tmpdir(), 'offline-gaming-modpack-'));
  const zipPath = path.join(sharedDataDir, 'neon-mod.zip');

  const srv1 = await spawnServer({ dataDir: sharedDataDir, botDelayMs: 40 });
  let session1;
  try {
    const zipBuf = await buildModPackZip(srv1.baseUrl);
    await fs.writeFile(zipPath, zipBuf);

    session1 = await setupRoomSession({
      browser,
      baseUrl: srv1.baseUrl,
      errors,
      externalRequests,
      bots: 0,
    });
    const { alicePage, tvPage } = session1;

    // Verify 8-game picker exposes all 8 game tiles and packs start collapsed.
    await waitForTestId(alicePage, 'game-selector-grid');
    for (const gid of ['cabo', 'uno', 'flip7', 'flip7-vengeance', 'nope', 'skyjo', 'exploding-kittens', 'wizard']) {
      await waitForTestId(alicePage, `game-select-${gid}`);
    }
    assert.equal(await isVisible(alicePage, 'visual-pack-manager'), false, 'Visual packs should start collapsed');
    metrics.checks.push('lobby_8_game_picker_ok');

    // Expand collapsed Visual Packs section at the bottom, then upload Visual Pack.
    await alicePage.getByTestId('visual-packs-toggle').click();
    await waitForTestId(alicePage, 'visual-pack-manager');
    await alicePage.getByTestId('pack-upload-input').setInputFiles(zipPath);
    const statusLoc = await waitForTestId(alicePage, 'pack-status');
    await alicePage.waitForFunction(
      () => {
        const el = document.querySelector('[data-testid="pack-status"]');
        return el && el.textContent && el.textContent.includes('Imported');
      },
      null,
      { timeout: 10000 }
    );
    const uploadStatus = (await statusLoc.innerText()).trim();
    assert.match(uploadStatus, /Neon Mod Pack/, `unexpected upload status: "${uploadStatus}"`);

    // Confirm pack appears in /api/packs, bundled preset appears in /api/presets, and WAV asset serves safely.
    const packsResp = await fetch(`${srv1.baseUrl}/api/packs`);
    assert.equal(packsResp.status, 200);
    const packs = await packsResp.json();
    assert(packs.some((p) => p.id === 'neon-mod'), 'GET /api/packs should list neon-mod');

    const presetsResp = await fetch(`${srv1.baseUrl}/api/presets`);
    const presets = await presetsResp.json();
    assert(presets.some((p) => p.id === 'pack-neon-mod-mod-blitz'), 'pack preset should appear in GET /api/presets');

    const wavResp = await fetch(`${srv1.baseUrl}/packs/neon-mod/sfx/button_tap.wav`);
    assert.equal(wavResp.status, 200);
    assert.equal(wavResp.headers.get('x-content-type-options'), 'nosniff');
    assert.equal(wavResp.headers.get('cache-control'), 'no-cache');

    // Hot-reload button works cleanly.
    await alicePage.getByTestId('pack-reload-btn').click();
    await alicePage.waitForFunction(
      () => {
        const el = document.querySelector('[data-testid="pack-status"]');
        return el && el.textContent && el.textContent.includes('Reloaded');
      },
      null,
      { timeout: 10000 }
    );
    metrics.checks.push('visual_pack_upload_reload_and_assets_ok');

    // Select UNO, add 2 bots, activate neon-mod pack via pack-selector.
    await alicePage.getByTestId('game-select-uno').click();
    await alicePage.waitForTimeout(150);
    await alicePage.getByTestId('add-bot-btn').click();
    await alicePage.waitForTimeout(120);
    await alicePage.getByTestId('add-bot-btn').click();
    await alicePage.waitForTimeout(120);
    await alicePage.getByTestId('pack-selector').selectOption('neon-mod');
    await waitForTestId(alicePage, 'pack-select-neon-mod');

    // Verify custom title & theme CSS vars apply immediately in Lobby on both Phone and TV.
    for (const [label, page] of [
      ['Phone Lobby', alicePage],
      ['TV Lobby', tvPage],
    ]) {
      const titleEl = await waitForTestId(page, 'pack-custom-title');
      assert.equal((await titleEl.innerText()).trim(), 'NEON ARENA MOD', `${label} custom title mismatch`);
      const vars = await page.evaluate(() => {
        const s = getComputedStyle(document.documentElement);
        return {
          pack: document.documentElement.getAttribute('data-active-pack'),
          accent: s.getPropertyValue('--accent-color').trim().toLowerCase(),
          felt: s.getPropertyValue('--felt-color').trim().toLowerCase(),
          radius: s.getPropertyValue('--card-radius').trim().toLowerCase(),
        };
      });
      assert.equal(vars.pack, 'neon-mod', `${label} data-active-pack`);
      assert.equal(vars.accent, '#ff2a85', `${label} --accent-color`);
      assert.equal(vars.felt, '#0f3d3e', `${label} --felt-color`);
      assert.equal(vars.radius, '16px', `${label} --card-radius`);
    }

    // Start UNO so live PNG card mods render immediately on BOTH Phone and TV stages!
    await alicePage.getByTestId('start-game-btn').click();
    await waitForTestId(alicePage, 'game-stage-uno');
    await waitForTestId(tvPage, 'tv-uno-stage');

    for (const [label, page] of [
      ['Phone UNO Mod Stage', alicePage],
      ['TV UNO Mod Stage', tvPage],
    ]) {
      const reportHandle = await page.waitForFunction(
        () => {
          const imgs = Array.from(document.querySelectorAll('img.mod-card-img')).map((img) => ({
            key: img.getAttribute('data-mod-card-key'),
            pack: img.getAttribute('data-mod-pack'),
            complete: img.complete,
            naturalWidth: img.naturalWidth,
          }));
          if (
            imgs.length === 0 ||
            !imgs.every((i) => i.pack === 'neon-mod' && i.complete && i.naturalWidth > 0)
          ) {
            return null;
          }
          const s = getComputedStyle(document.documentElement);
          return {
            imgs,
            accent: s.getPropertyValue('--accent-color').trim().toLowerCase(),
            felt: s.getPropertyValue('--felt-color').trim().toLowerCase(),
          };
        },
        null,
        { timeout: 10000 }
      );
      const report = await reportHandle.jsonValue();
      assert(report.imgs.length > 0, `${label}: expected mod-card-img elements`);
      assert(
        report.imgs.every((i) => i.pack === 'neon-mod' && i.complete && i.naturalWidth > 0),
        `${label}: invalid mod images: ${JSON.stringify(report.imgs)}`
      );
      assert.equal(report.accent, '#ff2a85', `${label} --accent-color`);
      assert.equal(report.felt, '#0f3d3e', `${label} --felt-color`);
      const titleEl = await waitForTestId(page, 'pack-custom-title');
      assert.equal((await titleEl.innerText()).trim(), 'NEON ARENA MOD', `${label} custom title`);
    }

    const phoneShot = '09-mod-pack-phone.png';
    const tvShot = '10-mod-pack-tv.png';
    await alicePage.screenshot({ path: path.join(screenshotDir, phoneShot) });
    await tvPage.screenshot({ path: path.join(screenshotDir, tvShot) });
    metrics.screenshots.push(phoneShot, tvShot);
    metrics.checks.push('visual_pack_live_png_theme_strings_phone_and_tv_ok');
  } finally {
    if (session1) await session1.close();
    await srv1.stop({ cleanup: false });
  }

  // Restart with the same dataDir to verify persistence, reset to built-in, and UI deletion.
  const srv2 = await spawnServer({ dataDir: sharedDataDir, botDelayMs: 40 });
  let session2;
  try {
    session2 = await setupRoomSession({
      browser,
      baseUrl: srv2.baseUrl,
      errors,
      externalRequests,
      bots: 0,
    });
    const { alicePage } = session2;
    await alicePage.getByTestId('game-select-uno').click();
    await alicePage.waitForTimeout(150);
    await alicePage.getByTestId('visual-packs-toggle').click();
    await waitForTestId(alicePage, 'visual-pack-manager');
    await alicePage.getByTestId('pack-select-neon-mod').click();
    await alicePage.waitForFunction(
      () => document.documentElement.getAttribute('data-active-pack') === 'neon-mod',
      null,
      { timeout: 5000 }
    );
    await alicePage.getByTestId('pack-select-builtin').click();
    await alicePage.waitForFunction(
      () =>
        !document.documentElement.getAttribute('data-active-pack') &&
        document.documentElement.style.getPropertyValue('--accent-color').trim() === '' &&
        getComputedStyle(document.documentElement).getPropertyValue('--accent-color').trim().toLowerCase() !==
          '#ff2a85',
      null,
      { timeout: 5000 }
    );
    await alicePage.getByTestId('pack-delete-neon-mod').click();
    await alicePage.waitForFunction(
      () => {
        const el = document.querySelector('[data-testid="pack-status"]');
        return el && el.textContent && el.textContent.includes('Deleted');
      },
      null,
      { timeout: 10000 }
    );
    const afterResp = await fetch(`${srv2.baseUrl}/api/packs`);
    const after = await afterResp.json();
    assert.equal(after.length, 0, 'pack should be removed after UI delete');
    metrics.checks.push('visual_pack_persist_reset_and_delete_ok');
  } finally {
    if (session2) await session2.close();
    await srv2.stop({ cleanup: true });
  }
}

// ---------------------------------------------------------------------------
// Per-game E2E playthroughs (all 7 expansion games)
// ---------------------------------------------------------------------------

async function playUno(session, screenshotDir, metrics) {
  const { alicePage, tvPage } = session;
  await selectGameAndStart(alicePage, tvPage, 'uno', 'game-stage-uno', 'tv-uno-stage');

  await tvPage.waitForFunction(
    () => document.querySelectorAll('[data-testid="tv-uno-stage"] .playing-card').length >= 2,
    null,
    { timeout: 10000 }
  );

  let turns = 0;
  let shotTaken = false;
  const deadline = Date.now() + 25000;
  while (Date.now() < deadline && turns < 3) {
    if (!shotTaken && (await tvPage.locator('[data-testid="tv-uno-stage"] .playing-card').count()) >= 2) {
      await tvPage.screenshot({ path: path.join(screenshotDir, '11-uno-tv.png') });
      await alicePage.screenshot({ path: path.join(screenshotDir, '11-uno-phone.png') });
      metrics.screenshots.push('11-uno-tv.png', '11-uno-phone.png');
      shotTaken = true;
    }

    if (await isVisible(alicePage, 'round-summary')) {
      if (await clickIfVisible(alicePage, 'next-round-btn')) {
        await alicePage.waitForTimeout(200);
        continue;
      }
      break;
    }

    await clickIfVisible(alicePage, 'uno-call-btn');
    await clickFirstEnabled(alicePage, '[data-testid^="uno-catch-"]');

    if (await isVisible(alicePage, 'uno-card-options')) {
      if (await clickIfVisible(alicePage, 'uno-color-red')) {
        await alicePage.waitForTimeout(100);
      }
      await clickFirstEnabled(alicePage, '[data-testid^="uno-swap-target-"]');
      turns += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    if (await isEnabled(alicePage, 'uno-pass-after-draw-btn')) {
      await alicePage.getByTestId('uno-pass-after-draw-btn').click();
      turns += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    if (await clickFirstEnabled(alicePage, '[data-testid^="uno-hand-card-"]')) {
      await alicePage.waitForTimeout(120);
      if (await isVisible(alicePage, 'uno-card-options')) {
        await clickIfVisible(alicePage, 'uno-color-red');
        await clickFirstEnabled(alicePage, '[data-testid^="uno-swap-target-"]');
      }
      turns += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    if (await clickIfVisible(alicePage, 'uno-draw-btn')) {
      await alicePage.waitForTimeout(160);
      if (await isEnabled(alicePage, 'uno-pass-after-draw-btn')) {
        await alicePage.getByTestId('uno-pass-after-draw-btn').click();
      }
      turns += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    await alicePage.waitForTimeout(120);
  }

  assert(shotTaken, 'UNO screenshot must be captured with active cards');
  assert(turns >= 2, `UNO: expected at least 2 human turns, got ${turns}`);
  metrics.turnsPlayed += turns;
  metrics.gamesTested.push('uno');
  metrics.checks.push('game_uno_e2e_ok');
}

async function playFlip7(session, screenshotDir, metrics) {
  const { alicePage, tvPage } = session;
  await selectGameAndStart(alicePage, tvPage, 'flip7', 'game-stage-flip7', 'tv-flip7-stage');

  let turns = 0;
  let shotTaken = false;
  const deadline = Date.now() + 25000;
  while (Date.now() < deadline && turns < 3) {
    if (
      !shotTaken &&
      turns >= 1 &&
      !(await isVisible(alicePage, 'round-summary')) &&
      (await alicePage.locator('[data-testid="game-stage-flip7"] .playing-card').count()) >= 1
    ) {
      await alicePage.screenshot({ path: path.join(screenshotDir, '12-flip7-phone.png') });
      await tvPage.screenshot({ path: path.join(screenshotDir, '12-flip7-tv.png') });
      metrics.screenshots.push('12-flip7-phone.png', '12-flip7-tv.png');
      shotTaken = true;
    }

    if (await isVisible(alicePage, 'round-summary')) {
      if (await clickIfVisible(alicePage, 'next-round-btn')) {
        await alicePage.waitForTimeout(200);
        continue;
      }
      break;
    }

    if (await isVisible(alicePage, 'flip7-target-picker')) {
      if (await clickFirstEnabled(alicePage, '[data-testid^="flip7-target-"]')) {
        turns += 1;
        await alicePage.waitForTimeout(180);
        continue;
      }
    }

    if (turns >= 2 && (await clickIfVisible(alicePage, 'flip7-stay-btn'))) {
      turns += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    if (await clickIfVisible(alicePage, 'flip7-hit-btn')) {
      turns += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    await alicePage.waitForTimeout(120);
  }

  if (!shotTaken) {
    await alicePage.screenshot({ path: path.join(screenshotDir, '12-flip7-phone.png') });
    await tvPage.screenshot({ path: path.join(screenshotDir, '12-flip7-tv.png') });
    metrics.screenshots.push('12-flip7-phone.png', '12-flip7-tv.png');
  }
  assert(turns >= 2, `Flip 7: expected at least 2 human turns, got ${turns}`);
  metrics.turnsPlayed += turns;
  metrics.gamesTested.push('flip7');
  metrics.checks.push('game_flip7_e2e_ok');
}

async function playFlip7Vengeance(session, screenshotDir, metrics) {
  const { alicePage, tvPage } = session;
  await selectGameAndStart(
    alicePage,
    tvPage,
    'flip7-vengeance',
    'game-stage-flip7-vengeance',
    'tv-flip7-vengeance-stage'
  );

  let turns = 0;
  let shotTaken = false;
  const deadline = Date.now() + 25000;
  while (Date.now() < deadline && turns < 3) {
    if (
      !shotTaken &&
      turns >= 1 &&
      !(await isVisible(alicePage, 'round-summary')) &&
      (await alicePage.locator('[data-testid="game-stage-flip7-vengeance"] .playing-card').count()) >= 1
    ) {
      await alicePage.screenshot({ path: path.join(screenshotDir, '13-flip7-vengeance-phone.png') });
      await tvPage.screenshot({ path: path.join(screenshotDir, '13-flip7-vengeance-tv.png') });
      metrics.screenshots.push('13-flip7-vengeance-phone.png', '13-flip7-vengeance-tv.png');
      shotTaken = true;
    }

    if (await isVisible(alicePage, 'round-summary')) {
      if (await clickIfVisible(alicePage, 'next-round-btn')) {
        await alicePage.waitForTimeout(200);
        continue;
      }
      break;
    }

    if (await isVisible(alicePage, 'f7v-prompt-panel')) {
      if (await clickIfVisible(alicePage, 'f7v-bonus-keep-btn')) {
        turns += 1;
        await alicePage.waitForTimeout(180);
        continue;
      }
      if (await isVisible(alicePage, 'f7v-confirm-swap-btn')) {
        const swapBtns = alicePage.locator('[data-testid^="f7v-card-target-"]');
        const cnt = await swapBtns.count();
        if (cnt >= 2) {
          await swapBtns.nth(0).click();
          await swapBtns.nth(1).click();
          await alicePage.getByTestId('f7v-confirm-swap-btn').click();
          turns += 1;
          await alicePage.waitForTimeout(180);
          continue;
        }
      }
      if (await clickFirstEnabled(alicePage, '[data-testid^="f7v-card-target-"]')) {
        turns += 1;
        await alicePage.waitForTimeout(180);
        continue;
      }
      if (await clickFirstEnabled(alicePage, '[data-testid^="f7v-target-"]')) {
        turns += 1;
        await alicePage.waitForTimeout(180);
        continue;
      }
    }

    if (turns >= 2 && (await clickIfVisible(alicePage, 'f7v-stay-btn'))) {
      turns += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    if (await clickIfVisible(alicePage, 'f7v-hit-btn')) {
      turns += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    await alicePage.waitForTimeout(120);
  }

  if (!shotTaken) {
    await alicePage.screenshot({ path: path.join(screenshotDir, '13-flip7-vengeance-phone.png') });
    await tvPage.screenshot({ path: path.join(screenshotDir, '13-flip7-vengeance-tv.png') });
    metrics.screenshots.push('13-flip7-vengeance-phone.png', '13-flip7-vengeance-tv.png');
  }
  assert(turns >= 2, `Flip 7 Vengeance: expected at least 2 human turns, got ${turns}`);
  metrics.turnsPlayed += turns;
  metrics.gamesTested.push('flip7-vengeance');
  metrics.checks.push('game_flip7_vengeance_e2e_ok');
}

async function playNope(session, screenshotDir, metrics) {
  const { alicePage, tvPage } = session;
  await selectGameAndStart(alicePage, tvPage, 'nope', 'game-stage-nope', 'tv-nope-stage');

  await waitForTestId(alicePage, 'nope-requirement-badge');
  await alicePage.waitForFunction(
    () => document.querySelectorAll('[data-testid="game-stage-nope"] .playing-card').length >= 3,
    null,
    { timeout: 10000 }
  );

  await alicePage.screenshot({ path: path.join(screenshotDir, '14-nope-phone.png') });
  await tvPage.screenshot({ path: path.join(screenshotDir, '14-nope-tv.png') });
  metrics.screenshots.push('14-nope-phone.png', '14-nope-tv.png');

  let turns = 0;
  const deadline = Date.now() + 25000;
  while (Date.now() < deadline && turns < 3) {
    if (await isVisible(alicePage, 'round-summary')) {
      if (await clickIfVisible(alicePage, 'next-round-btn')) {
        await alicePage.waitForTimeout(200);
        continue;
      }
      break;
    }

    // Legal zero-error turn flow in NOPE!: draw/NOPE when allowed; otherwise play a real legal action or set.
    if (await clickIfVisible(alicePage, 'nope-draw-btn')) {
      await alicePage.waitForTimeout(150);
      if (await clickIfVisible(alicePage, 'nope-say-nope-btn')) {
        await alicePage.waitForTimeout(150);
      }
      turns += 1;
      continue;
    }

    if (await clickIfVisible(alicePage, 'nope-say-nope-btn')) {
      turns += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    const handCards = alicePage.locator('[data-testid^="nope-hand-card-"]');
    const cardCount = await handCards.count();
    let played = false;
    if (cardCount > 0 && (await handCards.first().isEnabled().catch(() => false))) {
      const reqText = ((await alicePage.getByTestId('nope-requirement-badge').textContent().catch(() => '')) || '').toUpperCase();
      const needed = reqText.includes('3') ? 3 : reqText.includes('2') ? 2 : 1;
      const reqColors = ['RED', 'BLUE', 'GREEN', 'YELLOW'].filter((c) => reqText.includes(c));
      const cardMeta = [];
      for (let i = 0; i < cardCount; i++) {
        const txt = ((await handCards.nth(i).textContent().catch(() => '')) || '').toUpperCase();
        cardMeta.push({ idx: i, txt, isAction: txt.includes('RESET') || txt.includes('INVIS') || txt.includes('NOMINATE') });
      }
      // First try matching single action cards (RESET/INVIS/NOMINATE).
      for (const m of cardMeta) {
        if (!m.isAction || played) continue;
        await handCards.nth(m.idx).click().catch(() => {});
        await alicePage.waitForTimeout(30);
        if (await isVisible(alicePage, 'nope-nominate-picker')) {
          await clickFirstEnabled(alicePage, '[data-testid^="nope-nom-target-"]');
        }
        if (await clickIfVisible(alicePage, 'nope-play-action-btn')) {
          await alicePage.waitForTimeout(160);
          if ((await handCards.count()) !== cardCount || !(await handCards.first().isEnabled().catch(() => false))) {
            turns += 1;
            played = true;
            break;
          }
        }
        await handCards.nth(m.idx).click().catch(() => {});
      }
      // Next match exact color sets of size `needed` (max 1 color group check -> instant!).
      if (!played) {
        const matching = cardMeta.filter(
          (m) => !m.isAction && (reqColors.length === 0 || reqColors.some((c) => m.txt.includes(c)))
        );
        if (matching.length >= needed) {
          for (let k = 0; k < needed; k++) {
            await handCards.nth(matching[k].idx).click().catch(() => {});
          }
          await alicePage.waitForTimeout(40);
          if (await clickIfVisible(alicePage, 'nope-play-set-btn')) {
            await alicePage.waitForTimeout(160);
            if ((await handCards.count()) !== cardCount || !(await handCards.first().isEnabled().catch(() => false))) {
              turns += 1;
              played = true;
            }
          }
          if (!played) {
            for (let k = 0; k < needed; k++) {
              await handCards.nth(matching[k].idx).click().catch(() => {});
            }
          }
        }
      }
      // Final fallback: single card click (for ANY 1 / dual edge cases).
      if (!played) {
        for (const m of cardMeta) {
          if (played) break;
          await handCards.nth(m.idx).click().catch(() => {});
          await alicePage.waitForTimeout(25);
          if (await clickIfVisible(alicePage, 'nope-play-set-btn')) {
            await alicePage.waitForTimeout(140);
            if ((await handCards.count()) !== cardCount || !(await handCards.first().isEnabled().catch(() => false))) {
              turns += 1;
              played = true;
              break;
            }
          }
          await handCards.nth(m.idx).click().catch(() => {});
        }
      }
    }

    await alicePage.waitForTimeout(120);
  }

  assert(turns >= 2, `NOPE!: expected at least 2 human turns, got ${turns}`);
  metrics.turnsPlayed += turns;
  metrics.gamesTested.push('nope');
  metrics.checks.push('game_nope_e2e_ok');
}

async function playSkyjo(session, screenshotDir, metrics) {
  const { alicePage, tvPage } = session;
  await selectGameAndStart(alicePage, tvPage, 'skyjo', 'game-stage-skyjo', 'tv-skyjo-stage');

  await waitForTestId(alicePage, 'skyjo-own-grid');
  // Flip 2 initial cards.
  await alicePage.getByTestId('skyjo-grid-slot-0').click();
  await alicePage.waitForTimeout(150);
  await alicePage.getByTestId('skyjo-grid-slot-1').click();
  await alicePage.waitForTimeout(250);

  let turns = 0;
  let shotTaken = false;
  const deadline = Date.now() + 25000;
  while (Date.now() < deadline && turns < 3) {
    if (await isVisible(alicePage, 'round-summary')) {
      if (await clickIfVisible(alicePage, 'next-round-btn')) {
        await alicePage.waitForTimeout(200);
        continue;
      }
      break;
    }

    if (!shotTaken && (await alicePage.locator('[data-testid="skyjo-own-grid"] .card-face').count()) >= 2) {
      await alicePage.screenshot({ path: path.join(screenshotDir, '15-skyjo-phone.png') });
      await tvPage.screenshot({ path: path.join(screenshotDir, '15-skyjo-tv.png') });
      metrics.screenshots.push('15-skyjo-phone.png', '15-skyjo-tv.png');
      shotTaken = true;
    }

    if (await isEnabled(alicePage, 'skyjo-draw-deck-btn')) {
      await alicePage.getByTestId('skyjo-draw-deck-btn').click();
      await waitForTestId(alicePage, 'skyjo-drawn-banner', 5000);
      // Select a face-down slot (e.g. slot 2 + turns) so both Swap and Discard & Flip are legal.
      const slotIdx = 2 + turns;
      const slotLoc = alicePage.getByTestId(`skyjo-grid-slot-${slotIdx}`);
      if ((await slotLoc.count()) > 0 && (await slotLoc.isEnabled())) {
        await slotLoc.click();
      } else {
        await clickFirstEnabled(alicePage, '[data-testid^="skyjo-grid-slot-"]');
      }
      await alicePage.waitForTimeout(100);
      if (turns % 2 === 1 && (await clickIfVisible(alicePage, 'skyjo-discard-flip-btn'))) {
        turns += 1;
      } else if (await clickIfVisible(alicePage, 'skyjo-swap-btn')) {
        turns += 1;
      }
      await alicePage.waitForTimeout(200);
      continue;
    }

    // Handle initial reveal fallback if bots triggered next round.
    if (await isEnabled(alicePage, 'skyjo-grid-slot-0')) {
      await alicePage.getByTestId('skyjo-grid-slot-0').click();
      await alicePage.waitForTimeout(120);
      if (await isEnabled(alicePage, 'skyjo-grid-slot-1')) {
        await alicePage.getByTestId('skyjo-grid-slot-1').click();
      }
    }

    await alicePage.waitForTimeout(120);
  }

  assert(shotTaken, 'Skyjo screenshot must show revealed cards in own grid');
  assert(turns >= 2, `Skyjo: expected at least 2 human turns, got ${turns}`);
  metrics.turnsPlayed += turns;
  metrics.gamesTested.push('skyjo');
  metrics.checks.push('game_skyjo_e2e_ok');
}

async function playExplodingKittens(session, screenshotDir, metrics) {
  const { alicePage, tvPage } = session;
  await selectGameAndStart(
    alicePage,
    tvPage,
    'exploding-kittens',
    'game-stage-exploding-kittens',
    'tv-exploding-kittens-stage'
  );

  await alicePage.waitForFunction(
    () => document.querySelectorAll('[data-testid="game-stage-exploding-kittens"] .playing-card').length >= 3,
    null,
    { timeout: 10000 }
  );

  await alicePage.screenshot({ path: path.join(screenshotDir, '16-ek-phone.png') });
  await tvPage.screenshot({ path: path.join(screenshotDir, '16-ek-tv.png') });
  metrics.screenshots.push('16-ek-phone.png', '16-ek-tv.png');

  let actions = 0;
  let triedSingleAction = false;
  const deadline = Date.now() + 25000;
  while (Date.now() < deadline && actions < 4) {
    if (await isVisible(alicePage, 'round-summary')) {
      if (await clickIfVisible(alicePage, 'next-round-btn')) {
        await alicePage.waitForTimeout(200);
        continue;
      }
      break;
    }

    if (await isVisible(alicePage, 'private-reveal-modal')) {
      await clickIfVisible(alicePage, 'dismiss-reveal-btn');
      await alicePage.waitForTimeout(150);
      continue;
    }

    // Strict untimed Nope/Pass window.
    if (await isVisible(alicePage, 'ek-nope-window')) {
      if (await clickIfVisible(alicePage, 'ek-pass-nope-btn')) {
        actions += 1;
        await alicePage.waitForTimeout(160);
        continue;
      }
    }

    if (await isVisible(alicePage, 'ek-defuse-panel')) {
      if (await clickIfVisible(alicePage, 'ek-insert-pos-0')) {
        actions += 1;
        await alicePage.waitForTimeout(160);
        continue;
      }
      if (await clickIfVisible(alicePage, 'ek-insert-confirm-btn')) {
        actions += 1;
        await alicePage.waitForTimeout(160);
        continue;
      }
    }

    if (await isVisible(alicePage, 'ek-favor-give-panel')) {
      if (await clickFirstEnabled(alicePage, '[data-testid^="ek-favor-give-"]')) {
        actions += 1;
        await alicePage.waitForTimeout(160);
        continue;
      }
    }

    if (await isVisible(alicePage, 'ek-combo3-panel')) {
      if (await clickFirstEnabled(alicePage, '[data-testid^="ek-guess-card-"]')) {
        actions += 1;
        await alicePage.waitForTimeout(160);
        continue;
      }
    }

    if (await isVisible(alicePage, 'ek-combo5-panel')) {
      if (await clickFirstEnabled(alicePage, '[data-testid^="ek-discard-pick-"]')) {
        actions += 1;
        await alicePage.waitForTimeout(160);
        continue;
      }
    }

    if (await isEnabled(alicePage, 'ek-draw-btn')) {
      // Try playing one valid single-action card first (Skip, Attack, Shuffle, See the Future).
      if (!triedSingleAction) {
        triedSingleAction = true;
        const handCards = alicePage.locator('[data-testid^="ek-hand-card-"]');
        const count = await handCards.count();
        for (let i = 0; i < count; i++) {
          const card = handCards.nth(i);
          if (!(await card.isEnabled())) continue;
          await card.click();
          await alicePage.waitForTimeout(60);
          if (await isEnabled(alicePage, 'ek-play-card-btn')) {
            await alicePage.getByTestId('ek-play-card-btn').click();
            actions += 1;
            await alicePage.waitForTimeout(200);
            break;
          }
          // Deselect before trying next card.
          await card.click();
        }
        continue;
      }

      await alicePage.getByTestId('ek-draw-btn').click();
      actions += 1;
      await alicePage.waitForTimeout(200);
      continue;
    }

    await alicePage.waitForTimeout(120);
  }

  assert(actions >= 1, `Exploding Kittens: expected at least 1 human action/prompt resolution, got ${actions}`);
  metrics.turnsPlayed += actions;
  metrics.gamesTested.push('exploding-kittens');
  metrics.checks.push('game_exploding_kittens_e2e_ok');
}

async function playWizard(session, screenshotDir, metrics) {
  const { alicePage, tvPage } = session;
  // Wizard requires >= 3 players (setupRoomSession already added 2 bots => 3 players total).
  await selectGameAndStart(alicePage, tvPage, 'wizard', 'game-stage-wizard', 'tv-wizard-stage');

  let actions = 0;
  let shotTaken = false;
  const deadline = Date.now() + 30000;
  while (Date.now() < deadline && actions < 4) {
    if (
      !shotTaken &&
      !(await isVisible(alicePage, 'round-summary')) &&
      (await tvPage.locator('[data-testid="tv-wizard-stage"] .playing-card').count()) >= 1
    ) {
      await tvPage.screenshot({ path: path.join(screenshotDir, '17-wizard-tv.png') });
      await alicePage.screenshot({ path: path.join(screenshotDir, '17-wizard-phone.png') });
      metrics.screenshots.push('17-wizard-tv.png', '17-wizard-phone.png');
      shotTaken = true;
    }

    if (await isVisible(alicePage, 'round-summary')) {
      if (await clickIfVisible(alicePage, 'next-round-btn')) {
        await alicePage.waitForTimeout(220);
        continue;
      }
      break;
    }

    if (await isVisible(alicePage, 'wizard-trump-picker')) {
      if (
        (await clickIfVisible(alicePage, 'wizard-werewolf-swap-red')) ||
        (await clickIfVisible(alicePage, 'wizard-trump-red'))
      ) {
        actions += 1;
        await alicePage.waitForTimeout(180);
        continue;
      }
    }

    if (await isVisible(alicePage, 'wizard-bid-panel')) {
      // Tap wizard-bid-opt-<n> directly (wizard-bid-btn is a disabled hint).
      if (await clickFirstEnabled(alicePage, '[data-testid^="wizard-bid-opt-"]')) {
        actions += 1;
        await alicePage.waitForTimeout(200);
        continue;
      }
    }

    if (await isVisible(alicePage, 'wizard-cloud-panel')) {
      if (await clickFirstEnabled(alicePage, '[data-testid^="wizard-cloud-delta-"]')) {
        actions += 1;
        await alicePage.waitForTimeout(180);
        continue;
      }
    }

    if (await clickFirstEnabled(alicePage, '[data-testid^="wizard-juggler-pass-"]')) {
      actions += 1;
      await alicePage.waitForTimeout(180);
      continue;
    }

    if (await clickFirstEnabled(alicePage, '[data-testid^="wizard-hand-card-"]')) {
      await alicePage.waitForTimeout(100);
      if (await isEnabled(alicePage, 'wizard-play-btn')) {
        await clickIfVisible(alicePage, 'wizard-declare-suit-red');
        await alicePage.getByTestId('wizard-play-btn').click();
      }
      actions += 1;
      await alicePage.waitForTimeout(200);
      continue;
    }

    await alicePage.waitForTimeout(120);
  }

  assert(shotTaken, 'Wizard TV screenshot must capture active cards on screen');
  assert(actions >= 2, `Wizard: expected at least 2 human actions (bid + play), got ${actions}`);
  metrics.turnsPlayed += actions;
  metrics.gamesTested.push('wizard');
  metrics.checks.push('game_wizard_e2e_ok');
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

export async function runAllGamesAndModsE2E({ browser, spawnServer, screenshotDir }) {
  await fs.mkdir(screenshotDir, { recursive: true });
  const errors = [];
  const externalRequests = [];
  const metrics = {
    startedAt: new Date().toISOString(),
    checks: [],
    screenshots: [],
    gamesTested: [],
    turnsPlayed: 0,
  };

  // 1. Visual Pack .zip upload, live PNG/theme/strings/audio verification, persistence, reset & delete.
  await testVisualPackLifecycle({ browser, spawnServer, screenshotDir, metrics, errors, externalRequests });

  // 2. Real headless Chrome playthrough of ALL 7 new games with TV + Host phone + bots.
  const gameRunners = [
    ['uno', 2, playUno],
    ['flip7', 2, playFlip7],
    ['flip7-vengeance', 2, playFlip7Vengeance],
    ['nope', 2, playNope],
    ['skyjo', 2, playSkyjo],
    ['exploding-kittens', 2, playExplodingKittens],
    ['wizard', 2, playWizard],
  ];

  for (const [gameId, botCount, runner] of gameRunners) {
    console.log(`    [e2e] Running game: ${gameId} (${botCount + 1} players)`);
    const srv = await spawnServer({ botDelayMs: 35 });
    let session;
    try {
      session = await setupRoomSession({
        browser,
        baseUrl: srv.baseUrl,
        errors,
        externalRequests,
        bots: botCount,
      });
      await runner(session, screenshotDir, metrics);
    } finally {
      if (session) await session.close();
      await srv.stop({ cleanup: true });
    }
  }

  assert.equal(errors.length, 0, `Browser errors detected across all-games/mods:\n${errors.join('\n')}`);
  assert.equal(
    externalRequests.length,
    0,
    `External requests detected across all-games/mods (must be 100% offline):\n${externalRequests.join('\n')}`
  );
  metrics.checks.push('all_games_and_mods_zero_errors_and_zero_external_requests');
  metrics.passed = true;
  metrics.finishedAt = new Date().toISOString();
  return metrics;
}
