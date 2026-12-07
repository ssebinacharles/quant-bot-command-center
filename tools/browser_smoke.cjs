#!/usr/bin/env node
// Real Chromium + actual API, disposable SYNTHETIC fixtures; no broker calls.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const net = require('node:net');
const crypto = require('node:crypto');
const { spawn, spawnSync } = require('node:child_process');
const { chromium } = require(process.env.SNAIL_PLAYWRIGHT_MODULE || 'playwright');
const root = path.resolve(__dirname, '..');
const port = () => new Promise((resolve, reject) => {
  const server = net.createServer(); server.on('error', reject);
  server.listen(0, '127.0.0.1', () => { const value = server.address().port; server.close(() => resolve(value)); });
});
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
(async () => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'snail-browser-fixture-'));
  const apiPort = await port(), uiPort = await port();
  const apiOrigin = `http://127.0.0.1:${apiPort}`, uiOrigin = `http://127.0.0.1:${uiPort}`;
  const password = crypto.randomBytes(24).toString('hex'), bridge = crypto.randomBytes(32).toString('hex');
  const suffix = process.platform === 'win32' ? '.exe' : '';
  const binary = name => path.join(root, 'rust-backend', 'target', 'debug', name + suffix);
  const hash = spawnSync(binary('snail-hash-password'), ['--stdin'], { input: password, encoding: 'utf8' });
  assert.equal(hash.status, 0, hash.stderr);
  let apiLog = '', uiLog = '', browser;
  const api = spawn(binary('snail-api'), [], { cwd: temp, env: { ...process.env,
    SNAIL_LISTEN: `127.0.0.1:${apiPort}`, DATABASE_URL: 'sqlite://' + path.join(temp, 'test.db'),
    SNAIL_ADMIN_USER: 'browser-fixture', SNAIL_ADMIN_PASSWORD_HASH: hash.stdout.trim(), SNAIL_BRIDGE_TOKEN: bridge, RUST_LOG: 'warn' } });
  api.stdout.on('data', d => apiLog += d); api.stderr.on('data', d => apiLog += d);
  const ui = spawn(process.execPath, [path.join(root, 'frontend/node_modules/vite/bin/vite.js'), '--host', '127.0.0.1', '--port', String(uiPort), '--strictPort'],
    { cwd: path.join(root, 'frontend'), env: { ...process.env, SNAIL_RUST_ORIGIN: apiOrigin } });
  ui.stdout.on('data', d => uiLog += d); ui.stderr.on('data', d => uiLog += d);
  const wait = async (url, process) => {
    for (let i = 0; i < 200; i++) {
      try { if ((await fetch(url)).ok) return; } catch { /* poll temporary process */ }
      assert.equal(process.exitCode, null, 'fixture process exited before readiness'); await pause(50);
    }
    throw new Error('Fixture readiness timeout');
  };
  try {
    await wait(apiOrigin + '/health/live', api); await wait(uiOrigin, ui);
    let token;
    const call = async (url, body, feed = false) => {
      const response = await fetch(apiOrigin + url, { method: body ? 'POST' : 'GET',
        headers: { 'Content-Type': 'application/json', ...(feed ? { 'x-snail-bridge-token': bridge } : token ? { Authorization: 'Bearer ' + token } : {}) },
        body: body ? JSON.stringify(body) : undefined });
      assert(response.ok, url + ' returned ' + response.status); return response.json();
    };
    token = (await call('/api/auth/login/', { username: 'browser-fixture', password })).token;
    const system = await call('/api/alpha/system/');
    assert.equal(system.version, JSON.parse(fs.readFileSync(path.join(root, 'frontend/package.json'), 'utf8')).version);
    fs.writeFileSync(path.join(root, 'validation/m1-native-engine.json'), JSON.stringify({ version: system.version, engine_hash: system.engine_hash }, null, 2) + '\n');
    const frames = { M1: 60, M5: 300, M15: 900, H1: 3600, H4: 14400, D1: 86400 };
    const config = { source_id: 'SYNTHETIC-BROWSER-TEST', history_bars: 240, markets: [{ symbol: 'EURUSD', broker_symbol: 'EURUSD', point_size: 0.00001,
      timeframes: Object.keys(frames).map(timeframe => ({ timeframe, offset_seconds: 0 })), windows: [{ start_minute: 0, end_minute: 10080 }], closures: [] }] };
    const cid = (await call('/api/alpha/intelligence/config/', { expected_config_id: null, config })).config_id;
    const plan = await call('/api/bridge/intelligence/plan', null, true);
    let gap;
    for (const lane of plan.lanes) {
      const request = lane.requests[0]; const bars = [];
      for (let ts = request.from_open; ts <= request.to_open; ts += lane.seconds) {
        const price = 1.1 + bars.length * 0.00001;
        bars.push({ symbol: lane.symbol, timeframe: lane.timeframe, timestamp: ts, open: price, high: price + 0.001, low: price - 0.001, close: price, tick_volume: 100, spread_points: 10 });
      }
      const body = { config_id: cid, source_id: config.source_id, symbol: lane.symbol, timeframe: lane.timeframe,
        from_open: request.from_open, to_open: request.to_open, bars, error: null, purpose: 'RECOVERY' };
      if (lane.timeframe === 'M1') { const missing = body.bars.splice(100, 1)[0]; gap = { ...body, from_open: missing.timestamp, to_open: missing.timestamp, bars: [missing] }; }
      await call('/api/bridge/intelligence/batch', body, true);
    }
    browser = await chromium.launch({ executablePath: process.env.SNAIL_CHROMIUM || '/usr/bin/chromium', headless: true });
    const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
    const errors = []; page.on('pageerror', error => errors.push(error.message));
    await page.goto(uiOrigin);
    await page.getByRole('button', { name: 'SIGN IN', exact: true }).click();
    await page.getByLabel('USERNAME', { exact: true }).fill('browser-fixture');
    await page.getByLabel('PASSWORD', { exact: true }).fill(password);
    await page.locator('form').getByRole('button', { name: 'SIGN IN', exact: true }).click();
    await page.locator('.auth-modal').waitFor({ state: 'hidden' });
    await page.getByRole('button', { name: 'INTELLIGENCE', exact: true }).click();
    await page.getByRole('button', { name: 'Capture all timeframes', exact: true }).waitFor();
    await page.getByRole('button', { name: 'Capture all timeframes', exact: true }).click();
    await page.getByRole('status').filter({ hasText: 'Required frames: 5/6' }).waitFor();
    console.log('PASS: real login and six-frame capture display required-gap abstention');
    await call('/api/bridge/intelligence/batch', gap, true);
    await page.getByRole('button', { name: 'Capture all timeframes', exact: true }).click();
    await page.getByRole('status').filter({ hasText: 'Required frames: 6/6' }).waitFor();
    await page.getByRole('button', { name: 'Replay aligned evidence', exact: true }).click();
    await page.getByText('Aligned replay passed: frozen evidence reproduces exactly.', { exact: true }).waitFor();
    console.log('PASS: late repair, current aligned capture and exact replay use actual backend records');
    await page.getByRole('button', { name: 'Alignment history', exact: true }).click();
    await page.getByRole('columnheader', { name: 'Saved cutoff', exact: true }).waitFor();
    assert(await page.getByRole('button', { name: 'Verify', exact: true }).count() >= 2);
    assert(await page.getByRole('columnheader', { name: 'Readiness / bars', exact: true }).count() === 1);
    assert((await page.locator('body').innerText()).includes('SYNTHETIC-BROWSER-TEST'));
    const outputs = path.join(root, 'validation'); fs.mkdirSync(outputs, { recursive: true });
    await page.screenshot({ path: path.join(outputs, 'm1-browser-desktop-synthetic.png'), fullPage: true });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.getByRole('button', { name: 'Capture all timeframes', exact: true }).scrollIntoViewIfNeeded();
    await page.screenshot({ path: path.join(outputs, 'm1-browser-mobile-synthetic.png'), fullPage: true });
    const dimensions = await page.evaluate(() => ({ viewport: innerWidth, body: document.documentElement.scrollWidth }));
    assert(dimensions.body <= dimensions.viewport + 2, JSON.stringify(dimensions));
    assert.deepEqual(errors, []);
    console.log('PASS: alignment history, per-feature readiness and mobile viewport without page overflow');
    console.log('BROWSER_SMOKE_PASSED — synthetic fixture database only; no broker connection');
  } finally {
    if (browser) await browser.close();
    const stop = async child => { if (child.exitCode === null) { const done = new Promise(resolve => child.once('exit', resolve)); child.kill(); await done; } };
    await Promise.all([stop(api), stop(ui)]);
    fs.rmSync(temp, { recursive: true, force: true });
    if (process.exitCode) { console.error(apiLog.slice(-3000)); console.error(uiLog.slice(-1000)); }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
