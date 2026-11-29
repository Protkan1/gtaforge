// Typed wrappers around the Tauri commands in src-tauri/src/commands.rs.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface RpfCapabilities {
  readOpen: boolean;
  writeOpen: boolean;
  readEncrypted: boolean;
  writeEncrypted: boolean;
}

export type GameEdition = "legacy" | "enhanced";
export type InstallSource = "steam" | "epic" | "rockstar" | "manual";

export interface FileVersion {
  major: number;
  minor: number;
  build: number;
  revision: number;
}

export interface GameInstall {
  root: string;
  edition: GameEdition;
  sources: InstallSource[];
  exeVersion: FileVersion | null;
  build: number | null;
}

export interface SystemInfo {
  appVersion: string;
  coreVersion: string;
  rpfVersion: string;
  rpfCapabilities: RpfCapabilities;
  game: GameInstall | null;
  buildChange: { from: number; to: number } | null;
}

export type Severity = "ok" | "info" | "warning" | "error";
export type Fix = "closeGame" | "openDependencies" | "prepareModsFolder" | "acknowledgeBuildChange";

export interface Check {
  id: string;
  code: string;
  severity: Severity;
  params: Record<string, string>;
  fix: Fix | null;
}

export interface DoctorReport {
  game: GameInstall | null;
  checks: Check[];
}

export type DepState = "installed" | "missing" | "outdated" | "incompatible" | "unverified";
export type DepReason =
  "detectUnverified" | "buildNotListed" | "shvdnTooOld" | "shvBuildMismatch" | "newerRelease";

export interface DepStatus {
  id: string;
  name: string;
  requirement: "required" | "optional";
  requirementNote: string;
  officialPage: string;
  installKind: "copyFiles" | "ownInstaller" | "pageOnly";
  state: DepState;
  reasons: DepReason[];
  detectedFiles: string[];
  installedVersion: string | null;
  installedByGtaforge: boolean;
  latestVersion: string | null;
  canDownload: boolean;
  canInstallFromFile: boolean;
  canUninstall: boolean;
  manualGuide: boolean;
  privacyNote: boolean;
}

export interface Preview {
  depId: string;
  version: string;
  sha256: string;
  items: { path: string; replaces: boolean }[];
  runsInstaller: boolean;
}

export interface InstallOutcome {
  txId: string | null;
  launchedInstaller: boolean;
}

export interface FirstRun {
  hasGame: boolean;
  missingRequired: string[];
  showDependencies: boolean;
}

export interface DownloadProgress {
  id: string;
  received: number;
  total: number | null;
}

/** Error shape returned by every command (`CommandError` in Rust). */
export interface CommandError {
  code: string;
  message: string;
}

/** A failure on the client side, using the same `{ code, message }` shape as a Rust error. */
export class CommandFailure extends Error implements CommandError {
  constructor(
    public readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = "CommandFailure";
  }
}

export function isCommandError(e: unknown): e is CommandError {
  return (
    typeof e === "object" &&
    e !== null &&
    typeof (e as Record<string, unknown>).code === "string" &&
    typeof (e as Record<string, unknown>).message === "string"
  );
}

/** True inside the Tauri webview; false in Vite preview and in tests. */
export const inTauri = (): boolean => isTauri();

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri()) {
    throw new CommandFailure("E_NO_TAURI", "Not running inside the desktop app");
  }
  return invoke<T>(cmd, args);
}

export const api = {
  systemInfo: () => call<SystemInfo>("system_info"),
  detectGames: () => call<GameInstall[]>("detect_games"),
  selectGame: (root: string) => call<GameInstall>("select_game", { root }),
  pickGameFolder: () => call<GameInstall | null>("pick_game_folder"),
  doctorRun: () => call<DoctorReport>("doctor_run"),
  ackBuildChange: () => call<null>("ack_build_change"),
  prepareModsFolder: () => call<string>("prepare_mods_folder"),
  depsStatus: () => call<DepStatus[]>("deps_status"),
  depsOpenPage: (id: string) => call<null>("deps_open_page", { id }),
  openGameFolder: () => call<null>("open_game_folder"),
  depsDownload: (id: string) => call<Preview>("deps_download", { id }),
  depsPickFile: (id: string) => call<Preview | null>("deps_pick_file", { id }),
  depsConfirmInstall: (id: string) => call<InstallOutcome>("deps_confirm_install", { id }),
  depsCancel: (id: string) => call<null>("deps_cancel", { id }),
  depsUninstall: (id: string) => call<string>("deps_uninstall", { id }),
  firstRunCheck: () => call<FirstRun>("first_run_check"),
  dismissDepsPrompt: () => call<null>("dismiss_deps_prompt"),
  onDownloadProgress: (handler: (p: DownloadProgress) => void): Promise<UnlistenFn> =>
    inTauri()
      ? listen<DownloadProgress>("deps://progress", (ev) => {
          handler(ev.payload);
        })
      : Promise.resolve(() => undefined),
};

export const QK = {
  systemInfo: ["systemInfo"] as const,
  games: ["games"] as const,
  doctor: ["doctor"] as const,
  deps: ["deps"] as const,
  firstRun: ["firstRun"] as const,
};

export const SYSTEM_INFO_KEY = QK.systemInfo;
