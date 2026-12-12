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
| Database | `crates/gtaforge-core/src/db.rs` | SQLite with migrations, schema v6: `meta`, `tx`, `tx_step` (put / remove / rmdir / mkdir), `tx_dir`, `installed_dep`, `installed_mod`, `installed_part`, `gf_pack`, `mod_answer`, `gf_gameconfig` |
| Intake | `crates/gtaforge-core/src/intake.rs` | folders, zip, 7z, rar; nested archives; size/ratio/zip-slip limits; cancel; retry of briefly locked files. RAR (the UnRAR C++ library) runs in a child process, the app's own exe with `--gtaforge-rar-worker` (`intake/rar_worker.rs`): a crash there fails the import, not the app |
| Mod tree | `crates/gtaforge-core/src/modtree.rs` | imported files with sniffed kinds (RPF, resource, XML root, PE, text, image) |
| Detection engine | `crates/gtaforge-core/src/engine.rs`, `handlers/` | `Handler` trait → claims (score, evidence, warnings, infos, question, blocker, detail); resolver for overlaps, unclaimed files, readmes (`docs/handlers.md`) |
| Answers | `crates/gtaforge-core/src/answers.rs` | the user's answers per mod: variants, conflict choices, manual mappings |
| Conflicts | `crates/gtaforge-core/src/conflicts.rs` | model / txd / handling names, carcols ids, A19 pack names; suggestions; the user's choice (skip, own name) |
| Vehicle packs | `crates/gtaforge-core/src/vehicle_pack.rs`, `vehicle_rename.rs` | merged packs `gfvehNNN` (10 cars), content.xml / setup2.xml, renames |
| Install | `crates/gtaforge-core/src/mod_install.rs` | batch install, per-mod removal (packs rebuilt), manual mappings (A30), orphan folders, last install, usage for the advisor |
| Limits | `crates/gtaforge-core/src/limits.rs`, `gameconfig.rs`, `data/limits.json` | limit advisor (A24, A31); GTAForge's own gameconfig LML mod, managed automatically with every car install / removal, other gameconfig mods disabled in the same transaction and given back on removal (A32) |
| Presentation | `crates/gtaforge-core/src/presentation.rs` | readable names, GXT2 display names (A28), thumbnails with decode limits |
| Dependencies | `crates/gtaforge-core/src/deps/` | manifest (`data/dependencies.json`), status, safe zip extraction, verified download, journaled install/uninstall (`docs/dependencies.md`) |
| Doctor | `crates/gtaforge-core/src/doctor.rs` | environment checks with i18n codes and fix actions; build-change tracking |
| Backup location | `crates/gtaforge-core/src/backup_location.rs` | where the journal backs up (default AppData or the user's folder, `meta.backup_dir`); crash-safe move (copy + verify, switch, delete; `resume` at startup before journal recovery; the journal refuses writes while a move is recorded); free-space check and suggestion (A43) |
| Disk usage | `crates/gtaforge-core/src/disk_usage.rs` | install size of a mod (files of its installable parts; shown in the report and kept as the Garage size for new installs; mods installed earlier keep their old size, the whole unpacked tree); disk use view: each installed mod's game files (latest committed writer of each path; a batch transaction shared by the mods' sizes), grouped by part kind, plus the store, backups and the game's `lml` folder (overlaps the mods, not in the total). Real use counts a file the journal hard-linked from the store (`store_link`) once, in the store; apparent size counts it twice. A scan is cached in `meta.disk_usage`; only Refresh scans again (owner, 2026-12-12) |
| Compatibility patch | `crates/gtaforge-core/src/dotnet_patch.rs`, `compat_patch.rs` | A42: renames the legacy `ScriptHookVDotNet` reference of SHVDN v2 script DLLs to `ScriptHookVDotNet2` (2.8.0.0 below 2.9) in the installed copy only; offered on the SHVDN 3.7 nightly layout, default no, refusals (signed, mixed-mode, heap limit…), re-read check, `noPatch` data; installed through the journal |
| mods folder | `crates/gtaforge-core/src/mods_folder.rs` | copy `update.rpf` → `mods/update/update.rpf` (OpenIV backend) |
| Path masking | `crates/gtaforge-core/src/mask.rs` | used by bug reports |
| Logging | `crates/gtaforge-core/src/logging.rs` | daily rolling files, 14 kept, `GTAFORGE_LOG` filter |
| App data layout | `crates/gtaforge-core/src/paths.rs` | `%APPDATA%\app.gtaforge.desktop\{logs,cache,backups,gtaforge.sqlite}` |
| Shell | `apps/desktop/src-tauri/src/commands.rs` | thin commands; blocking work in `spawn_blocking`; writes refused while the game runs |
| UI | `apps/desktop/src/` | "Night garage" design (dark only, Archivo, Motion): Install (drop zone, analysis strip, manifest report with answers / conflict choices / mapping screen, export, shutter), Garage (grid / list, details, removal), Doctor (checks with clean-up and gameconfig actions, Dependencies tab), Settings (rollback, reduce animations), tr/en |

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
