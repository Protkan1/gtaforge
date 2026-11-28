# GTAForge

GTAForge is a one-click mod installer for **GTA V Legacy (PC), story mode only**.
It analyses add-on vehicles and other mod archives, shows a report before it
changes anything, installs everything in one batch, and keeps every change
reversible.

> Mods are for story mode only. Joining GTA Online with a modded game risks a ban.
> GTAForge is not affiliated with Rockstar Games or Take-Two Interactive.

## Repository layout

| Path | What it holds |
|---|---|
| `apps/desktop/` | Tauri 2 app: React + TypeScript UI (`src/`) and a thin Rust shell (`src-tauri/`) |
| `crates/gtaforge-core/` | All app logic, as a plain Rust library with no Tauri dependency |
| `crates/gtaforge-rpf/` | RPF7 archive library written clean-room from public format docs |
| `fixtures/` | Synthetic test data only |
| `docs/` | Architecture, RPF format notes, assumptions, licensing, milestone notes |

## Quick start

See [docs/dev-setup.md](docs/dev-setup.md).

```powershell
cd apps/desktop
npm ci
npx tauri dev
```

## Status

| Milestone | Scope | State |
|---|---|---|
| M0 | Skeleton, CI | done; architecture changed afterwards ([docs/milestones/M0.md](docs/milestones/M0.md)) |
| M1 | Game detection, Doctor, Dependencies screen | done ([docs/milestones/M1.md](docs/milestones/M1.md)) |
| RPF a/b | OPEN read/write; research on registering dlcpacks without editing update.rpf | done, in-game check pending ([docs/rpf-format.md](docs/rpf-format.md)) |
