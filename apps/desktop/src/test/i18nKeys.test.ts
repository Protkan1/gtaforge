// @vitest-environment node
import { readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import ts from "typescript";
import tr from "@/i18n/locales/tr.json";

/** Every text key the app can ask for exists in the language files, so a raw
 * key ("deps.purpose.nativeui") never reaches the screen. The type checker
 * spells out keys built from a union type; keys built from data or from the
 * Rust side are listed by hand below. */

type Tree = { [k: string]: string | Tree };
const desktop = resolve(import.meta.dirname, "../..");
const repo = resolve(desktop, "../..");

function flat(tree: Tree, prefix = ""): string[] {
  return Object.entries(tree).flatMap(([k, v]) =>
    typeof v === "string" ? [`${prefix}${k}`] : flat(v, `${prefix}${k}.`),
  );
}
const known = new Set(flat(tr));
const has = (key: string) =>
  known.has(key) || (known.has(`${key}_one`) && known.has(`${key}_other`));

/** One part of a key: its possible values, or null when the type is `string`. */
function values(checker: ts.TypeChecker, node: ts.Expression): string[] | null {
  const type = checker.getTypeAtLocation(node);
  const parts = type.isUnion() ? type.types : [type];
  const out = parts.map((p) => (p.isStringLiteral() ? p.value : null));
  return out.includes(null) ? null : (out as string[]);
}

/** Keys used in the source: literal ones, and patterns ("a.*") for the rest. */
function used(): { keys: Map<string, string>; open: Map<string, string> } {
  const config = ts.getParsedCommandLineOfConfigFile(
    join(desktop, "tsconfig.json"),
    {},
    {
      ...ts.sys,
      onUnRecoverableConfigFileDiagnostic: () => undefined,
    },
  );
  const files = (readdirSync(join(desktop, "src"), { recursive: true }) as string[])
    .map((f) => join(desktop, "src", f))
    .filter((f) => /\.tsx?$/.test(f) && !/[\\/]test[\\/]/.test(f));
  const program = ts.createProgram(files, { ...config?.options, noEmit: true });
  const checker = program.getTypeChecker();
  const groups = new Set(Object.keys(tr));
  const keys = new Map<string, string>();
  const open = new Map<string, string>();
  for (const file of files) {
    const source = program.getSourceFile(file);
    if (!source) throw new Error(`not read: ${file}`);
    const at = (n: ts.Node) =>
      `${file.slice(desktop.length + 1)}:${String(source.getLineAndCharacterOfPosition(n.getStart()).line + 1)}`;
    const visit = (n: ts.Node): void => {
      const inT =
        ts.isCallExpression(n.parent) &&
        n.parent.arguments[0] === n &&
        /(^|\.)t$/.test(n.parent.expression.getText());
      if (ts.isStringLiteralLike(n)) {
        if (inT) keys.set(n.text, at(n));
      } else if (ts.isTemplateExpression(n)) {
        const group = /^(\w+)\./.exec(n.head.text)?.[1];
        if (inT || (group && groups.has(group))) {
          let all: string[] = [n.head.text];
          for (const span of n.templateSpans) {
            const vs = values(checker, span.expression) ?? ["*"];
            all = all.flatMap((a) => vs.map((v) => `${a}${v}${span.literal.text}`));
          }
          for (const k of all) (k.includes("*") ? open : keys).set(k, at(n));
        }
      }
      ts.forEachChild(n, visit);
    };
    ts.forEachChild(source, visit);
  }
  return { keys, open };
}

/** Rust source without its unit tests. */
function rustSources(): string {
  return ["crates/gtaforge-core/src", "apps/desktop/src-tauri/src"]
    .flatMap((dir) =>
      (readdirSync(join(repo, dir), { recursive: true }) as string[])
        .filter((f) => f.endsWith(".rs"))
        .map((f) => readFileSync(join(repo, dir, f), "utf8")),
    )
    .map((s) => s.replaceAll("\r\n", "\n").split("#[cfg(test)]\nmod ")[0] ?? "")
    .join("\n");
}
const rust = rustSources();
const rustAll = (re: RegExp) => [...new Set([...rust.matchAll(re)].map((m) => m[1] ?? ""))];

interface Dep {
  id: string;
  requirement: string;
  manualGuide?: boolean;
  privacyNote?: boolean;
}
const deps = (
  JSON.parse(readFileSync(join(repo, "data/dependencies.json"), "utf8")) as { dependencies: Dep[] }
).dependencies;

const { keys, open } = used();
const missing = (list: string[]) => list.filter((k) => !has(k));

describe("text keys", () => {
  it("every key the interface names is in the language files", () => {
    expect(keys.size).toBeGreaterThan(500);
    const gone = [...keys]
      .filter(([k]) => !has(k))
      // Guarded by `i18n.exists`, with the general wording as a fallback.
      .filter(([k]) => !/^needs\.state\.[a-z]+_/.test(k))
      // Only shown for a file that is not "ok" (PacksPage).
      .filter(([k]) => k !== "packs.file.ok")
      // Listed as "fine" with other texts (ScriptNeeds).
      .filter(([k]) => k !== "needs.state.ok" && k !== "needs.state.inBatch");
    expect(gone).toEqual([]);
  });

  it("keys built from open text are known here, so each kind is checked", () => {
    expect([...open.keys()].sort()).toEqual(
      [
        // From data/dependencies.json: checked below.
        "deps.guide.*.step*",
        "deps.privacy.*",
        "deps.purpose.*",
        "setup.how.*",
        // From the Rust side: checked below.
        "doctor.check.*.*",
        "errors.*",
        "report.*.*",
        "install.deps.leftOut.*",
        "install.deps.note.*",
        // Guarded by `i18n.exists` or a default text.
        "addonText.*",
        "addons.blocked.*",
        "installed.leftOutWhy.*",
        "report.choice.*",
        "report.compatPatch.refused.*",
        "report.pedPartNames.*",
        // Short fixed lists, with a test of their own where they are shown.
        "disk.group.*",
        "disk.node.*",
        "installed.scriptKind.*",
        "report.conflict.*",
        "report.fix.nameError.*",
        "report.kind.*",
        "report.question.*",
        "report.unsupportedKind.*",
        "settingAbout.*",
      ].sort(),
    );
  });

  it("every dependency has its texts", () => {
    expect(deps.length).toBeGreaterThan(10);
    expect(
      missing(
        deps.flatMap((d) => [
          `deps.purpose.${d.id}`,
          ...(d.requirement === "required" ? [`setup.how.${d.id}`] : []),
          ...(d.privacyNote ? [`deps.privacy.${d.id}`] : []),
          ...(d.manualGuide ? [1, 2, 3, 4].map((n) => `deps.guide.${d.id}.step${String(n)}`) : []),
        ]),
      ),
    ).toEqual([]);
  });

  it("every error code of the app has a text", () => {
    const codes = rustAll(/"(E_[A-Z0-9_]+)"/g).filter((c) => c !== "E_TEST");
    expect(codes.length).toBeGreaterThan(80);
    expect(missing(codes.map((c) => `errors.${c}`))).toEqual([]);
  });

  it("every Doctor check has a text", () => {
    const checks = [...rust.matchAll(/\bcheck\(\s*"(\w+)",\s*"(\w+)"/g)].map(
      (m) => `doctor.check.${m[1] ?? ""}.${m[2] ?? ""}`,
    );
    expect(checks.length).toBeGreaterThan(25);
    expect(missing(checks)).toEqual([]);
  });

  it("every report note has a text", () => {
    const groups = [
      ...Object.entries((tr as unknown as Record<string, Tree>).report ?? {})
        .filter(([, v]) => typeof v === "object")
        .map(([k]) => `report.${k}`),
      "install.deps.note",
      "addons.blocked",
    ];
    const shownAsChoice = [
      // The option's own folder name is shown.
      "variant_folder",
      "replace_set",
      "oiv_variant",
      // Shown as the patch's yes / no box.
      "compat_patch_offered",
      "compat_patch_on",
    ];
    const codes = [
      ...rustAll(/Note::new\(\s*"(\w+)"/g),
      ...rustAll(/"(oiv_[a-z_]+)"/g),
      "part_off",
    ].filter((c) => !shownAsChoice.includes(c));
    expect(codes.length).toBeGreaterThan(150);
    expect(codes.filter((c) => !groups.some((g) => has(`${g}.${c}`)))).toEqual([]);
  });

  it("skipped steps of an OIV package are warnings with a text", () => {
    const codes = rustAll(/skip\(\s*"(oiv_\w+)"/g);
    expect(codes.length).toBeGreaterThan(8);
    expect(missing(codes.map((c) => `report.warning.${c}`))).toEqual([]);
  });
});
