// Writes the full license texts of everything inside the installer to
// src-tauri/licenses/THIRD_PARTY_LICENSES.txt (not in git; release builds
// bundle it, docs/licenses.md).
//   node scripts/license-texts.mjs
// Fails when a shipped package has no text, so nothing is left out silently.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const desktop = fileURLToPath(new URL("..", import.meta.url));
const own = join(desktop, "src-tauri", "licenses");

/** Packages published without their text: the text of the same project. */
const ELSEWHERE = {
  "alloc-stdlib": "alloc-no-stdlib",
  "pelite-macros": "pelite",
  selectors: "cssparser",
  "tauri-plugin": "tauri",
  "webview2-com": "webview2-rs.txt",
  "webview2-com-macros": "webview2-rs.txt",
  "webview2-com-sys": "webview2-rs.txt",
};

/** Ids of the packages compiled into the app (no build or dev ones). */
export function shipped(meta) {
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const seen = new Set();
  const open = [...meta.workspace_members];
  for (let id = open.pop(); id; id = open.pop()) {
    if (seen.has(id)) continue;
    seen.add(id);
    for (const d of nodes.get(id).deps) {
      if (d.dep_kinds.some((k) => k.kind === null)) open.push(d.pkg);
    }
  }
  return meta.packages.filter((p) => seen.has(p.id) && p.source);
}

/** The license, notice and copyright files of a package folder. */
export function texts(folder) {
  return readdirSync(folder, { withFileTypes: true })
    .filter((e) => e.isFile() && /^(un)?licen[sc]e|^copying|^notice|^copyright/i.test(e.name))
    .map((e) => readFileSync(join(folder, e.name), "utf8").replaceAll("\r\n", "\n").trim())
    .filter((t) => t.length > 0);
}

/** Every text once, under the names of all packages that use it. */
export function joinTexts(entries) {
  const byText = new Map();
  for (const { name, license, texts: list } of entries) {
    if (list.length === 0 || list.includes("")) throw new Error(`no license text for ${name}`);
    for (const t of list) byText.set(t, [...(byText.get(t) ?? []), `${name} (${license})`]);
  }
  const line = "=".repeat(78);
  return [...byText]
    .map(([t, names]) => `${line}\n${[...new Set(names)].sort().join("\n")}\n${line}\n\n${t}\n`)
    .join("\n");
}

function main() {
  const meta = JSON.parse(
    execFileSync(
      "cargo",
      [
        ...["metadata", "--format-version", "1", "--locked", "--all-features"],
        ...["--filter-platform", "x86_64-pc-windows-msvc"],
      ],
      { cwd: desktop, maxBuffer: 1 << 28 },
    ).toString(),
  );
  const packages = shipped(meta);
  const folder = new Map(meta.packages.map((p) => [p.name, dirname(p.manifest_path)]));
  const rust = packages.map((p) => {
    let list = texts(dirname(p.manifest_path));
    const other = ELSEWHERE[p.name];
    if (list.length === 0 && other) {
      list = other.endsWith(".txt")
        ? [readFileSync(join(own, other), "utf8").trim()]
        : texts(folder.get(other));
    }
    return { name: `${p.name} ${p.version}`, license: p.license, texts: list };
  });
  rust.push({
    name: "Microsoft WebView2 loader",
    license: "BSD-3-Clause",
    texts: [readFileSync(join(own, "webview2-sdk.txt"), "utf8").trim()],
  });
  const lock = JSON.parse(readFileSync(join(desktop, "package-lock.json"), "utf8")).packages;
  const npm = Object.entries(lock)
    .filter(([path, p]) => path && !p.dev && !p.devOptional && existsSync(join(desktop, path)))
    .map(([path, p]) => ({
      name: `${path.split("node_modules/").pop()} ${p.version}`,
      license: p.license,
      texts: texts(join(desktop, path)),
    }));
  const out = joinTexts([...rust, ...npm]);
  writeFileSync(join(own, "THIRD_PARTY_LICENSES.txt"), out);
  console.log(`${rust.length} Rust and ${npm.length} npm packages, ${out.length} characters`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
