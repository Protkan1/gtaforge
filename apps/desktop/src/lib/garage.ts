import type { ModKind } from "@/components/ModThumb";
import type { InstalledMod } from "@/lib/api";

export type GarageSort = "name" | "date" | "size";
export type GarageKind = "all" | "vehicle" | "script" | "map" | "other" | "disabled" | "conflicts";

export function titleOf(m: InstalledMod): string {
  return m.displayName ?? m.cleanName;
}

/** Every kind a mod has (a house mod is a script and a map). */
export function kindsOf(m: InstalledMod): Exclude<GarageKind, "all" | "disabled" | "conflicts">[] {
  const out: Exclude<GarageKind, "all" | "disabled" | "conflicts">[] = [];
  if (m.parts.some((p) => p.models.length > 0)) out.push("vehicle");
  if (m.parts.some((p) => p.kind.startsWith("script"))) out.push("script");
  if (m.parts.some((p) => ["map", "menyooPlacement", "mapEditorPlacement"].includes(p.kind)))
    out.push("map");
  return out.length > 0 ? out : ["other"];
}

export function kindOf(m: InstalledMod): Exclude<GarageKind, "all" | "disabled" | "conflicts"> {
  if (m.parts.some((p) => p.models.length > 0)) return "vehicle";
  if (m.parts.some((p) => p.kind.startsWith("script"))) return "script";
  if (m.parts.some((p) => p.kind === "map" || p.kind === "menyooPlacement")) return "map";
  return "other";
}

/** The picture kind: an add-on ped mod shows a character (M6). */
export function thumbKindOf(m: InstalledMod): ModKind {
  if (m.parts.some((p) => (p.peds ?? []).length > 0)) return "ped";
  return kindOf(m);
}

/** "X, Y, Z" with one decimal, as a teleport field takes it. */
export function coordsText(l: { x: number; y: number; z: number }): string {
  return [l.x, l.y, l.z].map((n) => n.toFixed(1)).join(", ");
}

/** Lower case without locale surprises (Turkish dotted / dotless i match i). */
function norm(s: string): string {
  return s.toLowerCase().replace(/ı/g, "i").replace(/i̇/g, "i");
}

/**
 * The Garage list for a search text (name, model names, file name), a
 * kind filter and a sort: name A–Z (numbers counted, `car2` before
 * `car10`), newest first, or largest first.
 */
export function garageView(
  mods: readonly InstalledMod[],
  opts: {
    query: string;
    kind: GarageKind;
    sort: GarageSort;
    /** A model this mod replaces that another mod replaces too (M5a). */
    conflictModel?: (m: InstalledMod) => string | undefined;
  },
): InstalledMod[] {
  const clash = (m: InstalledMod) => opts.conflictModel?.(m);
  const words = norm(opts.query).split(/\s+/).filter(Boolean);
  const out = mods.filter((m) => {
    if (opts.kind === "disabled") {
      if (!m.disabled) return false;
    } else if (opts.kind === "conflicts") {
      if (clash(m) === undefined) return false;
    } else if (opts.kind !== "all" && !kindsOf(m).includes(opts.kind)) return false;
    if (words.length === 0) return true;
    const hay = norm(
      [titleOf(m), m.cleanName, m.name, ...m.parts.flatMap((p) => p.models)].join(" "),
    );
    return words.every((w) => hay.includes(w));
  });
  const byName = (a: InstalledMod, b: InstalledMod) =>
    titleOf(a).localeCompare(titleOf(b), undefined, { numeric: true, sensitivity: "base" });
  // Conflicts: grouped by the model, mods of one model together.
  const group = (a: InstalledMod, b: InstalledMod) =>
    opts.kind === "conflicts" ? (clash(a) ?? "").localeCompare(clash(b) ?? "") : 0;
  out.sort((a, b) =>
    group(a, b) || opts.sort === "date"
      ? b.installedAt - a.installedAt || byName(a, b)
      : opts.sort === "size"
        ? b.sizeBytes - a.sizeBytes || byName(a, b)
        : byName(a, b),
  );
  return out;
}
