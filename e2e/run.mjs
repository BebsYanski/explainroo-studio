#!/usr/bin/env node
// End-to-end tests: drive the real release binary (Rust + WebKitGTK webview) through tauri-driver.
//
// Requirements (Linux): `cargo install tauri-driver --locked` and `sudo apt install webkitgtk-webdriver`
// (package name on Ubuntu 26.04; older releases call it webkit2gtk-driver). Build first:
// `npm run app:build -- --no-bundle`.
//
// Isolation: the app runs with XDG_DATA_HOME / XDG_CONFIG_HOME / XDG_CACHE_HOME pointing into a
// temporary folder, so its database AND webview storage are throwaway. The suite asserts at the end
// that the user's real studio.db was not modified.

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const ROOT = resolve(import.meta.dirname, "..");
const APP = join(ROOT, "src-tauri/target/release/explainroo-studio");
const DRIVER = process.env.TAURI_DRIVER ?? join(homedir(), ".cargo/bin/tauri-driver");
const PORT = 4444;
const BASE = `http://127.0.0.1:${PORT}`;
const ELEMENT = "element-6066-11e4-a52e-4f735466cecf"; // W3C WebDriver element key
const REAL_DB = join(homedir(), ".local/share/com.yan.explainroostudio/studio.db");

// ---------- preflight ----------
function which(cmd) {
  return (process.env.PATH ?? "").split(":").some((d) => existsSync(join(d, cmd)));
}
const missing = [];
if (!existsSync(APP)) missing.push(`release binary (${APP}): run "npm run app:build -- --no-bundle"`);
if (!existsSync(DRIVER)) missing.push(`tauri-driver (${DRIVER}): run "cargo install tauri-driver --locked"`);
if (!which("WebKitWebDriver")) missing.push('WebKitWebDriver: run "sudo apt install webkitgtk-webdriver"');
if (missing.length) {
  console.error("E2E prerequisites missing:\n - " + missing.join("\n - "));
  process.exit(2);
}

const hash = (p) => (existsSync(p) ? createHash("sha256").update(readFileSync(p)).digest("hex") : null);
const realDbBefore = hash(REAL_DB);

// ---------- isolated environment and fixtures ----------
// Studio uses the operating system's key store (Phase F). The whole suite runs inside a private
// D-Bus session with a throwaway, unlocked GNOME Keyring, so the user's own keyring is never touched.
if (process.platform === "linux" && process.env.STUDIO_TEST_KEYRING_INNER !== "1") {
  const script = resolve(import.meta.dirname, "../scripts/with-test-keyring.sh");
  const r = spawnSync(script, [process.execPath, ...process.argv.slice(1)], { stdio: "inherit" });
  process.exit(r.status ?? 1);
}
const userBus = `unix:path=/run/user/${process.getuid?.()}/bus`;
if (process.platform === "linux" && process.env.DBUS_SESSION_BUS_ADDRESS === userBus) {
  console.error("refusing: the E2E must not run on the user's own session bus (key store)");
  process.exit(1);
}

const tmp = mkdtempSync(join(tmpdir(), "studio-e2e-"));
const xdg = { XDG_DATA_HOME: join(tmp, "data"), XDG_CONFIG_HOME: join(tmp, "config"), XDG_CACHE_HOME: join(tmp, "cache") };
Object.values(xdg).forEach((d) => mkdirSync(d, { recursive: true }));
const dbPath = join(xdg.XDG_DATA_HOME, "com.yan.explainroostudio/studio.db");

const fakeExplainroo = join(tmp, "explainroo");
mkdirSync(join(fakeExplainroo, "bin"), { recursive: true });
// A stand-in for Explainroo that only answers `voice <dir> --estimate --json` (canned, harmless).
// Every other command prints nothing useful and fails, like a broken install would.
writeFileSync(
  join(fakeExplainroo, "bin/explainroo.js"),
  [
    "const a = process.argv.slice(2);",
    // Every invocation logs the NAMES of credential-like variables it received (never values), the
    // settings folder it was given and its working folder, so the suite can prove isolation.
    "{ const fs = require('node:fs'); const crypto = require('node:crypto');",
    "  const withheld = (n) => /(_API_KEY|_APIKEY|_TOKEN|_SECRET|_SECRET_KEY|_ACCESS_KEY|_PRIVATE_KEY|_PASSWORD|_PASSWD|_CREDENTIALS)$/i.test(n) || /^EXPLAINROO_.*_URL$/i.test(n) || /^(YOUTUBE_CLIENT_ID)$/.test(n);",
    "  const cfg = process.env.EXPLAINROO_CONFIG || null;",
    "  fs.appendFileSync(" + JSON.stringify(join(tmp, "env-log.jsonl")) + ", JSON.stringify({ cmd: a[0], project: a[1] || null, filesOff: process.env.EXPLAINROO_ENV_FILES === '0', noRetry: process.env.EXPLAINROO_ELEVENLABS_RETRIES === '0', retryProbe: !!process.env.EXPLAINROO_ELEVENLABS_URL, provider: a.includes('--provider') ? a[a.indexOf('--provider') + 1] : null, withheld: Object.keys(process.env).filter(withheld), config: cfg, configEntries: cfg && fs.existsSync(cfg) ? fs.readdirSync(cfg) : null, cwd: process.cwd(), cwdEntries: fs.readdirSync(process.cwd()) }) + '\\n'); }",
    "if (a[0] === 'services' && a.includes('--json')) {",
    "  const fs = require('node:fs');",
    "  const doc = JSON.parse(fs.readFileSync(" + JSON.stringify(resolve(import.meta.dirname, "../src-tauri/src/services/providers/fixtures/services-0.5.0.json")) + ", 'utf8'));",
    // Like a patched Explainroo: with EXPLAINROO_ENV_FILES=0 only the environment counts; without it,
    // ElevenLabs is "connected" through the settings file (Explainroo's own key). The file named
    // 'no-switch' next to this script makes it behave like an Explainroo without the switch.
    "  const noSwitch = fs.existsSync(" + JSON.stringify(join(tmp, "explainroo/no-switch")) + ");",
    "  const cfg = process.env.EXPLAINROO_CONFIG; const cfgEnv = cfg && fs.existsSync(cfg + '/.env') ? fs.readFileSync(cfg + '/.env', 'utf8') : '';",
    "  const off = process.env.EXPLAINROO_ENV_FILES === '0' && !noSwitch;",
    "  for (const s of doc.services) if (s.connected !== undefined) { const v = s.setup.env[0]; s.connected = !!process.env[v] || (!off && (cfgEnv.includes(v + '=') || (s.id === 'elevenlabs' && !cfg))); }",
    "  console.log(JSON.stringify(doc)); process.exit(0);",
    "}",
    // The retry probe points ElevenLabs at Studio's local stand-in: like the real connector, 1 try
    // with the switch, 3 without ('retries' file next to this script = an Explainroo without it).
    "if (a[0] === 'voices' && process.env.EXPLAINROO_ELEVENLABS_URL) {",
    "  const tries = process.env.EXPLAINROO_ELEVENLABS_RETRIES === '0' && !require('node:fs').existsSync(" + JSON.stringify(join(tmp, "explainroo/retries")) + ") ? 1 : 3;",
    // Synchronous (a child per request), so the rest of this flat script never runs first.
    "  for (let i = 0; i < tries; i++) require('node:child_process').spawnSync(process.execPath, ['-e', 'fetch(process.argv[1]).catch(() => {})', process.env.EXPLAINROO_ELEVENLABS_URL + '/v2/voices']);",
    "  console.log(JSON.stringify({ error: 'ElevenLabs is busy. Try again in a moment.' })); process.exit(1);",
    "}",
    "if (a[0] === 'voices' && a.includes('--provider')) {",
    "  const key = process.env.ELEVENLABS_API_KEY || process.env.CARTESIA_API_KEY || '';",
    "  console.error('debug: listing voices with key ' + key);",
    "  if (key.endsWith('-good')) { console.log(JSON.stringify({ voices: [{ name: 'Rachel', id: 'r1', labels: {} }, { name: 'Adam', id: 'a1', labels: {} }, { name: 'Bella', id: 'b1', labels: {} }], echo: key })); process.exit(0); }",
    "  if (key.endsWith('-offline')) { console.log(JSON.stringify({ error: 'ElevenLabs did not answer. Check your connection and try again.' })); process.exit(1); }",
    "  console.log(JSON.stringify({ error: 'ElevenLabs rejected the API key ' + key + '. Ask the user to check the key and its permissions.' })); process.exit(1);",
    "}",
    "if (a[0] === 'voice' && a.includes('--estimate') && a.includes('--json')) {",
    "  console.log(JSON.stringify({ estimate: { seconds: 95.5, words: 240 } }, null, 2));",
    "  process.exit(0);",
    "}",
    "const fs = require('node:fs');",
    "if (a[0] === 'themes') { console.log(JSON.stringify({ themes: { paper: 'hand-drawn', midnight: 'dark' } })); process.exit(0); }",
    "if (a[0] === 'formats') { console.log(JSON.stringify({ formats: [{ name: 'youtube', width: 1920, height: 1080, use: 'wide' }] })); process.exit(0); }",
    "if (a[0] === 'voices') { console.log(JSON.stringify({ voices: { af_heart: 'American English, female (default)' }, languages: { af_heart: 'en' } })); process.exit(0); }",
    "if (a[0] === 'history') {",
    "  const v = a[1] + '/out/video.mp4'; const versions = [];",
    "  if (fs.existsSync(v)) { const sha256 = require('node:crypto').createHash('sha256').update(fs.readFileSync(v)).digest('hex');",
    "    const line = { file: 'out/video.mp4', full: true, sha256 }; if (fs.existsSync(a[1] + '/out/.verified-' + sha256)) line.verify = { ok: true, warnings: [] }; versions.push(line); }",
    "  console.log(JSON.stringify({ open: [], spend: { usd: 0, attempts: 0, unknown_price: 0, may_have_cost_usd: 0, characters: {} }, versions, jobs: [] })); process.exit(0);",
    "}",
    "if (a[0] === 'render') { fs.mkdirSync(a[1] + '/out', { recursive: true }); console.error('render: drawing 30 frames'); fs.copyFileSync(process.env.STUDIO_E2E_MP4, a[1] + '/out/video.mp4'); console.log('out/video.mp4'); process.exit(0); }",
    "if (a[0] === 'verify') { const sha256 = require('node:crypto').createHash('sha256').update(fs.readFileSync(a[1] + '/out/video.mp4')).digest('hex'); fs.writeFileSync(a[1] + '/out/.verified-' + sha256, ''); console.log('verify: passed'); process.exit(0); }",
    "if (a[0] === 'voice' && !a.includes('--estimate')) {",
    "  if (process.env.ELEVENLABS_API_KEY) { console.log('debug: buying speech with key ' + process.env.ELEVENLABS_API_KEY); console.error('stderr: key=' + process.env.ELEVENLABS_API_KEY); }",
    "  const dir = a[1]; const ids = [...fs.readFileSync(dir + '/script.md', 'utf8').matchAll(/^##\\s+(\\S+)/gm)].map((m) => m[1]);",
    "  fs.mkdirSync(dir + '/build/voice', { recursive: true });",
    "  ids.forEach((id, i) => { console.error('voice scene ' + (i + 1) + '/' + ids.length + ' ' + id + ': made'); fs.writeFileSync(dir + '/build/voice/' + id + '.wav', 'RIFF'); fs.writeFileSync(dir + '/build/voice/' + id + '.json', '{}'); });",
    "  fs.writeFileSync(dir + '/build/timeline.json', '{}');",
    "  console.log('total ' + ids.length + ' scenes');",
    "  process.exit(0);",
    "}",
    "if (a[0] === 'check' && a.includes('--json')) {",
    "  const dir = a[1]; const scenes = fs.existsSync(dir + '/scenes.js') ? fs.readFileSync(dir + '/scenes.js', 'utf8') : '';",
    "  if (scenes.includes('OVERFLOW')) { console.log(JSON.stringify({ issues: [{ level: 'error', scene: 'end', t: 0.25, message: 'text runs off the frame' }], duration: 5, scenes: 2 }, null, 2)); process.exit(1); }",
    "  console.log(JSON.stringify({ issues: [], duration: 5, scenes: 2 }, null, 2)); process.exit(0);",
    "}",
    "const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');",
    "if (a[0] === 'sheet' && fs.existsSync(a[1] + '/FAIL_SHEET')) { console.error('error: sheet failed on purpose'); process.exit(1); }",
    "if (a[0] === 'sheet') { fs.mkdirSync(a[1] + '/out', { recursive: true }); fs.writeFileSync(a[1] + '/out/sheet.jpg', PNG); console.log('out/sheet.jpg (12 frames)'); process.exit(0); }",
    "if (a[0] === 'still') {",
    "  const dir = a[1]; const ids = [...fs.readFileSync(dir + '/script.md', 'utf8').matchAll(/^##\\s+(\\S+)/gm)].map((m) => m[1]);",
    "  fs.mkdirSync(dir + '/out/stills', { recursive: true });",
    "  ids.forEach((id) => { fs.writeFileSync(dir + '/out/stills/' + id + '@end.png', PNG); console.log(id + '@end  ' + dir + '/out/stills/' + id + '@end.png'); });",
    "  process.exit(0);",
    "}",
    "if (a[0] === 'init') {",
    "  const dir = a[1]; const title = (a.find((x) => x.startsWith('--title=')) || '').slice(8);",
    "  fs.mkdirSync(dir + '/assets', { recursive: true });",
    "  fs.writeFileSync(dir + '/video.json', JSON.stringify({ title, voice: 'af_heart' }));",
    "  fs.writeFileSync(dir + '/script.md', '# ' + title + '\\n\\n## intro\\nHello.\\n');",
    "  fs.writeFileSync(dir + '/scenes.js', '');",
    "  console.log(JSON.stringify({ dir }));",
    "  process.exit(0);",
    "}",
    "console.error('fake explainroo: ' + a.join(' ') + ' is not supported');",
    "process.exit(1);",
  ].join("\n"),
);
// Studio re-checks isolation support when Explainroo's src/env.js changes (its cache key).
mkdirSync(join(fakeExplainroo, "src"), { recursive: true });
writeFileSync(join(fakeExplainroo, "src/env.js"), "// fake\n");
writeFileSync(join(fakeExplainroo, "package.json"), JSON.stringify({ name: "explainroo", version: "9.9.9-e2e" }));

// A real 1-second H.264/AAC MP4 for the fake render (needs ffmpeg, which Studio requires anyway).
const fixtureMp4 = join(tmp, "fixture.mp4");
{
  const { execFileSync } = await import("node:child_process");
  execFileSync("ffmpeg", ["-v", "error", "-f", "lavfi", "-i", "color=c=navy:s=64x48:d=1", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo", "-shortest", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", fixtureMp4]);
}

const videos = join(tmp, "videos");
for (const [name, title] of [["alpha", "Alpha video"], ["beta", "Beta video"]]) {
  mkdirSync(join(videos, name), { recursive: true });
  writeFileSync(join(videos, name, "video.json"), JSON.stringify({ title, voice: "af_heart" }));
  writeFileSync(join(videos, name, "script.md"), `# ${title}\n\n## intro\nHello.\n\n## end\nBye.\n`);
}

// A snap-launched terminal leaks GTK variables that crash WebKitGTK (see scripts/dev.sh).
// Credentials planted in Studio's own environment: none may ever reach a child process (lever A).
const INHERITED = {
  OPENROUTER_API_KEY: "e2e-inherited-openrouter-canary-71d3",
  ELEVENLABS_API_KEY: "e2e-inherited-elevenlabs-canary-0b9c",
  SOME_SERVICE_TOKEN: "e2e-inherited-token-canary-5e2a",
  EXPLAINROO_ELEVENLABS_URL: "http://127.0.0.1:9/e2e-redirect-canary",
};
const env = { ...process.env, ...xdg, ...INHERITED, STUDIO_E2E_MP4: fixtureMp4 };
for (const k of Object.keys(env)) {
  if (/^(SNAP|GTK_|GIO_|GDK_PIXBUF|GSETTINGS_SCHEMA_DIR$|LOCPATH$)/.test(k)) delete env[k];
}
if (process.env.XDG_DATA_DIRS_VSCODE_SNAP_ORIG) env.XDG_DATA_DIRS = process.env.XDG_DATA_DIRS_VSCODE_SNAP_ORIG;

// ---------- minimal WebDriver client ----------
async function wd(method, path, body) {
  const res = await fetch(BASE + path, {
    method,
    headers: { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(`${method} ${path}: ${res.status} ${JSON.stringify(json.value ?? json)}`);
  return json.value;
}

class Session {
  static async start() {
    const value = await wd("POST", "/session", {
      capabilities: { alwaysMatch: { browserName: "wry", "tauri:options": { application: APP } } },
    });
    const s = new Session(value.sessionId);
    await s.waitText("h1", /\S/); // app rendered
    return s;
  }
  constructor(id) {
    this.id = id;
  }
  p(path) {
    return `/session/${this.id}${path}`;
  }
  async find(selector, timeout = 8000) {
    const using = selector.startsWith("/") ? "xpath" : "css selector";
    const end = Date.now() + timeout;
    let last;
    while (Date.now() < end) {
      try {
        const v = await wd("POST", this.p("/element"), { using, value: selector });
        return v[ELEMENT];
      } catch (e) {
        last = e;
        await sleep(150);
      }
    }
    throw new Error(`not found: ${selector} (${last?.message})`);
  }
  async click(selector) {
    const el = await this.find(selector);
    // Centre the target first so fixed overlays (toasts in the corner) cannot cover it.
    await this.js("arguments[0].scrollIntoView({ block: 'center', inline: 'center' });", { [ELEMENT]: el });
    await wd("POST", this.p(`/element/${el}/click`), {});
  }
  async type(selector, text, { clear = false } = {}) {
    const el = await this.find(selector);
    if (clear) await wd("POST", this.p(`/element/${el}/clear`), {});
    await wd("POST", this.p(`/element/${el}/value`), { text });
  }
  // textContent, not WebDriver "visible text": WebKitWebDriver reports "" for elements styled
  // with overflow:hidden + ellipsis (Tailwind `truncate`), although they render normally.
  async text(selector) {
    const el = await this.find(selector);
    return (await this.js("return arguments[0].textContent.trim();", { [ELEMENT]: el })) ?? "";
  }
  async js(script, ...args) {
    return wd("POST", this.p("/execute/sync"), { script, args });
  }
  async waitText(selector, pattern, timeout = 8000) {
    const end = Date.now() + timeout;
    let seen = "";
    while (Date.now() < end) {
      try {
        seen = await this.text(selector);
        if (pattern.test(seen)) return seen;
      } catch {
        // element may be re-rendering
      }
      await sleep(150);
    }
    throw new Error(`"${selector}" never matched ${pattern}; last text: ${JSON.stringify(seen)}`);
  }
  async waitFor(fn, what, timeout = 8000) {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      if (await fn().catch(() => false)) return;
      await sleep(150);
    }
    throw new Error(`timed out waiting for ${what}`);
  }
  async route(hash) {
    await this.js(`window.location.hash = arguments[0];`, hash);
  }
  async quit() {
    await wd("DELETE", this.p("")).catch(() => {});
  }
}

/** PIDs of live diagnostic helper processes (Studio started with --studio-selftest). */
function selftestPids() {
  const pids = [];
  for (const d of readdirSync("/proc")) {
    if (!/^\d+$/.test(d)) continue;
    try {
      const cmd = readFileSync(`/proc/${d}/cmdline`, "utf8");
      const state = readFileSync(`/proc/${d}/stat`, "utf8").split(") ")[1]?.[0];
      if (cmd.includes("--studio-selftest") && state !== "Z") pids.push(Number(d));
    } catch {
      // process ended while scanning
    }
  }
  return pids;
}

// Provider keys used with the fake Explainroo (its voice list answers by suffix). Never real keys.
const KEYS = {
  good: "e2e-elevenlabs-key-4f81c2d9-good",
  bad: "e2e-elevenlabs-key-90ab17e3-bad",
  offline: "e2e-elevenlabs-key-6c5d08fa-offline",
};
const elevenCard = "//*[normalize-space()='ElevenLabs']/ancestor::*[.//button[normalize-space()='Add key' or normalize-space()='Replace key']][1]";
/** Every file under a folder whose bytes contain one of the needles (for leak searches). */
function filesContaining(dir, needles) {
  const hits = [];
  const walk = (d) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.isFile()) {
        const b = readFileSync(p);
        for (const n of needles) if (b.includes(n)) hits.push(`${p}: ${n.slice(0, 12)}…`);
      }
    }
  };
  walk(dir);
  return hits;
}

const byText = (tag, text) => `//${tag}[normalize-space()=${JSON.stringify(text)}]`;
const bodyText = (s) => s.js("return document.body.innerText;");

/** Optional review screenshots (E2E_SHOTS=<folder>); failures always keep evidence. */
async function shot(name) {
  if (!process.env.E2E_SHOTS || !session) return;
  const png = await wd("GET", session.p("/screenshot")).catch(() => null);
  mkdirSync(process.env.E2E_SHOTS, { recursive: true });
  if (png) writeFileSync(join(process.env.E2E_SHOTS, name + ".png"), Buffer.from(png, "base64"));
}

// ---------- tests ----------
const results = [];
async function test(name, fn) {
  try {
    await fn();
    results.push([true, name]);
    console.log(`  ok   ${name}`);
  } catch (e) {
    results.push([false, name, e]);
    console.log(`  FAIL ${name}\n       ${e.message}`);
    // Keep evidence: a screenshot and the visible text of the failing screen.
    if (session) {
      const shot = await wd("GET", session.p("/screenshot")).catch(() => null);
      const dir = process.env.E2E_ARTIFACTS ?? join(ROOT, "e2e/failures");
      mkdirSync(dir, { recursive: true });
      const base = join(dir, name.replace(/[^a-z0-9]+/gi, "-").slice(0, 60));
      if (shot) writeFileSync(base + ".png", Buffer.from(shot, "base64"));
      writeFileSync(base + ".txt", String(await bodyText(session).catch(() => "")));
      console.log(`       evidence: ${base}.png`);
    }
  }
}

const driver = spawn(DRIVER, ["--port", String(PORT)], { env, stdio: ["ignore", "ignore", "pipe"] });
let driverErr = "";
driver.stderr.on("data", (d) => (driverErr += d));

let session;
try {
  for (let i = 0; i < 50; i++) {
    if (await fetch(BASE + "/status").then(() => true, () => false)) break;
    await sleep(100);
  }
  console.log("Explainroo Studio E2E (isolated data in " + tmp + ")");

  session = await Session.start();
  const s = session;

  await test("first launch shows the dashboard empty state, dark theme by default", async () => {
    await s.waitText("h1", /^Dashboard$/);
    await s.waitFor(async () => /No projects registered yet/.test(await bodyText(s)), "empty state");
    if (!(await s.js("return document.documentElement.classList.contains('dark');"))) throw new Error("not dark");
    if (!existsSync(dbPath)) throw new Error("isolated database was not created at " + dbPath);
  });

  await test("diagnostics: saving the Explainroo folder runs the read-only detection", async () => {
    await s.click(byText("a", "Diagnostics"));
    await s.waitText("h1", /^Diagnostics$/);
    await s.waitFor(async () => /Location not set/.test(await bodyText(s)), "not configured yet");
    await s.type("#explainroo-path", fakeExplainroo + "\uE007");
    await s.waitFor(async () => /version 9\.9\.9-e2e/.test(await bodyText(s)), "detection result");
    if (!/Untested version \(tested with 0\.5\.0\)/.test(await bodyText(s))) throw new Error("expected an untested-version warning");
  });

  await test("diagnostics: real tools are detected; confirming and clearing a choice works", async () => {
    const t = await bodyText(s);
    for (const label of ["Node.js", "FFmpeg", "ffprobe", "Chrome / Chromium", "Visual Studio Code"]) {
      if (!t.includes(label)) throw new Error(`missing tool row: ${label}`);
    }
    await s.click(`//li[@aria-label='FFmpeg']//button[normalize-space()='Confirm']`);
    await s.waitFor(async () => /Chosen in Studio/.test(await s.text("li[aria-label='FFmpeg']")), "ffmpeg pinned");
    await s.click(`//li[@aria-label='FFmpeg']//button[normalize-space()='Use detection']`);
    await s.waitFor(async () => /Detected/.test(await s.text("li[aria-label='FFmpeg']")), "back to detection");
  });

  await test("diagnostics: unreadable doctor output is reported as a failure, never a pass", async () => {
    await s.click(byText("button", "Run doctor"));
    await s.waitFor(async () => /Could not read doctor's answer/.test(await bodyText(s)), "doctor error", 20000);
    if (/All checks passed/.test(await bodyText(s))) throw new Error("must not report success");
  });

  await test("theme and sidebar preferences change the UI", async () => {
    await s.click(byText("a", "Settings"));
    await s.waitText("h1", /^Settings$/);
    await s.click(`//*[@role='radio' and normalize-space()='Light']`);
    await s.waitFor(async () => !(await s.js("return document.documentElement.classList.contains('dark');")), "light theme");
    await s.click("button[aria-label='Collapse sidebar']");
    await s.waitFor(async () => (await s.js("return document.querySelector('nav[aria-label=Main]').dataset.collapsed;")) === "true", "collapsed sidebar");
  });

  // Register projects the way the app would (the native folder picker cannot be automated):
  // insert rows into the isolated database, then restart the app.
  await s.quit();
  session = null;
  const { DatabaseSync } = await import("node:sqlite");
  const db = new DatabaseSync(dbPath);
  const insert = db.prepare("INSERT INTO projects (path, display_name, video_title) VALUES (?, ?, ?)");
  insert.run(join(videos, "alpha"), "alpha", "Alpha video");
  insert.run(join(videos, "beta"), "beta", "Beta video");
  insert.run(join(videos, "gone"), "gone", null); // folder does not exist
  db.prepare("INSERT INTO scan_roots (path) VALUES (?)").run(videos);
  db.close();

  session = await Session.start();
  const s2 = session;

  await test("preferences persist across restarts (from SQLite)", async () => {
    await s2.waitFor(async () => !(await s2.js("return document.documentElement.classList.contains('dark');")), "light theme kept");
    await s2.waitFor(async () => (await s2.js("return document.querySelector('nav[aria-label=Main]').dataset.collapsed;")) === "true", "collapsed kept");
    await s2.click("button[aria-label='Expand sidebar']");
  });

  await test("dashboard counts come from the database and detect the missing folder", async () => {
    await s2.route("#/");
    await s2.waitFor(async () => /Registered projects\s*3/.test(await bodyText(s2)), "3 registered");
    const t = await bodyText(s2);
    if (!/Active\s*3/.test(t)) throw new Error("active count wrong: " + t);
    if (!/Need attention\s*1/.test(t)) throw new Error("missing count wrong: " + t);
    if (!/Not tracked yet/.test(t)) throw new Error("production must be shown as not tracked");
  });

  await test("projects page: search, open detail, rename display name only", async () => {
    await s2.route("#/projects");
    await s2.type("input[type=search]", "beta");
    await s2.waitFor(async () => !/alpha/.test(await bodyText(s2)), "search filter");
    await s2.click("a[aria-label=beta]");
    await s2.waitText("h1", /^beta$/);
    await s2.click("button[aria-label='Rename display name']");
    await s2.type("input[aria-label='Display name']", "Beta renamed", { clear: true }); //  = Enter
    await s2.waitText("h1", /^Beta renamed$/);
    if (!existsSync(join(videos, "beta", "video.json"))) throw new Error("project folder changed");
  });

  await test("archive is reversible and leaves production status alone", async () => {
    await s2.click(byText("button", "Archive"));
    await s2.waitFor(async () => /Archived/.test(await bodyText(s2)), "archived badge");
    if (!/Not started/.test(await bodyText(s2))) throw new Error("production status changed");
    await s2.click(byText("button", "Restore"));
    await s2.waitFor(async () => /Shown in active lists/.test(await bodyText(s2)), "restored");
  });

  await test("providers: a key is checked for free, kept only in the key store, and never shown again", async () => {
    await s2.route("#/settings/providers");
    await s2.waitText("h1", /^Provider keys$/);
    await s2.waitFor(async () => /Explainroo also has its own ElevenLabs key/.test(await bodyText(s2)), "catalogue with Explainroo's own key", 15000);
    if (!/explainroo connect openrouter/.test(await bodyText(s2))) throw new Error("other services are not sent to the terminal");
    await s2.click(`${elevenCard}//button[normalize-space()='Add key']`);
    await s2.type("input[type='password']", KEYS.bad);
    await s2.click(byText("button", "Check and save"));
    await s2.waitFor(async () => /refused the key/.test(await bodyText(s2)), "refusal", 15000);
    if ((await s2.js("return document.querySelector(\"input[type='password']\").value;")) !== "") throw new Error("a refused key stays in the form");
    await s2.type("input[type='password']", KEYS.good);
    await s2.click(byText("button", "Check and save"));
    await s2.waitFor(async () => /Saved and checked/.test(await bodyText(s2)), "saved and checked", 15000);
    const html = await s2.js("return document.documentElement.outerHTML;");
    for (const k of Object.values(KEYS)) if (html.includes(k)) throw new Error("a key is in the page");
    await shot("providers-saved");
  });

  await test("runner: live output streams into the console and the run succeeds", async () => {
    await s2.route("#/projects/1");
    await s2.waitText("h1", /^alpha$/);
    await s2.click(byText("button", "Output test"));
    await s2.waitFor(async () => /step 5\/30: working/.test(await bodyText(s2)), "streamed lines while running");
    const mid = await bodyText(s2);
    if (!/Running/.test(mid)) throw new Error("status should be Running while output streams");
    if (!/1 run active/.test(mid)) throw new Error("sidebar should show the active run");
    await s2.waitFor(async () => /Succeeded/.test(await bodyText(s2)) && /Finished in/.test(await bodyText(s2)), "success", 15000);
    if (!/note 6: this line is on standard error/.test(await bodyText(s2))) throw new Error("stderr line missing");
  });

  await test("runner: one run per project, the UI stays usable, cancel stops the whole process tree", async () => {
    await s2.click(byText("button", "Long task"));
    await s2.waitFor(async () => /started helper process \d+/.test(await bodyText(s2)), "helper started");
    await s2.waitFor(async () => selftestPids().length >= 2, "main task and helper running");
    const disabled = await s2.js(
      "return [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Output test')?.disabled;",
    );
    if (disabled !== true) throw new Error("a second task must be blocked while one runs");
    // Navigate away and back while the process runs: the app must stay responsive.
    await s2.route("#/");
    await s2.waitText("h1", /^Dashboard$/);
    if (!/1 run active/.test(await bodyText(s2))) throw new Error("indicator missing on dashboard");
    await s2.route("#/projects/1");
    await s2.waitFor(async () => /tick \d+/.test(await bodyText(s2)), "console reattached with live ticks");
    await s2.click(byText("button", "Cancel"));
    await s2.waitFor(async () => /Cancelled after/.test(await bodyText(s2)), "cancelled", 15000);
    await s2.waitFor(async () => selftestPids().length === 0, "no helper process left", 5000);
  });

  await test("runner: a task that ignores interrupt is stopped by escalation", async () => {
    await s2.click(byText("button", "Stubborn task"));
    await s2.waitFor(async () => /ignoring interrupt signals/.test(await bodyText(s2)), "stubborn started");
    await s2.click(byText("button", "Cancel"));
    await s2.waitFor(async () => /Cancelled after/.test(await bodyText(s2)), "escalated cancel", 20000);
    if (!/SIGTERM/.test(await bodyText(s2))) throw new Error("expected escalation to SIGTERM in the console");
    await s2.waitFor(async () => selftestPids().length === 0, "no helper process left", 5000);
  });

  await test("stages: preflight blocks until Node is confirmed and the version acknowledged; Estimate runs and is verified", async () => {
    await s2.route("#/projects/1");
    await s2.waitText("h1", /^alpha$/);
    await s2.click(`//li[@aria-label='Estimate']//button[normalize-space()='Prepare']`);
    await s2.waitFor(async () => /Confirm which Node\.js Studio should use/.test(await bodyText(s2)), "node blocker");
    if (!/Explainroo 9\.9\.9-e2e is installed, but Studio was tested with 0\.5\.0/.test(await bodyText(s2))) throw new Error("expected a version blocker");
    const disabled = await s2.js("return [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Run Estimate')?.disabled;");
    if (disabled !== true) throw new Error("Run must be disabled while blocked");
    // Fix both: confirm Node in Diagnostics, acknowledge the version from the readiness panel.
    await s2.route("#/diagnostics");
    await s2.click(`//li[@aria-label='Node.js']//button[normalize-space()='Confirm']`);
    await s2.waitFor(async () => /Chosen in Studio/.test(await s2.text("li[aria-label='Node.js']")), "node confirmed");
    await s2.route("#/projects/1");
    await s2.click(`//li[@aria-label='Estimate']//button[normalize-space()='Prepare']`);
    await s2.click(byText("button", "Acknowledge"));
    await s2.waitFor(async () => /Ready/.test(await s2.text("[aria-label='Estimate readiness']")), "ready after fixes");
    await s2.click(byText("button", "Run Estimate"));
    await s2.waitFor(async () => /About 1:36 long \(an estimate\)/.test(await bodyText(s2)), "verified estimate", 20000);
    const t = await bodyText(s2);
    if (!/✓ estimate: 95\.5 s/.test(t)) throw new Error("verification check not shown");
    if (!/Succeeded/.test(t)) throw new Error("run should be Succeeded");
    if (!/How Studio verified this run/i.test(t)) throw new Error("verification panel missing");
  });

  await test("voice: runs with live progress, is verified per scene, and moves the project to In progress", async () => {
    await s2.route("#/projects/1");
    await s2.waitText("h1", /^alpha$/);
    await s2.waitFor(async () => /No paid speech or images recorded/.test(await bodyText(s2)), "spend line");
    await s2.click(`//li[@aria-label='Voice']//button[normalize-space()='Prepare']`);
    await s2.waitFor(async () => /Ready/.test(await s2.text("[aria-label='Voice readiness']")), "voice ready");
    await s2.click(byText("button", "Run Voice"));
    await s2.waitFor(async () => /Narration ready for 2 scenes/.test(await bodyText(s2)), "voice verified", 20000);
    const t = await bodyText(s2);
    if (!/voice scene 2\/2 end: made/.test(t)) throw new Error("progress lines missing");
    if (!existsSync(join(videos, "alpha", "build", "voice", "end.wav"))) throw new Error("narration not written");
    await s2.route("#/projects");
    await s2.waitFor(async () => /Production: In progress/.test(await s2.text("a[aria-label=alpha]")), "production status");
  });

  await test("check: a clean result passes; findings mean Review required and later stages need an explicit decision", async () => {
    await s2.route("#/projects/1");
    await s2.waitText("h1", /^alpha$/);
    await s2.click(`//li[@aria-label='Check']//button[normalize-space()='Prepare']`);
    await s2.waitFor(async () => /Ready/.test(await s2.text("[aria-label='Check readiness']")), "check ready");
    await s2.click(byText("button", "Run Check"));
    await s2.waitFor(async () => /No problems found in 2 scenes/.test(await bodyText(s2)), "clean check", 20000);
    if (!/JSON mode: Explainroo prints no progress/.test(await bodyText(s2))) throw new Error("JSON-mode note missing");
    // Break the scenes on purpose and check again.
    writeFileSync(join(videos, "alpha", "scenes.js"), "// OVERFLOW\n");
    // The panel is still open from the first run (Prepare toggles it): re-check instead.
    await s2.click(`//div[@aria-label='Check readiness']//button[normalize-space()='Re-check']`);
    await s2.waitFor(async () => /Ready/.test(await s2.text("[aria-label='Check readiness']")), "check ready again");
    await s2.click(byText("button", "Run Check"));
    await s2.waitFor(async () => /1 error\(s\) and 0 other finding\(s\) need your review/.test(await bodyText(s2)), "findings", 20000);
    const findings = await s2.text("[aria-label='Findings']");
    if (!/end @ 0\.25s/.test(findings) || !/text runs off the frame/.test(findings)) throw new Error("findings panel: " + findings);
    await s2.click(`//li[@aria-label='Contact sheet']//button[normalize-space()='Prepare']`);
    await s2.waitFor(async () => /needs review: 1 error/.test(await s2.text("[aria-label='Contact sheet readiness']")), "decision required");
    await s2.click(`//li[@aria-label='Contact sheet']//button[normalize-space()='Prepare']`); // close the panel again
    await s2.route("#/projects");
    await s2.waitFor(async () => /Production: Review required/.test(await s2.text("a[aria-label=alpha]")), "review required status");
  });

  await test("frames: contact sheet (after an explicit decision about Check findings) and stills are verified and previewed", async () => {
    await s2.route("#/projects/1");
    await s2.waitText("h1", /^alpha$/);
    await s2.waitFor(async () => /No paid speech|Recorded spend:/.test(await bodyText(s2)), "page loaded");
    await s2.click(`//li[@aria-label='Contact sheet']//button[normalize-space()='Prepare']`);
    await s2.waitFor(async () => /needs review/.test(await s2.text("[aria-label='Contact sheet readiness']")), "findings decision shown");
    const blocked = await s2.js("return [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Run Contact sheet')?.disabled;");
    if (blocked !== true) throw new Error("Run must wait for the decision");
    await s2.click(`//div[@aria-label='Contact sheet readiness']//label[contains(., 'needs review')]/input`);
    await s2.click(byText("button", "Run Contact sheet"));
    await s2.waitFor(async () => /Contact sheet written: out\/sheet\.jpg/.test(await bodyText(s2)), "sheet verified", 20000);
    if (!/You chose to continue although/.test(await bodyText(s2))) throw new Error("decision not recorded in the run log");
    await s2.click(`//li[@aria-label='Contact sheet']//button[normalize-space()='Prepare']`); // close
    await s2.click(`//li[@aria-label='Stills']//button[normalize-space()='Prepare']`);
    await s2.click(`//div[@aria-label='Stills readiness']//label[contains(., 'needs review')]/input`);
    await s2.click(byText("button", "Run Stills"));
    await s2.waitFor(async () => /2 still\(s\) written to out\/stills/.test(await bodyText(s2)), "stills verified", 20000);
    await s2.click(`//li[@aria-label='Stills']//button[normalize-space()='Images']`);
    await s2.waitFor(
      async () => (await s2.js("return [...document.querySelectorAll('[aria-label=\"Still images\"] img')].filter(i => i.naturalWidth > 0).length;")) === 2,
      "two stills rendered",
    );
    await s2.click(`//button[@aria-label='Show end']`);
    await s2.waitFor(async () => /out\/stills\/end@end\.png/.test(await bodyText(s2)), "full view");
    await s2.click(`//div[@role='dialog']//button[normalize-space()='Close' and not(@aria-label)]`);
  });

  await test("render and verify: hash-verified against history, Completed status, and the embedded player plays it", async () => {
    await s2.route("#/projects/1");
    await s2.waitText("h1", /^alpha$/);
    await s2.waitFor(async () => /No paid speech|Recorded spend:/.test(await bodyText(s2)), "page loaded");
    for (const [stage, button, result] of [["Render", "Run Render", /Video rendered and verified: out\/video\.mp4/], ["Verify", "Run Verify", /Video verified\./]]) {
      await s2.click(`//li[@aria-label='${stage}']//button[normalize-space()='Prepare']`);
      await s2.click(`//div[@aria-label='${stage} readiness']//label[contains(., 'needs review')]/input`);
      await s2.click(byText("button", button));
      await s2.waitFor(async () => result.test(await s2.text(`li[aria-label='${stage}']`)), `${stage} verified`, 20000);
      await s2.click(`//li[@aria-label='${stage}']//button[normalize-space()='Prepare']`); // close
      if (stage === "Render") {
        if (!/history\s*recorded as a full render with this file's hash/.test(await bodyText(s2))) throw new Error("history check not shown");
      }
    }
    await s2.click(`//li[@aria-label='Render']//button[normalize-space()='Video']`);
    await s2.waitFor(async () => (await s2.js("const v = document.querySelector('[aria-label=\"Rendered video\"] video'); return v ? v.readyState : -1;")) >= 1, "player loaded metadata", 15000);
    const w = await s2.js("return document.querySelector('[aria-label=\"Rendered video\"] video').videoWidth;");
    if (w !== 64) throw new Error("unexpected video width " + w);
    const src = await s2.js("return document.querySelector('[aria-label=\"Rendered video\"] video').src;");
    if (!/^http:\/\/127\.0\.0\.1:\d+\/media\/[0-9a-f]{32}$/.test(src)) throw new Error("player source is not the loopback media URL: " + src);
    await s2.route("#/projects");
    await s2.waitFor(async () => /Production: Completed/.test(await s2.text("a[aria-label=alpha]")), "Completed status");
  });

  await test("new project: created with explainroo init in a new folder, registered and opened", async () => {
    await s2.route("#/projects");
    await s2.click(byText("button", "New project"));
    await s2.type("#np-title", "Made In Studio");
    await s2.waitFor(async () => (await s2.js("return document.querySelector('#np-folder').value")) === "made-in-studio", "folder suggestion");
    await s2.waitFor(async () => /Will create .*made-in-studio/.test(await bodyText(s2)), "path preview");
    await s2.click(`//div[@role='dialog']//button[normalize-space()='Create project']`);
    await s2.waitText("h1", /^made-in-studio$/, 15000);
    const vj = JSON.parse(readFileSync(join(videos, "made-in-studio", "video.json"), "utf8"));
    if (vj.title !== "Made In Studio") throw new Error("init got the wrong title: " + vj.title);
    // Creating the same folder again is refused; nothing is overwritten.
    await s2.route("#/projects");
    await s2.click(byText("button", "New project"));
    await s2.type("#np-title", "Made In Studio");
    await s2.waitFor(async () => /Will create .*made-in-studio/.test(await bodyText(s2)), "path preview again");
    await s2.click(`//div[@role='dialog']//button[normalize-space()='Create project']`);
    await s2.waitFor(async () => /already exists/.test(await bodyText(s2)), "refusal");
    await s2.click(`//div[@role='dialog']//button[normalize-space()='Cancel']`);
  });

  await test("recently opened lists the project that was opened", async () => {
    await s2.route("#/");
    await s2.waitFor(async () => /Recently opened[\s\S]*Beta renamed/.test(await bodyText(s2)), "recent list");
  });

  // ----- automatic mode -----
  let cur = s2;
  const panel = () => cur.text("section[aria-label='Automatic run']");
  const startAutomatic = async (stages) => {
    await cur.click(`//section[@aria-label='Automatic run']//button[starts-with(normalize-space(), 'Set up')]`);
    for (const st of stages) await cur.click(`//section[@aria-label='Automatic run']//label[normalize-space()='${st}']/input`);
    await cur.click(`//section[@aria-label='Automatic run']//button[normalize-space()='Check readiness']`);
    await cur.waitFor(async () => /Ready/.test(await panel()), "automatic run ready");
    await cur.click(byText("button", "Start automatic run"));
  };

  await test("automatic: findings pause it; after a fix and a new Check it runs to a verified video", async () => {
    await cur.route("#/projects/1");
    await cur.waitText("h1", /^alpha$/);
    await startAutomatic(["Check", "Contact sheet", "Render", "Verify"]);
    await cur.waitFor(async () => /Waiting for your decision/.test(await panel()), "paused on findings", 20000);
    if (/Succeeded/.test(await panel())) throw new Error("nothing may run past findings");
    writeFileSync(join(videos, "alpha", "scenes.js"), "// fixed\n");
    await cur.click(byText("button", "Run Check again"));
    await cur.waitFor(async () => /Completed/.test(await panel()), "automatic run completed", 60000);
    if ((await panel()).split("Succeeded").length !== 5) throw new Error("expected four succeeded stages: " + (await panel()));
    await cur.route("#/projects");
    await cur.waitFor(async () => /Production: Completed/.test(await cur.text("a[aria-label=alpha]")), "Completed status");
  });

  await test("automatic: a failure halts it, later stages do not run, and guided runs wait until it is ended", async () => {
    writeFileSync(join(videos, "alpha", "FAIL_SHEET"), "");
    await cur.route("#/projects/1");
    await cur.waitText("h1", /^alpha$/);
    await startAutomatic(["Contact sheet", "Stills"]);
    await cur.waitFor(async () => /Stopped by a problem/.test(await panel()), "halted", 20000);
    if (!/Stills\s*Waiting/.test(await panel())) throw new Error("Stills must not run: " + (await panel()));
    if (/Continue anyway/.test(await panel())) throw new Error("a failure must not be skippable");
    await cur.click(`//li[@aria-label='Estimate']//button[normalize-space()='Prepare']`);
    await cur.waitFor(async () => /An automatic run is open/.test(await cur.text("[aria-label='Estimate readiness']")), "guided run blocked");
    rmSync(join(videos, "alpha", "FAIL_SHEET"));
    await cur.click(byText("button", "Retry Contact sheet"));
    await cur.waitFor(async () => /Completed/.test(await panel()), "completed after retry", 30000);
  });

  await test("automatic: a paused run is closed by a restart, never resumed", async () => {
    writeFileSync(join(videos, "alpha", "scenes.js"), "// OVERFLOW\n");
    await cur.route("#/projects");
    await cur.route("#/projects/1");
    await cur.waitText("h1", /^alpha$/);
    await startAutomatic(["Check", "Stills"]);
    await cur.waitFor(async () => /Waiting for your decision/.test(await panel()), "paused", 20000);
    await cur.quit();
    session = cur = await Session.start();
    await cur.route("#/projects/1");
    await cur.waitText("h1", /^alpha$/);
    await cur.waitFor(async () => /Studio was closed before this run ended/.test(await panel()), "closed by restart");
    if (/Continue anyway|Run Check again/.test(await panel())) throw new Error("must not be resumable");
  });

  // ----- file workspace -----
  const scriptPath = join(videos, "alpha", "script.md");
  const editorText = () => cur.js("return document.querySelector('.cm-content')?.textContent ?? '';");
  await test("files: edit and save script.md; the previous version is backed up", async () => {
    await cur.route("#/projects/1");
    await cur.waitText("h1", /^alpha$/);
    await cur.click(byText("button", "Files"));
    await cur.waitText("h1", /^Files$/);
    await cur.waitFor(async () => /script\.md/.test(await cur.text("nav[aria-label='Project files']")), "file list");
    const before = readFileSync(scriptPath, "utf8");
    await cur.waitFor(async () => (await editorText()).includes(before.split("\n")[0]), "script.md in the editor");
    await cur.type(".cm-content", "Edited in Studio ");
    await cur.waitFor(async () => /Unsaved changes/.test(await bodyText(cur)), "unsaved indicator");
    await cur.click(`//section[@aria-label='Editor']//button[normalize-space()='Save']`);
    await cur.waitFor(async () => readFileSync(scriptPath, "utf8").includes("Edited in Studio"), "file saved on disk");
    const root = join(xdg.XDG_DATA_HOME, "com.yan.explainroostudio/backups/files/1");
    const copies = readdirSync(root).map((d) => join(root, d, "script.md")).filter(existsSync);
    if (copies.length !== 1 || readFileSync(copies[0], "utf8") !== before) throw new Error("expected one backup holding the previous text");
    await cur.click(byText("button", "Backups"));
    await cur.waitFor(async () => /before a save/.test(await bodyText(cur)), "backup listed");
  });

  await test("files: an outside change reloads a clean file and blocks saving over unsaved edits", async () => {
    writeFileSync(scriptPath, "# Changed in another editor\n");
    await cur.waitFor(async () => (await editorText()).includes("Changed in another editor"), "clean file reloaded", 10000);
    await cur.type(".cm-content", "mine ");
    writeFileSync(scriptPath, "# Changed again outside\n");
    await cur.waitFor(async () => /changed outside Studio/.test(await cur.text("[role='alert']")), "conflict shown", 10000);
    if (readFileSync(scriptPath, "utf8") !== "# Changed again outside\n") throw new Error("the outside change was overwritten");
    await cur.click(byText("button", "Load their version"));
    await cur.click(`//div[@role='dialog']//button[normalize-space()='Discard changes']`);
    await cur.waitFor(async () => (await editorText()).includes("Changed again outside"), "their version loaded");
    if (/mine/.test(await editorText())) throw new Error("discarded text is still shown");
  });

  // ----- asset browser (read-only) -----
  const alpha = join(videos, "alpha");
  const treeHash = (dir) => {
    const h = createHash("sha256");
    const walk = (d) => {
      for (const n of readdirSync(d).sort()) {
        const p = join(d, n);
        const st = statSync(p);
        h.update(p.slice(dir.length) + "|");
        if (st.isDirectory()) walk(p);
        else h.update(readFileSync(p));
      }
    };
    walk(dir);
    return h.digest("hex");
  };
  const tile = (label) => `button[aria-label='${label}']`;
  const panelText = () => cur.text("aside[aria-label='Asset details']");
  let assetsBefore;
  await test("assets: states, lazy thumbnails cached in Studio's folder, filters", async () => {
    const { execFileSync } = await import("node:child_process");
    mkdirSync(join(alpha, "assets/brand"), { recursive: true });
    const ff = (args) => execFileSync("ffmpeg", ["-v", "error", "-y", ...args]);
    ff(["-f", "lavfi", "-i", "color=c=gray:s=1600x900", "-vf", "noise=alls=90:allf=t", "-frames:v", "1", join(alpha, "assets/brand/logo.png")]);
    ff(["-f", "lavfi", "-i", "sine=d=1.5", join(alpha, "assets/tone.wav")]);
    writeFileSync(join(alpha, "assets/clip.mp4"), readFileSync(fixtureMp4));
    writeFileSync(join(alpha, "assets/spare.png"), Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64"));
    writeFileSync(join(alpha, "scenes.js"), "export default {\n  a(s) { s.image('assets/brand/logo.png'); s.clip('clip.mp4'); s.sound('assets/tone.wav'); s.image('assets/missing.png'); },\n};\n");
    assetsBefore = treeHash(alpha);
    await cur.route("#/projects/1");
    await cur.waitText("h1", /^alpha$/);
    await cur.click(byText("button", "Assets"));
    await cur.waitText("h1", /^Assets$/);
    for (const label of ["assets/brand/logo.png, Referenced", "assets/clip.mp4, Referenced", "assets/tone.wav, Referenced", "assets/spare.png, No reference found", "assets/missing.png, Missing"]) {
      await cur.find(tile(label));
    }
    await cur.waitFor(async () => /1 file is named in the project but not found/.test(await cur.text("[role='alert']")), "missing banner");
    const thumbSrc = (label) => cur.js(`return document.querySelector("button[aria-label='${label}'] img")?.src ?? "";`);
    await cur.waitFor(async () => (await thumbSrc("assets/brand/logo.png, Referenced")).startsWith("data:image/jpeg"), "image thumbnail", 15000);
    await cur.waitFor(async () => (await thumbSrc("assets/clip.mp4, Referenced")).startsWith("data:image/jpeg"), "video thumbnail", 15000);
    const cached = readdirSync(join(xdg.XDG_DATA_HOME, "com.yan.explainroostudio/cache/thumbnails"));
    if (cached.length !== 2) throw new Error("expected two cached thumbnails, got " + cached.join(","));
    await cur.waitFor(async () => /1600×900/.test(await cur.text(tile("assets/brand/logo.png, Referenced"))), "image dimensions");
    await cur.waitFor(async () => /0:02/.test(await cur.text(tile("assets/tone.wav, Referenced"))), "audio duration");
    await cur.click(`//div[@role='radiogroup']//button[starts-with(normalize-space(), 'Audio')]`);
    await cur.waitFor(async () => (await cur.js("return document.querySelectorAll('ul[aria-label=Assets] > li').length")) === 1, "audio filter");
    await cur.click(`//div[@role='radiogroup']//button[starts-with(normalize-space(), 'All')]`);
    await cur.waitFor(async () => (await cur.js("return document.querySelectorAll('ul[aria-label=Assets] > li').length")) === 5, "all again");
  });

  await test("assets: image, audio and video preview through the loopback server", async () => {
    await cur.click(tile("assets/brand/logo.png, Referenced"));
    await cur.waitFor(async () => (await cur.js("return document.querySelector('aside img')?.naturalWidth ?? 0")) === 1600, "full image", 10000);
    await cur.waitFor(async () => /PNG/.test(await panelText()) && /scenes\.js:2/.test(await panelText()), "image details");
    await shot("assets-image-selected");
    await cur.click(tile("assets/tone.wav, Referenced"));
    await cur.waitFor(async () => {
      const d = await cur.js("const a = document.querySelector('aside audio'); return a && a.readyState >= 1 ? a.duration : 0;");
      return Math.abs(d - 1.5) < 0.2;
    }, "audio loads in the player", 15000);
    await cur.click(tile("assets/clip.mp4, Referenced"));
    await cur.waitFor(async () => (await cur.js("const v = document.querySelector('aside video'); return v && v.readyState >= 1 ? v.videoWidth : 0;")) === 64, "video loads in the player", 15000);
    await cur.click(tile("assets/missing.png, Missing"));
    await cur.waitFor(async () => /there is no file at assets\/missing\.png/.test(await panelText()), "missing explained");
    if (/\bOpen\b/.test(await panelText())) throw new Error("a missing file must not offer Open");
    await shot("assets-missing-selected");
  });

  await test("assets: outside changes appear by themselves; the project is never modified", async () => {
    if (treeHash(alpha) !== assetsBefore) throw new Error("browsing changed the project folder");
    writeFileSync(join(alpha, "assets/new.png"), readFileSync(join(alpha, "assets/spare.png")));
    await cur.find(tile("assets/new.png, No reference found"), 10000);
    writeFileSync(join(alpha, "scenes.js"), readFileSync(join(alpha, "scenes.js"), "utf8").replace("s.image('assets/missing.png');", "s.image('new.png');"));
    await cur.find(tile("assets/new.png, Referenced"), 10000);
    await cur.waitFor(async () => !(await bodyText(cur)).includes("not found on disk"), "missing banner gone");
    const after = treeHash(alpha);
    rmSync(join(alpha, "assets/new.png"));
    writeFileSync(join(alpha, "scenes.js"), readFileSync(join(alpha, "scenes.js"), "utf8").replace("s.image('new.png');", "s.image('assets/missing.png');"));
    if (treeHash(alpha) !== assetsBefore) throw new Error("project differs from what the test itself wrote");
    if (after === assetsBefore) throw new Error("sanity: the outside change should have changed the tree");
  });

  // ---------- Content Security Policy (policy in tauri.conf.json, rules in services/csp.rs) ----------
  const violations = () => cur.js("return (window.__STUDIO_CSP_VIOLATIONS__ || []).slice();");

  await test("csp: the policy is active and normal use (IPC, editor, previews) caused no refusals", async () => {
    // Tauri only puts a nonce on the carrier <style> when it serves index.html with a policy.
    const nonce = await cur.js("return document.getElementById('csp-nonce')?.nonce || '';");
    if (!/^\d+$/.test(nonce)) throw new Error(`no policy nonce on the carrier style: ${JSON.stringify(nonce)}`);
    // CodeMirror's style sheet carries that nonce and applies (its base theme makes the editor a flex box).
    await cur.route("#/projects/1/files");
    await cur.waitText("h1", /^Files$/);
    await cur.find(".cm-editor", 10000);
    const display = await cur.js("return getComputedStyle(document.querySelector('.cm-editor')).display;");
    if (display !== "flex") throw new Error(`CodeMirror styles were not applied (display: ${display})`);
    const styled = await cur.js(
      "return [...document.querySelectorAll('style')].filter(s => s.id !== 'csp-nonce' && s.textContent.includes('.cm-')).map(s => s.nonce);",
    );
    if (!styled.length || styled.some((n) => n !== nonce)) throw new Error(`editor style sheets without the nonce: ${JSON.stringify(styled)}`);
    // Everything this session did so far (IPC on every page, previews from the media server, the
    // editor) ran under the policy; a single refusal means a missing exception.
    const seen = await violations();
    if (seen.length) throw new Error("unexpected refusals: " + JSON.stringify(seen));
  });

  await test("csp: unauthorized origins, inline script, eval, plugins, frames, base and forms are refused", async () => {
    // A real media-server URL: allowed for <video>, but fetch() must still be refused.
    await cur.route("#/projects/1/assets");
    await cur.click(tile("assets/clip.mp4, Referenced"));
    await cur.waitFor(async () => (await cur.js("return document.querySelector('aside video')?.readyState ?? 0;")) >= 1, "video plays from the media server", 15000);
    const media = await cur.js("return document.querySelector('aside video').src;");
    const result = await cur.js(`
      const out = {};
      const s = document.createElement('script');
      s.textContent = 'window.__inlineRan = true';
      document.head.append(s);
      out.inline = window.__inlineRan === true;
      try { eval('1 + 1'); out.eval = 'ran'; } catch (e) { out.eval = e.name; }
      try { new Function('return 1')(); out.fn = 'ran'; } catch (e) { out.fn = e.name; }
      try { setTimeout('window.__timerRan = true', 0); } catch (e) {}
      const st = document.createElement('style');
      st.textContent = 'body { outline: 7px solid red; }';
      document.head.append(st);
      out.style = getComputedStyle(document.body).outlineWidth;
      const add = (html) => { const d = document.createElement('div'); d.innerHTML = html; document.body.append(d); };
      add('<img src="http://127.0.0.1:9/other-port.png"><img src="https://example.com/x.png">');
      add('<video src="https://example.com/x.mp4"></video><object data="https://example.com/x.swf"></object>');
      add('<iframe src="https://example.com/"></iframe>');
      const f = document.createElement('form'); f.action = 'https://example.com/post'; f.method = 'post'; document.body.append(f);
      try { f.requestSubmit(); } catch (e) {}
      const b = document.createElement('base'); b.href = 'https://example.com/'; document.head.append(b);
      try { new Worker('data:text/javascript,1'); out.worker = 'ran'; } catch (e) { out.worker = e.name; }
      return out;
    `);
    // fetch() may reach only Tauri IPC: not other sites, and not the media server either.
    // (WebDriver waits for a returned promise.)
    const fetches = await cur.js(
      `const tryFetch = (u) => fetch(u).then(() => 'allowed', (e) => e.name);
       return Promise.all([tryFetch('https://example.com/'), tryFetch(arguments[0])]);`,
      media.startsWith("http://127.0.0.1:") ? media : "http://127.0.0.1:9/",
    );
    if (!media.startsWith("http://127.0.0.1:")) console.log("       (no media URL on screen; fetched another loopback port instead)");
    await sleep(800);
    const timerRan = await cur.js("return window.__timerRan === true;");
    if (result.inline) throw new Error("an inline script ran");
    if (result.eval === "ran" || result.fn === "ran" || timerRan) throw new Error(`string evaluation ran: ${JSON.stringify(result)}`);
    if (result.style === "7px") throw new Error("a style element without the nonce applied");
    if (fetches.some((r) => r === "allowed")) throw new Error(`fetch reached a non-IPC origin: ${JSON.stringify(fetches)}`);
    const seen = await violations();
    // WebKit reports the specific form (style-src-elem, script-src-elem) of the directive that applied.
    const by = (d) => seen.filter((v) => v.directive === d || v.directive.startsWith(d + "-"));
    const want = {
      "script-src": "inline script / eval",
      "style-src": "inline style",
      "img-src": "other origins",
      "media-src": "other origins",
      "object-src": "plugins",
      "frame-src": "frames",
      "connect-src": "fetch",
      "worker-src": "workers",
      "form-action": "form posts",
      "base-uri": "base element",
    };
    const missingRefusals = Object.keys(want).filter((d) => !by(d).length);
    if (missingRefusals.length) throw new Error("no refusal recorded for " + missingRefusals.join(", ") + "; seen: " + JSON.stringify(seen));
    const imgs = by("img-src").map((v) => v.blocked).join(" ");
    if (!by("connect-src").some((v) => v.blocked.startsWith(new URL(media).origin))) throw new Error("fetch to the media server was not refused by connect-src");
    if (!imgs.includes("127.0.0.1:9") || !imgs.includes("example.com")) throw new Error("img-src refusals: " + imgs);
    console.log(`       refused: ${[...new Set(seen.map((v) => v.directive))].join(", ")}; eval: ${result.eval}; worker: ${result.worker}`);
  });

  await test("csp: the window cannot navigate away from the app or open new windows", async () => {
    const before = await cur.js("return location.href;");
    const opened = await cur.js("const w = window.open('https://example.com/'); return w === null ? 'null' : 'window';");
    await cur.js("setTimeout(() => { location.href = 'https://example.com/'; }, 0); return true;");
    await sleep(1500);
    const handles = await wd("GET", cur.p("/window/handles"));
    if (handles.length !== 1) throw new Error(`a new window opened (${handles.length} windows, window.open gave ${opened})`);
    const now = await cur.js("return location.href;");
    if (new URL(now).origin !== new URL(before).origin) throw new Error(`navigated away to ${now}`);
    await cur.route("#/");
    await cur.waitText("h1", /^Dashboard$/);
  });

  await test("providers: replacing keeps the old key until the new one passes; untested saves are marked; removing asks first", async () => {
    await cur.route("#/settings/providers");
    await cur.waitText("h1", /^Provider keys$/);
    await cur.waitFor(async () => /Saved and checked/.test(await bodyText(cur)), "the key saved earlier is still there (restarts included)", 15000);
    await cur.click(`${elevenCard}//button[normalize-space()='Replace key']`);
    await cur.type("input[type='password']", KEYS.bad);
    await cur.click(byText("button", "Check and save"));
    await cur.waitFor(async () => /refused the key/.test(await bodyText(cur)), "refusal", 15000);
    await cur.click(byText("button", "Cancel"));
    await cur.waitFor(async () => /Saved and checked/.test(await bodyText(cur)), "old key kept after a refused replacement");
    await cur.click(`${elevenCard}//button[normalize-space()='Replace key']`);
    await cur.type("input[type='password']", KEYS.offline);
    await cur.click(byText("button", "Check and save"));
    await cur.waitFor(async () => /could not be reached/.test(await bodyText(cur)), "unreachable", 15000);
    await cur.click(byText("button", "Save without checking"));
    await cur.waitFor(async () => /Saved, not checked/.test(await bodyText(cur)), "saved untested", 15000);
    await cur.click(`${elevenCard}//button[normalize-space()='Check now']`);
    await cur.waitFor(async () => /could not be reached: .*not changed/.test(await bodyText(cur)), "check now keeps the key", 15000);
    await cur.click(`${elevenCard}//button[normalize-space()='Remove']`);
    await cur.find(byText("h2", "Remove the ElevenLabs key?"));
    await cur.click(byText("button", "Remove key"));
    await cur.waitFor(async () => !/Saved/.test(await cur.text(elevenCard)), "removed", 15000);
  });

  await test("f.2: a paid ElevenLabs run needs a Studio key, isolation and the per-run confirmation; it gets exactly that key and nothing shows it", async () => {
    const call = (cmd, args = {}) =>
      cur.js("return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1]).then((ok) => ({ ok }), (err) => ({ err: String(err) }));", cmd, args);
    const projects = (await call("list_projects")).ok;
    const beta = projects.find((p) => p.path.endsWith("/beta"));
    if (!beta) throw new Error("beta project not found");
    writeFileSync(join(videos, "beta/video.json"), JSON.stringify({ title: "Beta video", voice: { provider: "elevenlabs", id: "r1" } }));
    await call("set_setting", { key: "allow_paid_voice", value: "true" });
    const pre = async () => (await call("preflight_stage", { projectId: beta.id, stage: "voice" })).ok;
    const codes = (items) => items.map((i) => i.code);

    // 1. No Studio key: blocked, even though Explainroo "has its own key" in its settings file.
    let r = await pre();
    if (JSON.stringify(codes(r.blockers)) !== JSON.stringify(["keyMissing"])) throw new Error("without a key: " + JSON.stringify(r.blockers));
    // 2. With a key: ready, but only with the per-run confirmation.
    const saved = await call("save_provider_key", { providerId: "elevenlabs", key: KEYS.good, saveUntested: false });
    if (saved.ok?.outcome !== "saved") throw new Error("could not save: " + JSON.stringify(saved));
    r = await pre();
    if (!r.ready || JSON.stringify(codes(r.confirmations)) !== JSON.stringify(["maySpend"])) throw new Error("with a key: " + JSON.stringify(r));
    const unconfirmed = await call("start_stage", { projectId: beta.id, stage: "voice" });
    if (!/Needs your confirmation/.test(unconfirmed.err ?? "")) throw new Error("ran without confirmation: " + JSON.stringify(unconfirmed));
    // 3. An Explainroo without the switch is refused, key or not (re-checked because src/env.js changed).
    writeFileSync(join(fakeExplainroo, "no-switch"), "");
    writeFileSync(join(fakeExplainroo, "src/env.js"), "// fake, changed\n");
    r = await pre();
    if (JSON.stringify(codes(r.blockers)) !== JSON.stringify(["isolationUnsupported"])) throw new Error("no switch: " + JSON.stringify(r.blockers));
    rmSync(join(fakeExplainroo, "no-switch"));
    writeFileSync(join(fakeExplainroo, "src/env.js"), "// fake, changed back\n");
    // 3b. An Explainroo that would retry a busy ElevenLabs answer is refused too.
    writeFileSync(join(fakeExplainroo, "retries"), "");
    writeFileSync(join(fakeExplainroo, "src/env.js"), "// fake, retries\n");
    r = await pre();
    if (JSON.stringify(codes(r.blockers)) !== JSON.stringify(["retriesUnsupported"])) throw new Error("retries: " + JSON.stringify(r.blockers));
    rmSync(join(fakeExplainroo, "retries"));
    writeFileSync(join(fakeExplainroo, "src/env.js"), "// fake, no retries\n");
    // 4. Confirmed: the run gets exactly ELEVENLABS_API_KEY with .env files off, and the key is redacted.
    const before = readFileSync(join(tmp, "env-log.jsonl"), "utf8").trim().split("\n").length;
    const run = await call("start_stage", { projectId: beta.id, stage: "voice", confirmed: ["maySpend"] });
    if (!run.ok) throw new Error("start: " + run.err);
    await cur.waitFor(async () => {
      const o = (await call("get_run_output", { runId: run.ok.id })).ok;
      return o && o.run.status !== "running";
    }, "paid voice run finished", 20000);
    const out = (await call("get_run_output", { runId: run.ok.id })).ok;
    const text = JSON.stringify(out);
    if (text.includes(KEYS.good)) throw new Error("the key reached the run output");
    if (!/buying speech with key \[redacted\]/.test(text)) throw new Error("expected the redacted debug line: " + text.slice(0, 400));
    if (!/Key passed to this run only: ELEVENLABS_API_KEY/.test(text) || !/EXPLAINROO_ENV_FILES=0/.test(text) || !/EXPLAINROO_ELEVENLABS_RETRIES=0/.test(text)) throw new Error("the run notes do not say what was passed");
    if (out.run.status !== "succeeded") throw new Error("paid voice run: " + out.run.status);
    const entry = readFileSync(join(tmp, "env-log.jsonl"), "utf8").trim().split("\n").slice(before).map((l) => JSON.parse(l)).find((e) => e.cmd === "voice");
    if (!entry || !entry.filesOff || !entry.noRetry || JSON.stringify(entry.withheld) !== JSON.stringify(["ELEVENLABS_API_KEY"])) throw new Error("paid run env: " + JSON.stringify(entry));
    // Back to a free voice and no key, as the suite found it.
    writeFileSync(join(videos, "beta/video.json"), JSON.stringify({ title: "Beta video", voice: "af_heart" }));
    await call("remove_provider_key", { providerId: "elevenlabs" });
    await call("set_setting", { key: "allow_paid_voice", value: "false" });
  });

  await test("providers: only key checks got a key (exactly one, isolated); no inherited credential reached any child; no key was written anywhere", async () => {
    const log = readFileSync(join(tmp, "env-log.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l));
    // Retry probes get a dummy value and Studio's local stand-in address, never a stored key.
    const probes = log.filter((e) => e.retryProbe);
    if (!probes.length) throw new Error("no retry probe ran");
    for (const p of probes) if (JSON.stringify(p.withheld.sort()) !== JSON.stringify(["ELEVENLABS_API_KEY", "EXPLAINROO_ELEVENLABS_URL"])) throw new Error("retry probe env: " + JSON.stringify(p));
    // Both switches reach every Explainroo process Studio starts, except the catalogue run that
    // reports whether Explainroo has its own key (no credential, offline).
    const catalogue = (e) => e.cmd === "services" && !e.config;
    const missing = log.filter((e) => !catalogue(e) && !(e.filesOff && e.noRetry));
    if (missing.length) throw new Error("processes without both switches: " + JSON.stringify(missing.map((e) => e.cmd)));
    const checks = log.filter((e) => e.cmd === "voices" && e.provider && !e.retryProbe);
    const paid = log.filter((e) => e.cmd === "voice" && e.project?.endsWith("/beta") && e.withheld.length);
    const others = log.filter((e) => !(e.cmd === "voices" && e.provider) && !paid.includes(e));
    for (const kind of ["doctor", "history", "init", "themes"]) if (!log.some((e) => e.cmd === kind)) throw new Error(kind + " runs missing from the log");
    if (paid.length !== 1 || JSON.stringify(paid[0].withheld) !== JSON.stringify(["ELEVENLABS_API_KEY"]) || !paid[0].filesOff) throw new Error("paid runs: " + JSON.stringify(paid));
    // Every stage run had .env files off (this Explainroo supports the switch).
    const stageCmds = ["voice", "check", "sheet", "still", "render", "verify"];
    const notOff = others.filter((o) => stageCmds.includes(o.cmd) && !o.filesOff);
    if (notOff.length) throw new Error("stage runs without the switch: " + JSON.stringify(notOff.map((o) => o.cmd)));
    if (checks.length < 5) throw new Error(`expected at least 5 key checks, saw ${checks.length}`);
    if (others.length < 10) throw new Error(`expected the suite's other Explainroo runs in the log, saw ${others.length}`);
    for (const c of checks) {
      if (JSON.stringify(c.withheld) !== JSON.stringify(["ELEVENLABS_API_KEY"])) throw new Error("a key check got: " + JSON.stringify(c.withheld));
      if (!c.config?.startsWith(join(xdg.XDG_DATA_HOME, "com.yan.explainroostudio/isolation/"))) throw new Error("check settings folder: " + c.config);
      if (c.configEntries?.length !== 0 || c.cwdEntries.length !== 0) throw new Error("isolated folders were not empty");
    }
    for (const o of others) {
      if (o.withheld.length) throw new Error(`"${o.cmd}" received ${JSON.stringify(o.withheld)}`);
    }
    if (!others.some((o) => o.cmd === "voice") || !others.some((o) => o.cmd === "render")) throw new Error("stage runs missing from the log");
    if (!others.some((o) => o.cmd === "services")) throw new Error("catalogue runs missing from the log");
    // No key and no inherited credential anywhere in Studio's data, settings, caches, logs or projects.
    const hits = filesContaining(tmp, [...Object.values(KEYS), ...Object.values(INHERITED)]);
    if (hits.length) throw new Error("found in files: " + hits.join("; "));
    // Studio's isolated folders are cleaned up after each check.
    const iso = join(xdg.XDG_DATA_HOME, "com.yan.explainroostudio/isolation");
    if (existsSync(iso) && readdirSync(iso).length) throw new Error("isolation folders left behind");
  });
} catch (e) {
  results.push([false, "suite setup", e]);
  console.log("  FAIL suite setup: " + e.message + (driverErr ? "\n" + driverErr.slice(-2000) : ""));
} finally {
  await session?.quit();
  driver.kill();
  for (const pid of selftestPids()) {
    try {
      process.kill(pid, "SIGKILL");
      console.log(`  (cleaned up leftover helper ${pid})`);
    } catch {
      // already gone
    }
  }
  const realDbAfter = hash(REAL_DB);
  const untouched = realDbBefore === realDbAfter;
  results.push([untouched, "the real studio.db was not modified"]);
  console.log(`  ${untouched ? "ok  " : "FAIL"} the real studio.db was not modified`);
  if (process.env.KEEP_E2E_TMP) console.log("kept " + tmp);
  else rmSync(tmp, { recursive: true, force: true });
}

const failed = results.filter((r) => !r[0]).length;
console.log(`\n${results.length - failed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
