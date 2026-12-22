# GTAForge — guide for working on this repo

Read this file first. It is enough to start working. Read the documents listed
under "Key documents" when a task touches their area.

## What this is

GTAForge is a Windows desktop app that installs mods for **GTA V Legacy (PC)**,
for **story mode only**. The user drops mod archives in. The app detects each
mod's type and shows a report (conflicts, warnings, planned changes). After
the user confirms, it installs everything in one batch, and every change can be
undone. Target: 100 add-on cars in about 10 minutes instead of about 3 hours.
Nothing aimed at GTA Online is ever built.

The owner writes the specs and approves each milestone. **Talk to the owner in
Turkish.** Code, comments, commit messages and docs are in English.

## Architecture (current)

```
apps/desktop/            React 19 + TypeScript (strict) + Vite + Tailwind 4 + shadcn/ui, i18n tr (default) / en
apps/desktop/src-tauri/  Tauri 2 shell: thin commands (commands.rs), state (lib.rs)
crates/gtaforge-core/    all app logic, no Tauri dependency, fully testable
crates/gtaforge-rpf/     clean-room RPF7 archive library (pure Rust), used by core
data/                    our own data files (dependencies.json), embedded at compile time
docs/                    design notes, decisions, research, milestone notes
fixtures/                synthetic test data only
```

- **Pure Rust plus the web UI.** The C# sidecar (RpfEngine) and CodeWalker were
  **removed after M0**. Do not bring them back.
- Core modules:
  - `game` — edition, `GameFs`, `Registry`, `VersionReader`, discovery
  - `policy` — where GTAForge may write
  - `journal` — transactions, rollback, crash recovery
  - `db` — SQLite with migrations
  - `deps` — required third-party tools
  - `doctor` — environment checks
  - `backup_location` — where backups live, safe move to another disk
  - `disk_usage` — install sizes, disk use view (real vs apparent; hard
    links counted once), last scan cached in the database
  - `dotnet_patch`, `compat_patch` — compatibility patch of legacy SHVDN
    v2 scripts (A42), installed copy only
  - `game_settings` — the game's `settings.xml` (MSAA off for mods that
    ask, A94); the only file outside the game folder GTAForge writes, through
    the journal
  - `mask` — hides personal paths
  - `logging`, `paths`
- **The journal is the only code path that writes into the game folder.** Every
  change is a `journal::Plan`:
  1. policy check
  2. backup
  3. write to a temp file, rename it into place, verify its sha256
  4. record the step in SQLite

  If a step fails, the steps already done are rolled back. Unfinished
  transactions are rolled back at startup. Never write game files any other
  way.
- **Never modify original game files.** Allowed targets are `mods/`, `lml/`,
  `scripts/`, and root `.asi`/`.dll`/`.ini` files. Replacing an existing root
  file needs explicit intent, and protected originals are refused
  (`policy.rs`). If a mod type would need to change an original file, stop and
  ask the owner.
- Refuse all writes while the game is running (`ensure_game_closed`).
- Archives and downloads are untrusted:
  - zip-slip, symlink and size/ratio limits apply (`deps/archive.rs`);
  - nothing from a mod or download is ever executed;
  - dependency installers run only after a sha256 match, and never silently.

## Rules

1. **Coding**
   - `unsafe_code = "forbid"` applies to the whole workspace. Use Windows APIs
     only through safe wrapper crates (`winreg`, `pelite`, `sysinfo`).
   - Clippy warnings are errors.
   - rustfmt (`rustfmt.toml`, edition 2024) is enforced.
   - ESLint (strictTypeChecked) runs with 0 warnings, Prettier is enforced, and
     TypeScript is strict.
2. **Tests**
   - Every feature needs tests.
   - Core code runs against fake game folders and fake registries:
     `MemGameFs` or a tempdir, `FakeRegistry`, `FakeVersionReader`.
   - The UI is tested with Vitest and mocked `@/lib/api`.
   - Write paths need fault-injection tests (see `tests/journal.rs`).
3. **Clean room.** Never read, copy or adapt source code from CodeWalker,
   OpenIV, RageLib, gtautil, SparkIV, ArchiveFix or any other RPF tool,
   including forks and ports. That also covers any other project without a
   license. For `gtaforge-rpf`, use public format **documentation** only (for
   example the gtamods wiki), and list every source in `docs/rpf-format.md`
   with its URL, access date and what was used from it.
4. **NG encryption** (encrypted RPF read/write, key extraction) is out of scope.
   **Do not start any of it without the owner's explicit approval.** If it is
   ever approved:
   - keys come only from the user's own `GTA5.exe`, at runtime;
   - they are cached in AppData, keyed by the exe hash;
   - no key or key-derived table ever goes into the repo or the installer.
5. **No guessing about GTA V formats or behaviour.** Write the assumption into
   `docs/assumptions.md` (next free number) and ask the owner.
6. **No third-party binaries, game files, keys or copyrighted mods** in the repo
   or the installer. Dependencies are handled by metadata only
   (`data/dependencies.json`; rules in `docs/dependencies.md`).
7. **Git**
   - Commit at the end of each logical step.
   - **Push only when the owner explicitly asks, and only after the privacy
     check (rule 9) has passed.** The remote is
     `github.com/Protkan1/gtaforge` (public).
   - **Actions minutes are limited (owner, 2026-12-16).** Do not push after
     every fix. Commit locally; before **every** commit run the full local
     check (cargo fmt, clippy `-D warnings`, workspace tests, typecheck,
     lint, format, Vitest) and the privacy scan. Push in one batch **once a
     day (at the end of the day) or when the owner says "push"**. Docs-only
     pushes run no CI.
   - **Never push straight to `main`.** Push with
     `sh tools/push-via-ci.sh <topic>`. It runs `tools/check-before-push.sh`,
     which copies CI and blocks on any failure, pushes the commit to the
     fixed branch `ci/check` and waits with `gh` for CI there. Only when CI
     is green does it move `main` to the same commit (fast-forward); `main`
     itself runs no CI (same commit, already checked). If CI is red, `main`
     is not touched. CI runs frontend, rustfmt and the RPF tests on Linux
     (minutes count once) and only clippy and the Windows-dependent tests on
     Windows (minutes count twice).
   - **When the minutes are used up** (CI stops; there is a $0 budget, so
     no charge): only with a completely clean local check, push with
     `sh tools/push-via-ci.sh <topic> --no-ci`, which moves `main` by
     fast-forward without CI, and write "CI'sız, yerel kontrol temiz" in the
     commit message (and the milestone note). When the minutes reset (1st of
     the month), run CI once on `main` (workflow_dispatch) to check
     everything pushed that way together.
   - Always push with `--bg` and never wait for CI to finish. Carry on, and
     check the result (`.git/push-via-ci-<topic>.log`) in the next message.
   - Commits use the repo-local identity `Protkan1` with the owner's GitHub
     noreply address (`git config --local`); never the global identity.
   - The license is GPL-3.0-only (`LICENSE`, 2026-12-22); the copyright line
     is "GTAForge contributors", never a real name. A new dependency must be
     compatible with it (`docs/licenses.md`).
8. **Milestones.** Work one milestone at a time. Each one ends with acceptance
   criteria, tests, updated docs, a commit and a manual test list for the
   owner, and then waits for the owner's approval.
9. **Privacy.** None of the owner's personal data goes into git or to GitHub:
   real name, e-mail addresses, Windows user name, machine names, hardware
   details (CPU/GPU/RAM models and sizes), machine-specific paths
   (`C:\Users\...`, the owner's drive layout) and log contents.
   - Test records use placeholders: `<GAME_DIR>`, `<REPO_DIR>`, `<WORK_DIR>`,
     `<BACKUP_DIR>`, `<DOWNLOADS_DIR>`, and "the test machine" for hardware.
     Summarise logs in your own words instead of quoting them.
   - Machine details, real paths and raw logs go to `docs/local/` (ignored by
     git) or stay outside the repo.
   - Test fixtures use made-up names (for example `JDoe`), never the owner's.
   - Before any push: check authors/committers
     (`git log --format='%an %ae %cn %ce' | sort -u`), scan all tracked files
     **and the whole history** for the items above, check `.gitignore`, show
     the owner the result, and push only after the owner approves.

10. **Bug loop.** If a bug is not fixed after two of the owner's game
    tests, do not ask for another test. Close it with a safe rule (block,
    warn or off by default), write the cause and the possible fix into
    `docs/release-blockers.md`, and move on. Before every test, check
    locally first, then ask for one test at most.
11. **Token saving.** Leave broad searches (finding files, words or
    symbols, scanning folders, "where is X used") to the Explore subagent
    (fast, cheap model) and take only its result. Writing code, design
    decisions, debugging and reading one file whose place you already
    know stay with you. When giving the subagent a task, say exactly what
    to look for and how deep to look.

## Commands

Run the commands from the repo root (`<REPO_DIR>`; the real path is in
`docs/local/` if present). Avoid checkout paths that contain an apostrophe;
see `docs/dev-setup.md`.

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p gtaforge-core --test real_system -- --ignored --nocapture   # real machine smoke test
cd apps/desktop; npm ci; npm run typecheck; npm run lint; npm run format:check; npm test
cd apps/desktop; npx tauri dev       # run the app
cd apps/desktop; npx tauri build     # NSIS + MSI in target/release/bundle
```

Disk: `target/` grows (old build outputs). `sh tools/target-size.sh` warns
above 25 GB (also run by `check-before-push.sh`); `--clean` removes
`target/debug/build` and `target/debug/incremental`. Keep incremental builds
on (owner, 2026-12-17).

CI (`.github/workflows/ci.yml`, windows-latest) runs the same checks. It
builds unsigned installers on `v*` tags and on manual runs.

## Key documents

| File | What |
|---|---|
| `docs/architecture.md` | Module map, current state, history |
| `docs/release-blockers.md` | Release blockers ("Yayın öncesi kapatılacaklar"): fixed or cause explained before the first public release; add new items here |
| `docs/assumptions.md` | Every assumption and decision (A1–A147); status D/V/O/X |
| `docs/rpf-format.md` | Clean-room rules, disclosure, sources, RPF roadmap (a)/(b)/(c) |
| `docs/rpf-options.md` | RPF-b research: LML can load dlcpacks and replace gameconfig without touching update.rpf; owner test plan T1–T8 |
| `docs/dependencies.md` | Dependencies screen rules and states |
| `docs/licenses.md` | License decisions; terms checked for each dependency source |
| `docs/game-detection.md` | Edition/build/discovery details (pelite word order!) |
| `docs/updater.md` | Updates of GTAForge itself: on in release builds, signing, how a release reaches users |
| `docs/dev-setup.md` | Toolchain, checks, apostrophe-path issue |
| `docs/milestones/M0.md`, `M1.md` | Acceptance criteria and manual test lists |
| `THIRD_PARTY_NOTICES.md` | What ships in the installer |
| `docs/spec-original.md` | The owner's original spec (Turkish). Later decisions in `docs/` replace parts of it (no C# sidecar / CodeWalker, no `dlclist.xml` / `update.rpf` editing, LML backend). Milestone mapping: `docs/milestones/M2.md` |
| `docs/milestones/M2.md` | Approved M2 plan, later milestones, spec check |
| `docs/roadmap.md` | Every GTA V mod type: supported now?, milestone, detection and target |
| `docs/milestones/M4.md` | M4: map, house, garage, interior mods (approved 2026-12-01, closed 2026-12-03) |
| `docs/handlers.md` | Detection engine, claims, answers, vehicle handler, how to add a handler |
| `docs/compatibility.md` | Game build ↔ mod compatibility (M3.5, done) |
| `docs/milestones/M5.md` | M5 draft: replace and graphics mods via LML, conflicts, ReShade/ENB, M4.5b prep, open questions |
| `docs/milestones/M5c.md` | M5c (closed 2026-12-10): ReShade presets, ReShade as ASI, ENB to backlog |
| `docs/milestones/M6a.md` | M6a (closed 2026-12-14): NaturalVision Evolved install, add-ons, own ReShade build, MSAA / settings (A81–A96); game tests T1–T5 passed |
| `docs/milestones/M6.5.md` | M6.5 (closed 2026-12-20): RAGE Plugin Hook, LSPDFR, callout packs, ELS and ELS cars (A120–A128), known issues |
| `docs/milestones/M7.md` | M7 plan: `.gfpack` + story-mode co-op (RAGECOOP-V), sync research, two-PC tests C1–C7, A86–A88; plan only |
| `docs/milestones/M4.5b.md` | M4.5b: Liberty City V Remix (layouts as one choice, loose packs, EXTRAS add-ons, Garage file groups, A97–A102), owner test list |
| `docs/milestones/M5d.md` | M5d (map part closed 2026-12-12): map and world replacements (ymap/ytyp/ybn, `water.xml`, `paths.rpf` file by file, minimap), Liberty City preparation; shader step open for M6/M7 |

## Current state (2026-11-30)

- **M0** (skeleton, CI) and **M1** (game detection, Doctor, Dependencies screen)
  are done. **RPF-a** (OPEN read/write) is done and verified in the game (A2).
- Owner tests on Legacy 3889 (`docs/manual-tests/`): LML is the default
  backend (T1–T5); GTAForge never downloads, ships or stores LML (licence);
  the user drops the official zip on the Install screen (2026-12-22).
  500 add-on cars load with LML + the community
  gameconfig with `chandlingobject` raised + Heap Adjuster + PLA (T8).
  The car limit is `chandlingobject` (A24, limit-advisor rule).
- Prototypes for M2: `gtaforge-core::vehicle_rename` (conflict renaming),
  `crates/gtaforge-core/examples/stress.rs` (merged packs, journaled
  install/revert).
- **M2 done** (2026-11-30, `docs/milestones/M2.md`, `M2-final.md`): cars
  install in merged LML packs, the gameconfig is managed automatically
  (A32). Only D3 + E5 (reset everything) are left to the owner.
- **M3 (script mods) done** (2026-11-30): plan and the owner's answers in
  `docs/milestones/M3.md` (3.1–3.5 done: PE facts, script handler, needs,
  checks, install / removal; SHVDN per build: A33; `.asi` data folders: A34), test archives
  in `docs/manual-tests/M3-materials.md`, owner test list
  `docs/manual-tests/M3-scripts.md`.
- **M3.5 (compatibility) done** (2026-11-30, `docs/milestones/M3.5.md`):
  labels, tick boxes, re-check of installed mods, disable / enable, pack
  references as a warning (A35); owner tests K1–K7 passed. **M4** (map,
  house, garage, interior mods) approved 2026-12-01, **closed 2026-12-03**
  (`docs/milestones/M4.md`). **M4.5a** (large / multi-part mods, movable
  store, hard links, A44–A49) **closed 2026-12-04**
  (`docs/milestones/M4.5.md` section 9); M4.5b (replacements of a port,
  minimap) after M5. Crash test A36 closed as not
  reproducible; its safety rule stays (`docs/manual-tests/A36-palisade.md`). Push only with
  `sh tools/push-via-ci.sh <topic>` (rule 7).
- Open items for the owner: A18 (compression default), A19 (resources of
  16 MiB or more, no sample yet), A20 (sources derived from CodeWalker).
