import { confidenceOf } from "@/lib/confidence";
import type { BatchReport, Claim, Conflict, ModReport, ReplaceConflict } from "@/lib/api";

/** Conflicts that involve one of this mod's parts (`<modId>#<index>`). */
export function conflictsFor(modId: string, conflicts: Conflict[]): Conflict[] {
  return conflicts.filter((c) => c.parts.some((p) => p.startsWith(`${modId}#`)));
}

/** Replace conflicts (M5a) that involve a part of this mod. */
export function replaceConflictsFor(modId: string, rcs: ReplaceConflict[] = []): ReplaceConflict[] {
  return rcs.filter((c) => [...c.newParts, ...c.installed].some((p) => p.modId === modId));
}

/** Every conflict of the batch: name / id conflicts and replace conflicts. */
export function conflictTotal(report: BatchReport): number {
  return report.conflicts.length + (report.replaceConflicts ?? []).length;
}

/** i18n key (`report.kind.*`) of what a claim is: an add-on car, a Script
 * Hook V script, an ASI plugin, an SHVDN script or a script library. */
export function claimKindKey(claim: Claim): string {
  if (claim.detail.type === "script" && claim.kind === "scriptAsi")
    return claim.detail.runtime === "scriptHookV" ? "shvScript" : "asiPlugin";
  if (claim.detail.type === "placement" && claim.detail.tool === "menyooOutfit")
    return "menyooOutfit";
  // A115: an OIV package that only brings an engine sound.
  if (soundNames(claim).length > 0) return "engineSound";
  return claim.kind;
}

/** Sound names an add-on sound pack (or an OIV holding one) brings (A115). */
export function soundNames(claim: Claim): string[] {
  const info = claim.infos.find((n) => n.code === "sound_name");
  const names = info?.args[0] ?? "";
  return names === "" ? [] : names.split(", ");
}

/** Saved Menyoo outfits a claim installs (A114): its file and the rest. */
export function outfitCount(claim: Claim): number {
  return claim.detail.type === "placement" && claim.detail.tool === "menyooOutfit"
    ? 1 + (claim.detail.more?.length ?? 0)
    : 0;
}

/** Real problems on one claim (A29): warnings, an open question, doubt. */
export function claimWarnings(c: Claim): number {
  // The female / male question of add-on peds is a choice on the card,
  // not a warning.
  const asks = c.question !== null && c.question.code !== "ped_gender";
  return c.warnings.length + (asks ? 1 : 0) + (confidenceOf(c.score) === "high" ? 0 : 1);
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

export interface VehicleModel {
  /** The name the car is installed (and spawned) under. */
  name: string;
  /** The mod's own name when GTAForge renames the car, else null. */
  from: string | null;
  vehicleClass: string;
}

/**
 * The cars of a mod with the names they get: a model-name conflict that
 * renames this part (suggestion or the user's choice) is applied.
 */
export function vehicleModels(m: ModReport, conflicts: Conflict[] = []): VehicleModel[] {
  const id = m.analysis.modId;
  return m.analysis.claims.flatMap((c, i) => {
    if (c.detail.type !== "vehicle") return [];
    const part = `${id}#${String(i)}`;
    return c.detail.models.map((x) => {
      const rename = conflicts
        .filter(
          (k) => k.kind === "modelName" && k.value.toLowerCase() === x.modelName.toLowerCase(),
        )
        .flatMap((k) => k.suggestions)
        .find((s) => s.type === "rename" && s.part === part);
      return rename?.type === "rename"
        ? { name: rename.to, from: x.modelName, vehicleClass: x.vehicleClass }
        : { name: x.modelName, from: null, vehicleClass: x.vehicleClass };
    });
  });
}

/** Every conflict has a planned fix (the suggestion or the user's choice). */
export function allResolved(conflicts: Conflict[]): boolean {
  return conflicts.every((c) => c.suggestions.length > 0);
}

/** Compatibility patches a report offers and the user has not chosen. */
export function patchesNotChosen(claims: Claim[]): { target: string; file: string }[] {
  return claims.flatMap((c) =>
    c.detail.type === "script"
      ? (c.detail.compatPatch ?? [])
          .filter((p) => p.state === "off")
          .map((p) => ({ target: p.target, file: p.target.split("/").pop() ?? p.target }))
      : [],
  );
}
