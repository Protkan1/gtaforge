import type { RemoveProgress } from "@/lib/api";

export interface RemovalStatus {
  /** 0…1 of the whole removal. */
  ratio: number;
  /** Mods counted as removed so far (the share of the work done). */
  mods: number;
  /** Estimated seconds left, once there is enough to go on. */
  secondsLeft: number | null;
}

/**
 * Overall progress of a removal: rebuilding packs is the first half when
 * there are packs to rebuild, writing the rest; otherwise writing is all.
 */
export function removalStatus(p: RemoveProgress | null, elapsedMs: number): RemovalStatus {
  if (!p || p.total === 0) return { ratio: 0, mods: 0, secondsLeft: null };
  const part = p.done / p.total;
  // Rebuilding packs is half of the work when there is any; writing is
  // measured in bytes. No estimate while packs are rebuilt (their time is
  // not known before), so it is never too hopeful.
  const ratio = p.stage === "building" ? part * 0.5 : p.rebuilds > 0 ? 0.5 + part * 0.5 : part;
  const mods = Math.min(p.mods, Math.floor(p.mods * ratio));
  const secondsLeft =
    p.stage === "writing" && ratio >= 0.05 && ratio < 1 && elapsedMs > 1000
      ? Math.max(1, Math.round(((elapsedMs / ratio) * (1 - ratio)) / 1000))
      : null;
  return { ratio, mods, secondsLeft };
}
