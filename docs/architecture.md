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
| RPF library | `crates/gtaforge-rpf/` | RPF7 OPEN read/write (RPF-a, 2026-11-28): `format` (header, 16-byte entries), `reader` (`Archive`: list, find, read, nested archives, `extract_all`, bounded by `Limits`), `builder` (`Builder`: from memory or a folder tree, nested archives, optional raw DEFLATE). `read_open`/`write_open` on; encrypted off. Tests: `tests/roundtrip.rs`, `tests/corrupt.rs` |
| Game detection | `crates/gtaforge-core/src/game/` | `GameEdition`/`EditionLayout`, `GameFs`, `Registry`, `VersionReader`, VDF parser, Steam/Epic/Rockstar discovery (`docs/game-detection.md`) |
| Write policy | `crates/gtaforge-core/src/policy.rs` | which game paths may be written; protected original files |
| Journal | `crates/gtaforge-core/src/journal.rs` | **the only code that writes into the game folder**: validate-all → backup → tmp + rename → verify → record; rollback, crash recovery, revert |
| Database | `crates/gtaforge-core/src/db.rs` | SQLite schema v1 (`meta`, `tx`, `tx_step`, `tx_dir`, `installed_dep`) with migrations |
| Dependencies | `crates/gtaforge-core/src/deps/` | manifest (`data/dependencies.json`), status, safe zip extraction, verified download, journaled install/uninstall (`docs/dependencies.md`) |
| Doctor | `crates/gtaforge-core/src/doctor.rs` | environment checks with i18n codes and fix actions; build-change tracking |
| mods folder | `crates/gtaforge-core/src/mods_folder.rs` | copy `update.rpf` → `mods/update/update.rpf` (OpenIV backend) |
| Path masking | `crates/gtaforge-core/src/mask.rs` | used by bug reports |
| Logging | `crates/gtaforge-core/src/logging.rs` | daily rolling files, 14 kept, `GTAFORGE_LOG` filter |
| App data layout | `crates/gtaforge-core/src/paths.rs` | `%APPDATA%\app.gtaforge.desktop\{logs,cache,backups,gtaforge.sqlite}` |
| Shell | `apps/desktop/src-tauri/src/commands.rs` | thin commands; blocking work in `spawn_blocking`; writes refused while the game runs |
| UI | `apps/desktop/src/` | Doctor (game picker, checks, Dependencies tab), safety and build-change banners, first-run redirect, tr/en |

## Planned seams (from the spec)

- **M2+:** a `ModHandler` trait, one handler per mod type, each following
  `detect → analyze → plan`. A plan becomes a `journal::Plan`.
- **Install backend:** LML (`lml/<mod>/install.xml`) or the OpenIV `mods/`
  folder, as decided in `docs/rpf-options.md`.
- **M2 (approved):** see `docs/milestones/M2.md`: intake → `ModTree` →
  handlers → resolver → report → one journal transaction; merged packs and
  the limit advisor for vehicles.
- **Long-running work:** runs in `spawn_blocking` with progress events. A
  cancellation token is added together with the first batch install (M2).

## History

- **M0** shipped a C# .NET sidecar (`RpfEngine`) built on CodeWalker, speaking
  JSON-Lines over stdio.
- **After M0, by owner decision,** the sidecar, CodeWalker and every reference to
  them were removed. The RPF library is written from scratch, clean-room, in Rust.
  See git history before the commit "Remove C# sidecar and CodeWalker".
