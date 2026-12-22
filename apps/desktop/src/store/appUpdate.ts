import { create } from "zustand";
import i18n from "@/i18n";
import { api, isCommandError, type AppUpdate } from "@/lib/api";

/** Where the update of GTAForge itself stands (docs/updater.md). */
type Phase =
  "idle" | "checking" | "upToDate" | "offline" | "failed" | "found" | "downloading" | "ready";

interface AppUpdateState {
  phase: Phase;
  update: AppUpdate | null;
  /** "Sonra": the window stays closed until the next start. */
  later: boolean;
  setLater: (later: boolean) => void;
  /** At the start, only when the user allows it: checks and downloads. */
  start: () => Promise<void>;
  /** The button in the settings. Downloads too when `auto` is on. */
  check: (auto: boolean) => Promise<void>;
  download: () => Promise<void>;
}

const fresh = { phase: "idle" as Phase, update: null, later: false };

export const useAppUpdate = create<AppUpdateState>()((set, get) => {
  const busy = () => ["checking", "downloading"].includes(get().phase);

  const ask = async (byUser: boolean, download: boolean) => {
    // Once downloaded there is nothing left to ask.
    if (busy() || get().phase === "ready") return;
    set({ phase: "checking" });
    try {
      const answer = await api.appUpdateCheck(byUser);
      if (answer.kind === "found") {
        set({ phase: "found", update: answer.update });
        if (download) await get().download();
      } else {
        set({ phase: answer.kind === "off" ? "idle" : answer.kind, update: null });
      }
    } catch {
      set({ phase: "failed" });
    }
  };

  return {
    ...fresh,
    setLater: (later) => {
      set({ later });
    },
    start: async () => {
      if (get().phase !== "idle") return;
      await ask(false, true);
      // Nobody asked: a failure is not told (it is in the log).
      if (["offline", "failed", "upToDate"].includes(get().phase)) set({ phase: "idle" });
    },
    check: (auto) => ask(true, auto),
    download: async () => {
      const update = get().update;
      if (!update || busy()) return;
      set({ phase: "downloading" });
      try {
        await api.appUpdateDownload(update.version, i18n.language);
        set({ phase: "ready" });
      } catch (e) {
        const offline = isCommandError(e) && e.code === "E_APP_UPDATE_OFFLINE";
        set({ phase: offline ? "offline" : "failed" });
      }
    },
  };
});

/** For tests: as after a fresh start. */
export function resetAppUpdate() {
  useAppUpdate.setState(fresh);
}
