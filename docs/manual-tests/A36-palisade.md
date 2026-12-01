# A36 — crash after spawning one car: A/B/C test (owner)

Test packs (made by Claude, outside the game folder):
`<WORK_DIR>\palisade-ab\`

- `a_original\palisade_ab_a\`: the mod's own `dlc.rpf`, unchanged, with
  an LML `install.xml`.
- `c_fixed\palisade_ab_c\`: the same pack, with one line of
  `vehicles.meta` changed: `coverBoundOffsets` `palisade26_COVER_OFFSET_INFO`
  → `DOMINATOR_COVER_OFFSET_INFO` (every other file is byte-identical).

Game closed for every copy / delete step. Only one copy of the car may be
loaded at a time.

| # | Do | Expect / write down |
|---|---|---|
| P0 | GTAForge → Garage → Palisade → "Geçici olarak devre dışı bırak" | The car leaves GTAForge's pack |
| P1 (A) | Copy the folder `palisade_ab_a` into `<GAME_DIR>\lml\`; open LML's mod manager once if it does not list new folders by itself; Story Mode; spawn `palisade26`, wait 30 s, drive a bit | Crash or not? |
| P2 | Game closed: delete `<GAME_DIR>\lml\palisade_ab_a` | |
| P3 (C) | Copy `palisade_ab_c` into `<GAME_DIR>\lml\`; Story Mode; spawn `palisade26`, wait 30 s, drive a bit | Crash or not? |
| P4 | Game closed: delete `<GAME_DIR>\lml\palisade_ab_c`; GTAForge → Garage → Palisade → "Etkinleştir" | Back to the state before the test |

Reading the results:
- A crashes, C does not → the undefined cover name is the cause (A36 → V).
- A and C both crash → the mod itself, some other reason (model / textures);
  our merged pack is not the cause.
- A does not crash → the merged pack is involved: tell Claude, next test
  moves the car alone into its own GTAForge pack.

(B, the merged pack, is the crash you already saw twice.)

## Results and next steps (2026-12-01)

- **A (original pack alone): no crash** (owner). C dropped.
- B1: `<WORK_DIR>\palisade-ab\b1\palisade_ab_b1\` (the car through
  GTAForge's merge code, alone). B2: `…\b2\palisade_ab_b2\` (B1 with only
  the layouts entry first). Claude installs and removes them through the
  journal (`stress install` / `revert`, state in `<WORK_DIR>\palisade-ab\state`);
  only one Palisade pack is in the game at a time; GTAForge's own
  Palisade stays disabled.
- **B1: no crash** (owner). B2 dropped.
- T1 (`…\t1\palisade_ab_t1\`): the car + two extra copies of its
  `vehiclelayouts.meta`, one pack. T2 (`…\t2\palisade_ab_t2\`): the car +
  `avantcps` → `abavant` + `waldlc` → `abwald`. Built with
  `stress multi-pack` (GTAForge's merge and rename code).
- **T1: no crash** (owner). T2 installed next.
- **T2: no crash** (owner). T3 (`stress multi-pack` with `kit=1254>1299`)
  installed next.
- **T3: no crash** (owner). T4 = the crashing pack byte for byte from the
  journal backup, after the owner disabled `avantcps`, `bcps`, `m3g80`,
  `waldlc` in the Garage; installed as `lml\gtaforge_gfveh001_t4\`.
- **T4: no crash** (owner; all five cars driven). Next T5: the evening's
  state from the backups (folder name, `install.xml`, LML load order).
- **T5: no crash** (owner): the crash evening restored from the backups.
- **Closed: not reproducible.** Test packs reverted through the journal,
  stale `mods.xml` entries pruned; the safety rule stays.
- The car has a front plate (Menyoo) but no rear plate, also from its own
  pack: the mod.
