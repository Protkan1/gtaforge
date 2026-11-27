# Architecture

```
apps/desktop/            React + TS + Vite UI      ── Tauri commands/events ──┐
apps/desktop/src-tauri/  thin Tauri shell (commands.rs, lib.rs)             │
crates/gtaforge-core/    all app logic, no Tauri dependency               ◄─┘
        │ (Rust dependency)
crates/gtaforge-rpf/     clean-room RPF7 archive library, no Tauri dependency
```

Everything is Rust plus the web UI. There is no sidecar process. The C# engine
from M0 was removed after M0 (see "History" below).

## Why it is split this way

- **`gtaforge-rpf` handles the archive format only.** It reads and writes RPF7
  and knows nothing about mods, games or the UI. That keeps the clean-room
  boundary easy to audit (`docs/rpf-format.md`).
- **`gtaforge-core` holds all the decisions.** Detection, analysis, install plans,
  the journal and rollback live here. Everything is tested against a fake game
  folder, without a window.
- **The Tauri crate only adapts.** It turns core results and errors into
  serialisable command responses and forwards progress as events.
- **`unsafe_code = "forbid"` for the whole workspace.** Windows APIs (registry,
  file version info, processes) are used only through safe wrapper crates.

## Current state

| Area | Where | Notes |
|---|---|---|
| RPF library | `crates/gtaforge-rpf/` | skeleton: version and capability flags (all off) |
| Path masking | `crates/gtaforge-core/src/mask.rs` | used by bug reports (M1+) |
| Logging | `crates/gtaforge-core/src/logging.rs` | daily rolling files, 14 kept, `GTAFORGE_LOG` filter |
| App data layout | `crates/gtaforge-core/src/paths.rs` | `%APPDATA%\app.gtaforge.desktop\{logs,cache,backups,gtaforge.sqlite}` |
| UI | `apps/desktop/src/` | 6 screens, persistent safety banner, tr/en i18n, RPF library + game build card |

## Planned seams (from the spec)

- **M1:** a `GameEdition` enum with an edition-specific layout (Legacy only for now).
- **M1:** a `GameFs` trait, so code runs against the real filesystem or a fake game folder in tests.
- **M2+:** a `ModHandler` trait, one handler per mod type, each following `detect → analyze → plan`.
- **M1/M2:** `InstallPlan` + journal + backups. This is the only code path allowed to modify game files.
- **Long-running work:** runs on a worker thread (`tauri::async_runtime::spawn_blocking`).
  It reports progress through a callback that the shell forwards as events, and
  takes a cancellation token so the user can cancel safely.

## History

- **M0** shipped a C# .NET sidecar (`RpfEngine`) built on CodeWalker, speaking
  JSON-Lines over stdio.
- **After M0, by owner decision,** the sidecar, CodeWalker and every reference to
  them were removed. The RPF library is written from scratch, clean-room, in Rust.
  See git history before the commit "Remove C# sidecar and CodeWalker".
