# Manual tests on the owner's machine

Results of tests the owner runs in the real game. Test plans live in
`docs/rpf-options.md` (T1–T8) and `docs/assumptions.md` (A2, A19).
Third-party files used here (LML, Menyoo, add-on cars) stay outside the repo:
downloads in `<DOWNLOADS_DIR>`, unpacked copies in `<WORK_DIR>`, game-folder
backups in `<BACKUP_DIR>` (all outside the repo; actual paths are in
`docs/local/`, which is not in git). `<GAME_DIR>` is the Legacy game folder.

| Test | Result | File |
|---|---|---|
| T1 — install LML | PASS 2026-11-28 | [T1-lml-install.md](T1-lml-install.md) |
| T2 — `dlc.rpf` via `<DlcRpf>` | PASS 2026-11-29 | [T2-lml-dlcrpf.md](T2-lml-dlcrpf.md) |
| T5 — T2 without OpenIV.asi | PASS (answered by T2) | [T2-lml-dlcrpf.md](T2-lml-dlcrpf.md) |
| T3 — loose files via `<StreamingFiles>`/`<DataFiles>` | PASS 2026-11-29 | [T3-lml-loose.md](T3-lml-loose.md) |
| A2 — GTAForge-built OPEN `dlc.rpf` (stored + deflate) | PASS 2026-11-29 | [A2-gtaforge-dlcrpf.md](A2-gtaforge-dlcrpf.md) |
| T4/T8 — limit mods and many add-on cars | DONE 2026-11-29: limit is `chandlingobject` |  [T4-T8-limits.md](T4-T8-limits.md) |
| M2 e2e — install five real cars with the app, play, remove | **passed** 2026-11-29 | [M2-e2e-first.md](M2-e2e-first.md) |
| T9 — GTAForge gameconfig takes over from the community mod and gives it back | PASSED | [T9-gameconfig.md](T9-gameconfig.md) |
| M2 final list — 100 cars, conflicts, variants, unknown files, export, undo | pending | [M2-final.md](M2-final.md) |
| M4.5a — large and multi-part mods, movable store, hard links, LSV water | PASSED 2026-12-04 (Claude L3–L9, owner L1–L2, dialog, W1–W2, byte-progress re-test) | [M4.5a.md](M4.5a.md) |
| A19 — resources of 16 MiB or more | open: no sample in this car | [A2-gtaforge-dlcrpf.md](A2-gtaforge-dlcrpf.md) |

## Follow-ups for M2 (owner's notes)

- **Pre-install report: "display name text missing".** Warn when a car's
  `gameName` / `vehicleMakeName` have no text in the pack (no GXT2 / the
  `americandlc.rpf` that `dlctext.meta` points to is absent). The game then
  shows only the class (", SUVs").
- **Research later (no code yet):** can GTAForge fill in a missing name
  automatically, e.g. by adding a text entry through LML? Unknown; needs a
  documented LML mechanism or format notes first (rule 5).
- Also worth a warning: `content.xml` lists files the pack does not contain
  (here `carcols.meta`, `americandlc.rpf`), and reused base-game audio
  (`audioNameHash`).
- On uninstall, remove the mod's entry from `lml\mods.xml` (LML keeps stale
  entries). Implemented as `gtaforge-core::lml::prune_mods_xml`; on the test
  machine 552 stale entries left by the stress test were removed through the
  journal (2026-11-29); the game then reached Story Mode normally with LML
  reading the pruned file (verified by the owner).
- **Limit advisor (owner decision 2026-11-29).** No fixed car limit. GTAForge
  tracks, for the installed set: number of add-on cars, their total size, and
  the number of RPF archives the game will open (per pack: `dlc.rpf` plus
  each nested `.rpf`), compared with the Packfile Limit Adjuster setting and
  the gameconfig `ArchiveCount` (and other pools once T8 shows which one
  binds). When a value gets close, it raises the setting itself (journaled,
  reversible) or tells the user what to install. Data:
  [T4-T8-limits.md](T4-T8-limits.md).
- **Merged add-on packs (owner design decision 2026-11-29).** With many
  cars, GTAForge puts them into merged packs automatically (several cars per
  `dlc.rpf`, each car's `.meta` in `common/data/<car>/`, one shared
  `vehicles.rpf`; prototype: `stress build-merged`). Cars per pack and the
  threshold for merging are set from tests. Removing one car rebuilds its
  pack without that car (journaled). Reason: 400 cars load in ~30 s as 40
  packs vs ~1 min 52 s as 400 packs (T8), and merged packs open far fewer
  archives. Merging does not raise the car-count limit (T8: 500 crashed both
  ways); that limit comes from a gameconfig pool (being identified).
| M5 R1–R4 — LML replacements by hand (name only, patchday copy, data file, two mods) | PASS 2026-12-05 | [M5-R.md](M5-R.md) |
| M5a — replace mods (vehicle, weapon, ped), conflicts, which mod is used, removal | open | [M5a.md](M5a.md) |
