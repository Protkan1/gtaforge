import en from "@/i18n/locales/en.json";
import tr from "@/i18n/locales/tr.json";
import i18n, { DEFAULT_LANGUAGE } from "@/i18n";

type Tree = { [k: string]: string | Tree };

function keys(tree: Tree, prefix = ""): string[] {
  return Object.entries(tree).flatMap(([k, v]) =>
    typeof v === "string" ? [`${prefix}${k}`] : keys(v, `${prefix}${k}.`),
  );
}

function placeholders(s: string): string[] {
  return [...s.matchAll(/\{\{(\w+)\}\}/g)].map((m) => m[1] ?? "").sort();
}

function lookup(tree: Tree, key: string): string {
  const v = key
    .split(".")
    .reduce<string | Tree | undefined>(
      (node, part) => (typeof node === "object" ? node[part] : undefined),
      tree,
    );
  return typeof v === "string" ? v : "";
}

describe("i18n", () => {
  it("defaults to Turkish", () => {
    expect(DEFAULT_LANGUAGE).toBe("tr");
    expect(i18n.language).toBe("tr");
  });

  it("tr and en have exactly the same keys", () => {
    expect(keys(en as Tree).sort()).toEqual(keys(tr as Tree).sort());
  });

  it("interpolation placeholders match across languages", () => {
    for (const key of keys(tr)) {
      expect(placeholders(lookup(en as Tree, key)), key).toEqual(
        placeholders(lookup(tr as Tree, key)),
      );
    }
  });

  it("has no empty strings", () => {
    for (const [name, tree] of [
      ["tr", tr],
      ["en", en],
    ] as const) {
      for (const key of keys(tree)) {
        expect(lookup(tree as Tree, key).trim(), `${name}:${key}`).not.toBe("");
      }
    }
  });
  it("never shows the word streamed (owner, M6)", () => {
    for (const tree of [tr, en] as Tree[]) {
      for (const key of keys(tree)) {
        expect(lookup(tree, key).toLowerCase(), key).not.toContain("streamed");
      }
    }
  });
});
