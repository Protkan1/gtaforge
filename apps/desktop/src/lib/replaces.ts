import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo } from "react";
import { api, QK, type InstalledReplace, type ReplaceCategory } from "@/lib/api";

/** One replaced model of a mod, as its Garage card shows it (M5a). */
export interface ModReplace {
  part: InstalledReplace;
  /** Mods (other parts) replacing the same model, this one included. */
  total: number;
  /** This part is the one the game uses. */
  winner: boolean;
  /** The part the game uses for this model. */
  used: InstalledReplace;
  /** The other mods' parts for the same model, the one used last. */
  others: InstalledReplace[];
}

/** First model of a mod that another mod replaces too (Conflicts filter). */
export function conflictModelOf(rs: ModReplace[] | undefined): string | undefined {
  return rs?.find((r) => r.total > 1)?.part.model;
}

/** Installed replacements per mod id (M5a). */
export function useModReplaces(): Map<string, ModReplace[]> {
  const list = useQuery({ queryKey: QK.replaced, queryFn: api.modsReplaced, retry: false });
  return useMemo(() => {
    const out = new Map<string, ModReplace[]>();
    for (const m of list.data ?? []) {
      m.parts.forEach((p, i) => {
        const used = m.parts[m.parts.length - 1] ?? p;
        const entry = {
          part: p,
          total: m.parts.length,
          winner: i === m.parts.length - 1,
          used,
          others: m.parts.filter((o) => o !== p),
        };
        out.set(p.modId, [...(out.get(p.modId) ?? []), entry]);
      });
    }
    return out;
  }, [list.data]);
}

/** "Oyunda bunu kullan" for one replace part. */
export function useUseThis(onDone: (p: InstalledReplace) => void) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (p: InstalledReplace) => api.modsReplaceWinner(p.modId, p.partIndex),
    onSuccess: (_r, p) => {
      onDone(p);
      void qc.invalidateQueries({ queryKey: QK.replaced });
    },
  });
}

/** The thumbnail kind of a replace-only mod: its first model's category. */
export function replaceThumbKind(
  rs: ModReplace[] | undefined,
): Exclude<ReplaceCategory, "data" | "oiv" | "sound" | "game"> | "other" | null {
  const c = rs?.[0]?.part.category;
  if (c === undefined) return null;
  return c === "data" || c === "oiv" || c === "sound" || c === "game" ? "other" : c;
}
