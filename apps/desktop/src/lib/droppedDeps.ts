import type { BatchReport, DroppedDep } from "@/lib/api";

/** The user's boxes for one dropped dependency; unset ones keep the default. */
export interface DepPick {
  on?: boolean;
  args?: boolean;
  trainer?: boolean;
}

/** New and outdated ones start ticked. */
export function depTicked(d: DroppedDep, picks: Record<string, DepPick>): boolean {
  return d.canInstall && (picks[d.depId]?.on ?? d.state !== "alreadyInstalled");
}

export function optionTicked(o: DroppedDep["options"][number], pick: DepPick): boolean {
  return pick[o.id] ?? o.defaultOn;
}

/** What `deps_install_dropped` gets. */
export function depsToInstall(report: BatchReport | null, picks: Record<string, DepPick>) {
  return (report?.deps ?? [])
    .filter((d) => depTicked(d, picks))
    .map((d) => {
      const box = (id: "args" | "trainer") => {
        const o = d.options.find((x) => x.id === id);
        return o ? optionTicked(o, picks[d.depId] ?? {}) : id === "args";
      };
      return { id: d.depId, choices: { args: box("args"), trainer: box("trainer") } };
    });
}
