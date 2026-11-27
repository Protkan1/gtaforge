# Architecture

```
apps/desktop/            React + TS + Vite UI        ── Tauri commands/events ──┐
apps/desktop/src-tauri/  thin Tauri shell (commands.rs, lib.rs)               │
crates/gtaforge-core/    all logic, no Tauri dependency, fully unit-testable ◄┘
        │ JSON-Lines over stdio (docs/protocol.md)
engine/RpfEngine/        C# .NET 10 sidecar for RPF read/write
```

## Why the split

- **Core is a plain library.** Everything that decides what happens to the
  user's game (detection, analysis, plans, journal, rollback) lives in
  `gtaforge-core` and is tested without a window or a game install.
- **The Tauri crate only adapts.** It converts core results/errors into
  serialisable command responses and forwards progress as events.
- **RPF work is out of process.** A crash or hang in RPF code cannot take the UI
  down; the client restarts the engine and fails only the affected calls.

## Current state (M0)

| Area | Where | Notes |
|---|---|---|
| Engine client | `crates/gtaforge-core/src/engine/` | typed commands, id routing, idle timeouts, crash restart with budget |
| Mock engine | `crates/gtaforge-core/src/bin/mock_engine.rs` | test-only double with `debug.*` failure modes |
| Path masking | `crates/gtaforge-core/src/mask.rs` | for bug reports (M1+ uses it) |
| Logging | `crates/gtaforge-core/src/logging.rs` | daily rolling files, 14 kept, `GTAFORGE_LOG` filter |
| App data layout | `crates/gtaforge-core/src/paths.rs` | `%APPDATA%\app.gtaforge.desktop\{logs,cache,backups,gtaforge.sqlite}` |
| Engine | `engine/RpfEngine/` | dispatcher + `ping`, `version`, `debug.progress` |
| UI | `apps/desktop/src/` | 6 screens, persistent safety banner, tr/en i18n, engine status card |

## Planned seams (from the spec)

- `GameEdition` enum + edition-specific layout (M1) — Legacy only for now.
- `GameFs` trait (M1) — real filesystem vs fake game folder in tests.
- `ModHandler` trait (M2+) — one handler per mod type, `detect → analyze → plan`.
- `InstallPlan` + journal + backups (M1/M2) — the only code path allowed to
  modify game files.

## Sidecar packaging

`scripts/build-engine.ps1` publishes `RpfEngine` self-contained, single-file
(`win-x64`) and copies it to `src-tauri/binaries/RpfEngine-<rust-host-triple>.exe`.
Tauri's `externalBin` copies it next to the app exe as `RpfEngine.exe` in both
`tauri dev` and the installer. `GTAFORGE_ENGINE_PATH` overrides the location.
