# Developer setup (Windows)

Check the repo out to a short path that contains no apostrophe, for example
`C:\src\gtaforge` (see "Known issue" below).

## Before every push

Push with `sh tools/push-via-ci.sh <topic>` (never straight to `main`,
CLAUDE.md rule 7), after the privacy check. It first runs
`sh tools/check-before-push.sh`, which:

- refuses uncommitted changes to tracked files and untracked source files
  (a commit that left out one file once broke CI while the working tree
  built fine);
- runs CI's commands with CI's flags: `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, and the frontend typecheck, lint, format check
  and tests;
- runs the Rust tests with `TEMP`/`TMP` set to a short 8.3 path, as on CI
  (`C:\Users\RUNNER~1\…`), and three times in a row, because the test
  binaries run tests in parallel and a race or memory bug may show only now
  and then (`CHECK_RUNS=1` for a quick run).

Then the script pushes the commit to `ci/<topic>`, waits for CI there with
`gh`, and only on green moves `main` to the same commit and deletes the
branch.

CI's TEMP is an 8.3 short path: tests must not compare a path they built
with one the system returns without canonicalising both.

## Toolchain

| Tool | Version | Check |
|---|---|---|
| Rust | stable (MSVC), 1.90+ | `rustc --version` |
| MSVC Build Tools | VS 2022 "Desktop development with C++" / VCTools + Windows 10/11 SDK | `link.exe` under `VC\Tools\MSVC\*\bin\Hostx64\x64` |
| Node.js | 24 LTS | `node --version` |
| WebView2 | Evergreen runtime (ships with Windows 11) | — |

## First build

```powershell
cd apps/desktop
npm ci
npx tauri dev                        # app with hot reload
```

## Checks (same as CI)

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd apps/desktop; npm run typecheck; npm run lint; npm run format:check; npm test
```

## Disk use of `target/`

Debug builds keep line tables only for our crates and no debug info for
dependencies (`[profile.dev]` in `Cargo.toml`; behaviour is unchanged).
`target/` still grows with every toolchain update, dependency change and
test binary. Run `cargo clean` now and then (for example after a Rust
update, or when `target/` passes about 20 GB); the next build takes longer
once.

## Known issue: apostrophe in the checkout path

`tauri-winres` writes the icon path into `resource.rc` with `'` escaped as `\'`,
and RC.EXE cannot open that path. If the repo is in a folder such as
`D:\Jane's files\...`, you have two options:

- **Preferred:** move or clone the repo to a path without `'`, for example
  `C:\src\gtaforge`.
- **Alternative:** keep the location and point the Cargo target dir somewhere
  clean. `build.rs` then copies the icon into `OUT_DIR`:

  ```powershell
  [Environment]::SetEnvironmentVariable('CARGO_TARGET_DIR', 'C:\src\gtaforge-target', 'User')
  ```

  Restart the terminal afterwards. Bundles then end up in
  `C:\src\gtaforge-target\release\bundle\`.

## Dev server lock (Vite 8)

`npm run dev` (and so `npx tauri dev`) runs `vite --bypass-lock`. Vite 8
writes a lock with its PID to `node_modules/.vite/lock/` and refuses a
second dev server while that PID is alive. When the dev server is killed
hard (closing `tauri dev` on Windows), the lock stays; once Windows reuses
the PID for a system process whose start time cannot be read (seen with
`TiWorker`), Vite cannot tell it is stale and refuses to start ("Found
another Vite dev process"). The lock adds nothing here: `strictPort: true`
on port 1420 (`vite.config.ts`) already refuses a second server ("Port 1420
is already in use"). If an old Vite ever shows the message, deleting the
files in `node_modules/.vite/lock/` is safe when nothing listens on 1420.

**White window in dev mode (fixed 2026-12-13).** Without the lock, a second
Vite (a second `tauri dev`, `npm run dev` or `vite --force`) rewrote
`node_modules/.vite/deps` while it started and only then failed on the busy
port. The running app still pointed at the old files, so after a reload its
window stayed white until Ctrl+Shift+R. `npm run dev` now runs
`scripts/dev-guard.mjs` first: when port 1420 is taken it stops before Vite
starts and changes nothing; otherwise it clears the stale lock. The
production build has no Vite and loads its files from the app itself; a
`RootBoundary` in `App.tsx` shows a reload button instead of a blank window
on any UI error.

## Starting the app for a test

```sh
sh tools/start-app.sh [log file]
```

Starts `npx tauri dev` in the background and waits at most 2 minutes for the
app's own "GTAForge starting" log line (colour codes removed). A running app
or dev server is reported and left alone.

## Useful env vars

| Var | Effect |
|---|---|
| `GTAFORGE_LOG` | tracing filter, e.g. `debug` or `info,gtaforge_core=trace` |
