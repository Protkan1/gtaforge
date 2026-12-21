import type { BatchReport, PackView } from "@/lib/api";

export type PackState = "installed" | "ready" | "waiting" | "otherVersion";

/** Where each pack mod stands, from the Garage and the dropped archives (M7a). */
export function packStates(
  pack: PackView,
  report: BatchReport | null,
): { id: string; state: PackState; dropped: string | null }[] {
  const mods = report?.mods ?? [];
  return pack.mods.map((m) => {
    if (m.installed) return { id: m.id, state: "installed", dropped: null };
    if (mods.some((r) => r.analysis.modId.toLowerCase() === m.id)) {
      return { id: m.id, state: "ready", dropped: m.id };
    }
    const other = mods.find((r) => r.analysis.modName.toLowerCase() === m.archive.toLowerCase());
    if (other) return { id: m.id, state: "otherVersion", dropped: other.analysis.modId };
    return { id: m.id, state: "waiting", dropped: null };
  });
}
