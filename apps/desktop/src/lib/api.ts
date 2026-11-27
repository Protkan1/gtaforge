// Typed wrappers around the Tauri commands in src-tauri/src/commands.rs.
import { invoke, isTauri } from "@tauri-apps/api/core";

export interface RpfCapabilities {
  readOpen: boolean;
  writeOpen: boolean;
  readEncrypted: boolean;
  writeEncrypted: boolean;
}

export interface GameInfo {
  edition: string;
  build: number;
}

export interface SystemInfo {
  appVersion: string;
  coreVersion: string;
  rpfVersion: string;
  rpfCapabilities: RpfCapabilities;
  /** null until game detection (M1) finds an install. */
  game: GameInfo | null;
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
};

export const SYSTEM_INFO_KEY = ["systemInfo"] as const;
