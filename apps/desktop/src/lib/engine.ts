// Typed wrappers around the Tauri commands in src-tauri/src/commands.rs.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface EngineStatus {
  running: boolean;
  pid: number | null;
  restarts: number;
}

export interface PingReport {
  pong: boolean;
  engineVersion: string;
  protocolVersion: number;
  expectedProtocolVersion: number;
  protocolMatches: boolean;
  latencyMs: number;
  status: EngineStatus;
}

export interface AppInfo {
  appVersion: string;
  coreVersion: string;
  protocolVersion: number;
}

export interface ProgressEvent {
  task: string;
  progress: number;
  message: string | null;
}

/** Error shape returned by every command (`CommandError` in Rust). */
export interface CommandError {
  code: string;
  message: string;
}

/** Client-side failure with the same `{ code, message }` shape as a Rust error. */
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

/** True when running inside the Tauri webview (false in Vite preview / tests). */
export const inTauri = (): boolean => isTauri();

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri()) {
    throw new CommandFailure("E_NO_TAURI", "Not running inside the desktop app");
  }
  return invoke<T>(cmd, args);
}

export const engine = {
  appInfo: () => call<AppInfo>("app_info"),
  ping: () => call<PingReport>("engine_ping"),
  status: () => call<EngineStatus>("engine_status"),
  restart: () => call<EngineStatus>("engine_restart"),
  selftest: () => call<number>("engine_selftest"),
  onProgress: (handler: (e: ProgressEvent) => void): Promise<UnlistenFn> =>
    inTauri()
      ? listen<ProgressEvent>("engine://progress", (ev) => {
          handler(ev.payload);
        })
      : Promise.resolve(() => undefined),
};
