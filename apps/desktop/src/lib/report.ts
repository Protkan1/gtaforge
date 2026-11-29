import { confidenceOf } from "@/lib/confidence";
import type { Claim, Conflict, ModReport } from "@/lib/api";

/** Conflicts that involve one of this mod's parts (`<modId>#<index>`). */
export function conflictsFor(modId: string, conflicts: Conflict[]): Conflict[] {
  return conflicts.filter((c) => c.parts.some((p) => p.startsWith(`${modId}#`)));
}

/** Real problems on one claim (A29): warnings, an open question, doubt. */
export function claimWarnings(c: Claim): number {
  return c.warnings.length + (c.question ? 1 : 0) + (confidenceOf(c.score) === "high" ? 0 : 1);
}

/** Warnings shown for one mod: its claims, unrecognised files, conflicts. */
export function modWarnings(m: ModReport, conflicts: Conflict[]): number {
  const a = m.analysis;
  return (
    a.claims.reduce((n, c) => n + claimWarnings(c), 0) +
    (a.unclaimed.some((rel) => (m.mapped[rel] ?? "skip") === "skip") ? 1 : 0) +
    conflictsFor(a.modId, conflicts).length
  );
}

/** The mod has nothing that can be installed. */
export function modBlocked(m: ModReport): boolean {
  return m.analysis.claims.every((c) => c.blocker !== null);
}

export function vehicleModels(m: ModReport): { name: string; vehicleClass: string }[] {
  return m.analysis.claims.flatMap((c) =>
    c.detail.type === "vehicle"
      ? c.detail.models.map((x) => ({ name: x.modelName, vehicleClass: x.vehicleClass }))
      : [],
  );
}
