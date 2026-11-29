# T4 / T8 — Limits with many add-on cars · DONE (2026-11-29)

Synthetic stress test on the test machine (Legacy 3889, LML from T1):
the avantcps LEGACY pack copied up to 500 times. Each copy is renamed with
`gtaforge-core::vehicle_rename` (`avantcps01` … `avantcps500`) and packed by
`gtaforge-rpf` (OPEN, deflate), either as **one LML mod per car** or as
**merged packs of 10 cars** (`stress build-merged`, `avpk01` … `avpk50`).
The copies existed only on the test machine (the mod's terms forbid
re-uploading) and were all removed afterwards.

All installs and removals ran through GTAForge's journal
(`crates/gtaforge-core/examples/stress.rs`, journal DB and backups in
`<BACKUP_DIR>\stress\`). Every step could be undone and was undone at the
end; `update\update.rpf` was never touched (same sha256 before and after).
Machine details and raw log/monitor files stay local (`docs/local/`, not in
git).

## Test conditions

- One test machine (details in `docs/local/`).
- From the 300-copy run on, background apps were closed. They were open
  during the earlier runs, including the first 500-copy run.
- From the 400-copy run on, a monitor script logged the game's memory, free
  RAM, commit and GPU memory every 2 s.

## Limit mods (T4), one journal transaction

| File | Where | Setting |
|---|---|---|
| `HeapAdjuster.asi` + `.ini` | game root | `HEAP_SIZE = 750` (its log: vanilla 478 → 750) |
| `PackfileLimitAdjuster.asi` + `.ini` | game root | `packfile_list_size = 7344` |
| `lml\gameconfig\install.xml` + `versions\3889\gameconfig.xml` | LML mod | one `ResourceGroup` → `FileReplacement` of `update:/common/data/gameconfig.xml`; LML logged the replacement. Relevant values: `chandlingobject 2500`, `HandlingData 5450`, `ArchiveCount 6024`, `MaxVehicleModelInfos 5000`, `VehicleStruct 600` |

The first T4 `install.xml` had a bare `<Resources>` block; it was replaced
by the package's own structure before any test, because it was not known
whether LML applies ungrouped resources.

## Results

Archives = distinct archives LML reported as opened (base game plus ours;
ours = 3 per single-car pack, 12 per merged pack).

| Cars | Layout | Limit mods | Archives (ours) | Result | Story Mode load |
|---|---|---|---|---|---|
| 1–2 | single | no | — | PASS | ~30 s |
| 5, 20 | single | no | — | **CRASH** on "Story Mode", no error | — |
| 5, 20, 50 | single | yes | — | PASS | ~30 s |
| 100 | single | yes | 4 053 (300) | PASS (`avantcps100`, 11 chars) | ~30 s |
| 300 | single | yes | 4 653 (900) | PASS | ~1.5 min |
| 400 | single | yes | 4 953 (1 200) | PASS | 1 min 52 s |
| 500 | single | yes | ≥5 050 (1 500) | **CRASH** after ~2 min 16 s (twice) | — |
| 10 | merged, 1 pack | yes | — (12) | PASS (A23) | ~26 s |
| 400 | merged, 40 packs | yes | 4 233 (480) | PASS | ~30 s |
| 450 | merged, 45 packs | yes | — (540) | **CRASH** ~20 s after "Story Mode" | — |
| 500 | merged, 50 packs | yes | ≥4 150 (600) | **CRASH** ~25 s after "Story Mode" | — |
| 450 | merged, 45 packs | yes + `chandlingobject 5000` | 4 293 (540) | PASS | ~32 s |
| 500 | merged, 50 packs | yes + `chandlingobject 5000` | 4 353 (600) | **PASS** | ~28 s |

Every PASS: the owner spawned the last copy and two or three random ones
with Menyoo; look and handling normal.

## What set the limit

1. **Without limit mods** the game crashed with 5 cars (2 were fine).
2. **With the community gameconfig**, the crash moved to between 400 and
   450 cars. It was not memory: on the test machine, RAM and GPU memory
   stayed well away from their limits in crashing runs. It was not archives either: crashing runs had
   opened fewer archives (4 150) than passing runs (4 953), all below
   `ArchiveCount` 6024 and the PLA setting 7344.
3. **Every crash happened while the game mounted a `handling.meta`.** The
   base game mounts its 48 handling files after the add-on ones; with 400
   cars all 48 were mounted, with 450 the crash came at base file 46, with
   500 at base file 43. So a fixed pool fills up with handling entries: more
   add-on cars leave room for fewer base entries.
4. The two handling pools in gameconfig are `chandlingobject` (2500; the
   file's own table of standard values lists **1250**) and `HandlingData`
   (5450; standard value listed as 1, i.e. sized by gameconfig). Raising
   **only `chandlingobject` to 5000** made 450 and 500 cars load. **The limit
   is `chandlingobject`.**

Merging (A23) works and cuts load time about 4× (400 cars: ~30 s as 40
packs, 1 min 52 s as 400 packs) but does not raise the car limit.

A21 (names inside resources), A22 (11-character model names) and A23
(several cars per pack) are verified.

## Limit advisor rule: `chandlingobject`

Let `V` be what the base game itself uses and `h` the pool entries one car
uses. The avantcps `handling.meta` holds one `CHandlingData` with one
`CCarHandlingData` sub-item, so `h` is 1 or 2, depending on whether
sub-items count (not known).

- 2500 fits `V + 400h` but not `V + 450h` → `2500 − 450h < V ≤ 2500 − 400h`.
- If `h = 1`: `V` is 2051–2100. If `h = 2`: `V` is 1601–1700.

Rule (safe for both cases, build 3889):

```
H        = Σ over installed add-ons of (CHandlingData items
           + non-NULL SubHandlingData items) in their handling.meta
needed   = 1.25 × (2100 + H)          # V at its upper bound, 25 % margin
setting  = max(community value, needed rounded up to the next 500)
```

For cars like avantcps (2 items each): 100 cars → 3 000, 400 → 4 000,
500 → 4 000 (5 000 tested), 1 000 → 5 500. GTAForge writes this value into
its own gameconfig: the community file as the base, with only the needed
values raised and all comment lines and credits kept (README terms). `V`
must be measured again after a game update.

## Other pools to watch (rules still to be found)

`HandlingData` (5450), `MaxVehicleModelInfos` (5000),
`MaxExtraVehicleModelInfos` (5225), `VehicleStruct` (600), `wheels` (3000),
`ArchiveCount` (6024) and the PLA `packfile_list_size` (7344). Archive count
is easy to track: base game ≈ 3 750 archives on 3889, plus 1 per `dlc.rpf`
and 1 per nested `.rpf`. Beyond 500 cars the next limit is not known yet.
