// Installs an old GTAForge, fills it with made-up data, installs a new one
// over it and checks that nothing is lost (docs/updater.md).
//   node tools/upgrade-test.mjs <old-setup.exe> <new-setup.exe> <over|uninstall|update>
//     over       the new installer over the old one, "do not uninstall"
//     uninstall  the old one is uninstalled first (its default choice)
//     update     the way the updater starts the installer
// ONLY for a throw-away machine (.github/workflows/upgrade-test.yml): it
// installs, removes and writes real app data. It refuses to run elsewhere.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as sleep } from "node:timers/promises";

if (process.env.GITHUB_ACTIONS !== "true") throw new Error("only on a CI machine");
const [oldSetup, newSetup, mode] = process.argv.slice(2);
const inst = join(process.env.LOCALAPPDATA, "GTAForge");
const data = join(process.env.APPDATA, "app.gtaforge.desktop");
const work = join(process.env.RUNNER_TEMP, "upgrade-test");
const game = join(work, "game");
const assert = (ok, what) => {
  if (!ok) throw new Error(`FAILED: ${what}`);
  console.log(`ok: ${what}`);
};

function run(exe, args) {
  const r = spawnSync(exe, args, { timeout: 180_000, windowsVerbatimArguments: true });
  if (r.error || r.status !== 0) throw new Error(`${exe} ${args}: ${r.error ?? r.status}`);
}

const appExe = () => {
  const name = readdirSync(inst).find((f) => /^gtaforge.*\.exe$/i.test(f));
  return join(inst, name);
};
const version = () =>
  execFileSync("powershell", ["-NoProfile", "-c", `(Get-Item '${appExe()}').VersionInfo.ProductVersion`])
    .toString()
    .trim();

/** Starts the app, runs `body(js)` in its page, closes the app. */
async function withApp(body) {
  const app = spawn(appExe(), [], { stdio: "ignore" });
  let page;
  for (let i = 0; i < 90 && !page; i++) {
    await sleep(1000);
    try {
      const list = await (await fetch("http://127.0.0.1:9333/json")).json();
      page = list.find((p) => p.type === "page" && p.url.includes("tauri.localhost"));
    } catch {
      // not up yet
    }
  }
  if (!page) {
    const list = await fetch("http://127.0.0.1:9333/json").then((r) => r.text(), String);
    console.log(`app exit code ${app.exitCode}; browser says: ${list}`);
    const ps = "Get-CimInstance Win32_Process | ? { $_.Name -match 'gtaforge|webview' } | % { $_.Name + ' ' + $_.CommandLine }";
    console.log(execFileSync("powershell", ["-NoProfile", "-c", ps]).toString().slice(0, 3000));
    throw new Error("the app did not open");
  }
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, no) => {
    ws.onopen = ok;
    ws.onerror = no;
  });
  let id = 0;
  const js = (expression) =>
    new Promise((ok, no) => {
      const mine = ++id;
      const on = (m) => {
        const r = JSON.parse(m.data);
        if (r.id !== mine) return;
        ws.removeEventListener("message", on);
        const e = r.error ?? r.result.exceptionDetails;
        if (e) no(new Error(`${expression}: ${JSON.stringify(e).slice(0, 600)}`));
        else ok(r.result.result.value);
      };
      ws.addEventListener("message", on);
      ws.send(
        JSON.stringify({
          id: mine,
          method: "Runtime.evaluate",
          params: { expression, awaitPromise: true, returnByValue: true },
        }),
      );
    });
  await sleep(3000);
  try {
    return await body(js);
  } finally {
    ws.close();
    // Closed like a user does, so the browser part writes its settings.
    spawnSync("taskkill", ["/pid", String(app.pid)]);
    for (let i = 0; i < 20 && app.exitCode === null; i++) await sleep(500);
    if (app.exitCode === null) spawnSync("taskkill", ["/f", "/t", "/pid", String(app.pid)]);
    await sleep(2000);
  }
}
const call = (js, cmd, args = {}) =>
  js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);

/** The Garage's list. Since 0.1.5 the fields read from the stored mods (risk,
 * location, settings, leftOut) come from a second command; the page puts them
 * together, and so does this. Older versions do not know that command. */
async function garage(js) {
  const mods = await call(js, "mods_installed");
  if ("risk" in (mods[0] ?? {})) return mods;
  const checks = await call(js, "mods_installed_checks");
  return mods.map((m) => ({ ...m, ...checks[m.id] }));
}

/** What the user sees: mods, packs, game, settings. */
const seen = async (js) => ({
  mods: await garage(js),
  packs: await call(js, "packs_list"),
  game: (await call(js, "system_info")).game,
  backups: (await call(js, "backup_info", { which: "backups" })).path,
  store: (await call(js, "backup_info", { which: "store" })).path,
  reshadeAuto: await call(js, "reshade_auto_setting"),
  limits: await call(js, "limits_setting"),
  ui: await js("localStorage.getItem('gtaforge.settings')"),
  view: await js("localStorage.getItem('test.marker')"),
});

/** Every file of the app data except logs and the database, by content. */
function files(dir = data, out = {}) {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    const rel = relative(data, p).replaceAll("\\", "/");
    if (rel === "logs" || rel.startsWith("gtaforge.sqlite")) continue;
    if (e.isDirectory()) files(p, out);
    else out[rel] = createHash("sha256").update(readFileSync(p)).digest("hex");
  }
  return out;
}

function rows() {
  const db = new DatabaseSync(join(data, "gtaforge.sqlite"));
  const out = {};
  for (const t of ["meta", "tx", "tx_step", "installed_mod", "installed_part"]) {
    out[t] = db.prepare(`SELECT * FROM ${t} ORDER BY 1, 2`).all();
  }
  db.close();
  return out;
}

// --- a made-up game and mod ---
mkdirSync(game, { recursive: true });
const cs = join(work, "game.cs");
writeFileSync(
  cs,
  '[assembly: System.Reflection.AssemblyFileVersion("1.0.3889.0")] class P { static void Main() {} }',
);
execFileSync("C:/Windows/Microsoft.NET/Framework64/v4.0.30319/csc.exe", [
  "/nologo",
  "/platform:x64",
  `/out:${join(game, "GTA5.exe")}`,
  cs,
]);
const mod = join(work, "Upgrade Test Mod");
mkdirSync(mod);
writeFileSync(
  join(mod, "UpgradeTest.cs"),
  "using GTA;\nusing GTA.Native;\npublic class UpgradeTest : Script { }\n",
);
writeFileSync(join(mod, "UpgradeTest.ini"), "[Main]\nKey=F7\n");
const pack = join(work, "co-op.gfpack");
writeFileSync(pack, "made-up");

// Opens the page to this script. The CI user is an administrator, for whom
// WebView2 reads this from the machine's registry only, not the environment.
execFileSync("reg", [
  "add",
  "HKLM\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments",
  ...["/v", "*", "/t", "REG_SZ", "/d", "--remote-debugging-port=9333", "/f"],
]);

// --- the old version ---
run(oldSetup, ["/S"]);
{
  // People install by hand and pick a language; the installer remembers it. A
  // silent install does not write it, and /P would then ask and wait forever.
  const key = "HKCU\\Software\\gtaforge\\GTAForge";
  execFileSync("reg", ["query", key]);
  execFileSync("reg", ["add", key, "/v", "Installer Language", "/t", "REG_SZ", "/d", "1055", "/f"]);
}
const oldVersion = version();
await withApp(async (js) => {
  await call(js, "select_game", { root: game });
  const report = await call(js, "mods_analyze", { paths: [mod] });
  if (report.mods.length !== 1) throw new Error(JSON.stringify(report).slice(0, 2000));
  await call(js, "mods_install", { exclude: [] });
  await call(js, "reshade_set_auto", { on: false }).catch((e) => console.log(`note: ${e.message}`));
  await js(
    `localStorage.setItem('gtaforge.settings', JSON.stringify({ state: { language: 'en', reduceMotion: true }, version: 1 })), localStorage.setItem('test.marker', 'kept')`,
  );
});
{
  const db = new DatabaseSync(join(data, "gtaforge.sqlite"));
  const list = [{ path: pack, name: "Co-op", mods: 3, created: true, at: 1_790_000_000 }];
  db.prepare("INSERT OR REPLACE INTO meta (key, value) VALUES ('pack_list', ?)").run(
    JSON.stringify(list),
  );
  db.close();
}
for (const d of ["backups", "thumbs"]) {
  mkdirSync(join(data, d), { recursive: true });
  writeFileSync(join(data, d, "upgrade-test.bin"), `kept ${d}`);
}
const before = await withApp(seen);
assert(before.mods.length === 1, "the old version shows the made-up mod");
assert(before.packs.length === 1, "the old version shows the made-up pack");
assert(existsSync(join(game, "scripts/UpgradeTest.cs")), "the mod is in the game folder");
const [filesBefore, rowsBefore] = [files(), rows()];
assert(Object.keys(filesBefore).length >= 4, "store, backups and thumbs hold files");

// --- the new version over it ---
if (mode === "uninstall") {
  run(join(inst, "uninstall.exe"), ["/S", `_?=${inst}`]);
  assert(!readdirSync(inst).some((f) => /^gtaforge.*\.exe$/i.test(f)), "the old version is uninstalled");
}
run(newSetup, mode === "update" ? ["/P", "/UPDATE"] : ["/S"]);
await sleep(3000);
const newVersion = version();
assert(newVersion !== oldVersion, `version ${oldVersion} -> ${newVersion}`);
const same = (a, b, what) => {
  const [x, y] = [JSON.stringify(a, null, 1), JSON.stringify(b, null, 1)];
  if (x !== y) console.log(`before: ${x}\nafter: ${y}`);
  assert(x === y, what);
};
same(files(), filesBefore, "app data files are the same after the installer");
same(rows(), rowsBefore, "database rows are the same after the installer");
const after = await withApp(seen);
for (const k of Object.keys(before)) {
  if (k === "mods") {
    // New fields may be added; everything the old one showed must be there.
    const old = after.mods.map((m) =>
      Object.fromEntries(Object.keys(before.mods[0]).map((f) => [f, m[f]])),
    );
    same(old, before.mods, "the new version shows the same mods");
  } else same(after[k], before[k], `the new version shows the same ${k}`);
}
same(files(), filesBefore, "app data files are the same after the first start");
same(rows().installed_mod, rowsBefore.installed_mod, "mod records are the same after the first start");

// The new version can still take the old version's install back.
await withApp((js) => call(js, "mods_uninstall", { id: before.mods[0].id }));
assert(!existsSync(join(game, "scripts/UpgradeTest.cs")), "the new version removes the old mod");
console.log(`upgrade ${oldVersion} -> ${newVersion} (${mode}): everything kept`);
