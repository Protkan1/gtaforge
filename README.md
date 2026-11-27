# GTAForge

One-click mod installer for **GTA V Legacy (PC), story mode only**. It analyses
add-on vehicle and other mod archives, shows a report before touching anything,
installs them in one batch, and keeps every change reversible.

> Mods are for story mode only. Joining GTA Online with a modded game risks a ban.
> GTAForge is not affiliated with Rockstar Games or Take-Two Interactive.

## Repository layout

| Path | What it holds |
|---|---|
| `apps/desktop/` | Tauri 2 app: React + TypeScript UI (`src/`) and a thin Rust shell (`src-tauri/`) |
| `crates/gtaforge-core/` | All logic, as a pure Rust library without Tauri (engine client, and later detection, plans and rollback) |
| `engine/RpfEngine/` | C# .NET 10 sidecar that does RPF read/write, speaking JSON-Lines over stdio |
| `engine/RpfEngine.Tests/` | xUnit tests for the sidecar |
| `fixtures/` | Synthetic test data only |
| `docs/` | Architecture, protocol, assumptions, licensing, milestone notes |
| `scripts/` | Build helpers |

## Quick start

See [docs/dev-setup.md](docs/dev-setup.md).

```powershell
cd apps/desktop
npm ci
npm run engine
npx tauri dev
```

## Status

| Milestone | Scope | State |
|---|---|---|
| M0 | Skeleton: app, sidecar with `ping`, CI | done ([docs/milestones/M0.md](docs/milestones/M0.md)) |
| M1 | Game detection, Doctor, `init` | next (RPF parts blocked on [CodeWalker license](docs/licenses.md)) |
| M2–M7 | see the spec | — |
