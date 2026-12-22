import { create } from "zustand";
import {
  api,
  type BatchReport,
  type Conflict,
  type DepDone,
  type InstallProgress,
  type ItemProgress,
  type ModReport,
  type ModsInstallOutcome,
  type PackView,
} from "@/lib/api";
import type { DepPick } from "@/lib/droppedDeps";

/** What the Kurulum page shows, kept outside the page: an analysis or an
 * install that runs on while the user looks at another page lands here,
 * and the page shows it again on return (owner, M6a T1). */
export interface InstallSession {
  report: BatchReport | null;
  done: {
    /** `null` when only dependencies were installed. */
    outcome: ModsInstallOutcome | null;
    deps?: DepDone[];
    mods: ModReport[];
    conflicts: Conflict[];
    /** M7a: the pack these mods came from, with its installed / total. */
    pack?: { name: string; installed: number; total: number };
  } | null;
  items: ItemProgress[];
  installProgress: InstallProgress | null;
  runs: number;
  startedAt: number;
  elapsed: number | null;
  pending: string[];
  picks: Record<string, boolean>;
  /** Boxes of the dropped dependency downloads. */
  depPicks: Record<string, DepPick>;
  analyzing: boolean;
  installing: boolean;
  analyzeError: unknown;
  installError: unknown;
  /** M7a: the mod pack being installed, and the archives dropped for it. */
  pack: PackView | null;
  packPaths: string[];
}

const initial: InstallSession = {
  report: null,
  done: null,
  items: [],
  installProgress: null,
  runs: 0,
  startedAt: 0,
  elapsed: null,
  pending: [],
  picks: {},
  depPicks: {},
  analyzing: false,
  installing: false,
  analyzeError: null,
  installError: null,
  pack: null,
  packPaths: [],
};

type Update<T> = T | ((old: T) => T);

interface Actions {
  /** `set("report", r)` or `set("report", (old) => …)`. */
  put: <K extends keyof InstallSession>(key: K, value: Update<InstallSession[K]>) => void;
  reset: () => void;
}

export const useInstallSession = create<InstallSession & Actions>()((set, get) => ({
  ...initial,
  put: (key, value) => {
    const old = get()[key];
    const next =
      typeof value === "function"
        ? (value as (o: typeof old) => typeof old)(old)
        : (value as typeof old);
    set({ [key]: next } as Partial<InstallSession>);
  },
  reset: () => {
    set({ ...initial });
  },
}));

/** The finish screen of the last install describes a game that changed
 * (a mod removed, disabled, rolled back): it goes. */
export function clearFinished() {
  useInstallSession.setState({ done: null });
}

/** One progress item in, replacing the item of the same index. */
export function addProgress(p: ItemProgress) {
  useInstallSession.getState().put("items", (prev) => {
    const next = prev.filter((x) => x.index !== p.index);
    next.push(p);
    return next.sort((a, b) => a.index - b.index);
  });
}

/** Progress events of the backend, listened to for as long as the app
 * frame is shown (not only while the Kurulum page is). Returns the
 * clean-up. A test whose api mock has no listener simply gets none. */
export function listenSession(): () => void {
  const offs: (() => void)[] = [];
  let gone = false;
  const keep = (p: Promise<() => void>) => {
    void p
      .then((off) => {
        if (gone) off();
        else offs.push(off);
      })
      .catch(() => undefined);
  };
  const s = useInstallSession.getState();
  try {
    keep(api.onModsProgress(addProgress));
    keep(
      api.onInstallProgress((p) => {
        s.put("installProgress", p);
      }),
    );
  } catch {
    // No event source (tests with a partial api mock).
  }
  return () => {
    gone = true;
    for (const off of offs) off();
  };
}
