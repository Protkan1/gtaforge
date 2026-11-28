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
  - `mods_folder` — prepares `mods/update/update.rpf`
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
   - **Never push**; the owner pushes. The remote is
     `github.com/Protkan1/gtaforge` (private).
   - There is no LICENSE file on purpose, because the repo is private.
8. **Milestones.** Work one milestone at a time. Each one ends with acceptance
   criteria, tests, updated docs, a commit and a manual test list for the
   owner, and then waits for the owner's approval.

## Commands

The working copy is `<REPO_DIR>`. Avoid paths that contain an apostrophe;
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

CI (`.github/workflows/ci.yml`, windows-latest) runs the same checks. It
builds unsigned installers on `v*` tags and on manual runs.

## Key documents

| File | What |
|---|---|
| `docs/architecture.md` | Module map, current state, history |
| `docs/assumptions.md` | Every assumption and decision (A1–A14); status D/V/O/X |
| `docs/rpf-format.md` | Clean-room rules, disclosure, sources, RPF roadmap (a)/(b)/(c) |
| `docs/rpf-options.md` | RPF-b research: LML can load dlcpacks and replace gameconfig without touching update.rpf; owner test plan T1–T8 |
| `docs/dependencies.md` | Dependencies screen rules and states |
| `docs/licenses.md` | License decisions; terms checked for each dependency source |
| `docs/game-detection.md` | Edition/build/discovery details (pelite word order!) |
| `docs/dev-setup.md` | Toolchain, checks, apostrophe-path issue |
| `docs/milestones/M0.md`, `M1.md` | Acceptance criteria and manual test lists |
| `THIRD_PARTY_NOTICES.md` | What ships in the installer |
| Original spec | In the owner's first message, not in the repo. Milestones M0–M7 are summarised in `README.md` and in each `docs/milestones/*.md` |

## Current state (2026-11-28)

- **M0** (skeleton, CI) and **M1** (game detection, Doctor, Dependencies screen)
  are done.
- **RPF-b** research is done; the owner decides about the LML backend after
  running tests T1–T8.
- **RPF-a is next**, in a new clean-room session:
  - Scope: RPF7 **OPEN** (unencrypted) read and write in `crates/gtaforge-rpf`.
    That covers nested RPFs, binary and resource entries, compression,
    round-trip tests and corrupt-input tests (no panics on untrusted bytes).
  - Write it only from public documentation, and record every source in
    `docs/rpf-format.md`.
  - Turn on `capabilities().read_open` / `write_open` only once the tests pass.
  - NG stays off.
- Open items for the owner:
  - decide on the LML backend;
  - pin hashes for LML and Script Hook V, and record LML's file layout (A13);
  - say whether the HeapAdjuster/PLA hashes match (A14);
  - OpenIV terms are not checked yet.
