# Developer setup (Windows)

## Toolchain

| Tool | Version | Check |
|---|---|---|
| Rust | stable (MSVC), 1.90+ | `rustc --version` |
| MSVC Build Tools | VS 2022 "Desktop development with C++" / VCTools + Windows 10/11 SDK | `link.exe` under `VC\Tools\MSVC\*\bin\Hostx64\x64` |
| .NET SDK | **10.0.404** (pinned in `global.json`, roll-forward disabled) | `dotnet --version` from the repo root |
| Node.js | 24 LTS | `node --version` |
| WebView2 | Evergreen runtime (ships with Windows 11) | — |

## First build

```powershell
git submodule update --init          # optional: CodeWalker reference only (see docs/licenses.md)
cd apps/desktop
npm ci
npm run engine                       # publishes RpfEngine → src-tauri/binaries/
npx tauri dev                        # app with hot reload
```

`npm run engine` must run before any `cargo build` of the desktop crate.
`tauri-build` checks that the `externalBin` sidecar exists.

## Checks (same as CI)

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
$env:GTAFORGE_ENGINE_EXE = (Resolve-Path apps/desktop/src-tauri/binaries/RpfEngine-x86_64-pc-windows-msvc.exe).Path
cargo test --workspace
dotnet format engine/RpfEngine.slnx --verify-no-changes
dotnet test --solution engine/RpfEngine.slnx
cd apps/desktop; npm run typecheck; npm run lint; npm run format:check; npm test
```

`tests/real_engine.rs` runs only when `GTAFORGE_ENGINE_EXE` is set. Otherwise
it prints "skipping" and passes.

## Known issue: apostrophe in the checkout path

`tauri-winres` writes the icon path into `resource.rc` with `'` escaped as `\'`,
and RC.EXE cannot open that path. If the repo lives in a folder like
`D:\Jane's files\...`:

- **Simplest:** move or clone the repo to a path without `'`, for example `<REPO_DIR>`.
- **Or:** keep it where it is and point the Cargo target dir somewhere clean.
  `build.rs` then copies the icon into `OUT_DIR`:

  ```powershell
  [Environment]::SetEnvironmentVariable('CARGO_TARGET_DIR', '<TARGET_DIR>', 'User')
  ```

  Restart the terminal afterwards. Bundles then land in
  `<TARGET_DIR>\release\bundle\`.

## Useful env vars

| Var | Effect |
|---|---|
| `GTAFORGE_LOG` | tracing filter, for example `debug` or `info,engine=trace` |
| `GTAFORGE_ENGINE_PATH` | use a different engine exe at runtime |
| `GTAFORGE_ENGINE_EXE` | enables the real-engine Rust tests |
