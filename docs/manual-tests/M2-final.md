# M2 — manual test list for the owner (pending)

Everything with the game closed unless a step says otherwise. Paths:
`<GAME_DIR>`, `<DOWNLOADS_DIR>`. Record pass / fail and anything odd in
this file (no paths, no log quotes).

## A. Many cars (spec target: 100 cars in about 10 minutes)

| # | Do | Expect |
|---|---|---|
| A1 | Drop 100 add-on car archives (real ones, or synthetic copies from `examples/stress.rs`) on the Install screen; time it from the drop to "kuruldu" | Analysis strip lights up per archive; report within a few minutes; install as 10 merged packs; well under 10 minutes including your clicks |
| A2 | Doctor | One line "Oyun limitleri: GTAForge tarafından yönetiliyor"; its tooltip shows chandlingobject and "Devre dışı bırakılan: Gameconfig 3889 …"; no button |
| A3 | Story Mode, spawn three of the cars by the name on their plates | They spawn; load time noted |
| A4 | Garage → remove one car (⋯ → Kaldır) | Card slides out; its pack is rebuilt without it; the other cars of that pack still spawn |

## B. Conflicts and questions

| # | Do | Expect |
|---|---|---|
| B1 | Drop two different cars that use the same model name | Row says "1 çakışma"; open it: suggested rename shown; "Bu adı kullan" with your own name works; a name of a base-game car is refused |
| B2 | Install, spawn both | Both spawn under their names |
| B3 | Drop a mod with two equal variant folders (e.g. two add-on copies) | "Seçim gerekiyor"; pick one; the car becomes installable; dropping the same archive again does not ask again |
| B4 | Drop a mod with LEGACY and ENHANCED folders | The LEGACY copy is chosen, the other is listed as unused |

## C. Unknown files

| # | Do | Expect |
|---|---|---|
| C1 | Drop a folder with a car plus a junk file (e.g. `notes.bin`) and a `.asi` | The junk is "tanınmayan", nothing of it is installed by default |
| C2 | "Elle eşle…" → `.asi` to "Oyun klasörü", the junk stays "Kurma" | Warning about code that runs with the game; "1 dosya elle eşlendi"; install puts the `.asi` in the game folder only |
| C3 | Remove the mod in the Garage | The `.asi` is gone too |

## D. Report, undo, clean state

| # | Do | Expect |
|---|---|---|
| D1 | Report → ⋯ "Raporu dışa aktar" → HTML, then JSON | Files saved where you chose; HTML opens in a browser, readable, no pictures; saving into the game folder is refused |
| D2 | Settings → Geri Al → "Son kurulumu geri al" | Lists the mods of the newest install; after confirming only those are gone |
| D3 | Settings → "Her şeyi temiz duruma döndür" (only if you want to start over) | Lists mods, GTAForge gameconfig, dependencies (tick box), folders; afterwards `lml\` holds no `gtaforge_*` folder and the community gameconfig is back |

## E. Game limits (A32, after T9 passed)

| # | Do | Expect |
|---|---|---|
| E1 | Before A1: `lml\` has the community `gameconfig\` | After the first car install (no question about it): `lml\gtaforge_gameconfig\` exists, `lml\gameconfig\` is gone; the report showed no "Araç sınırı" note |
| E2 | Story Mode after A1 | Cars spawn; copy `ModManager.log` right away: it lists `gtaforge_gameconfig` |
| E3 | Settings → Gelişmiş → untick "Oyun limitlerini GTAForge yönetsin" | "önceki hâl geri geldi"; `gtaforge_gameconfig\` gone, `gameconfig\` back; Doctor shows the limit as a warning or info with a hint to Settings |
| E4 | Tick it again | `gtaforge_gameconfig\` back (cars are installed), `gameconfig\` gone again |
| E5 | D3 ("Her şeyi temiz duruma döndür") | Also removes GTAForge's gameconfig and brings `gameconfig\` back |

## Run 1 (started 2026-11-30)

Order agreed with the owner: E1 → A1 → A2 → A3 (+E2) → A4 → B1 → B2 → B3 →
B4 → C1 → C2 → C3 → D1 → D2 → E3 → E4 → D3 + E5. Claude prepares the
material, checks that the game is closed before game steps, copies
`ModManager.log` right after the important game starts (kept outside the
repo) and records the results here.

### Material (`<WORK_DIR>\m2-final\`, outside the repo)

Made with `examples/stress.rs` (`build-zips`, new) from one real add-on
car pack already in GTAForge's store (a Bugatti, model `bcps`), checked
with `stress analyse` (GTAForge's own detection):

| Folder | What | Size |
|---|---|---|
| `A1\` | 100 zip archives `bcps01.zip` … `bcps100.zip`, one car each (model renamed to `bcpsNN`, `<vehicleClass>` cycled VC_SUPER, VC_SUV, VC_VAN, VC_SEDAN, VC_SPORT for different silhouettes; only the class changes, the car type stays a car) | 100 files, 2 342 MB |
| `B1\` | `B1 BMW as gfdup01.zip` and `B1 Chiron as gfdup01.zip`: two different cars both renamed to model `gfdup01` | 2 files, 63 MB |
| `B3\` | `B3 Chiron two variants (gfvar01).zip`: `Version A - sport` and `Version B - suv`, same depth → variant question | 1 file, 47 MB |
| `C1\` | folder `C1 Chiron with extras (gfmisc01)`: the car, `notes.bin` (random bytes) and `sample_plugin.asi` (a one-line text placeholder, not a plugin, contains no code) | 3 files, 23 MB |
| B4 | the owner's RS 4 Avant archive (Legacy / Enhanced folders) in `<DOWNLOADS_DIR>` | — |

Notes:
- Every Bugatti copy shows the same three warnings as the original pack
  (two content files listed in `content.xml` but missing, no name text);
  the original is installed and spawns, so these are expected.
- The RS 4 Avant is installed already (e2e test), so A4 removes **that**
  car; B4 then installs it again from its archive.
- Before E1 the game has the community `lml\gameconfig\`, no
  `gtaforge_gameconfig\`, five installed cars in three merged packs, no
  GTAForge gameconfig recorded.


### E1 + A1, attempt 1 (2026-11-30): FAILED, fixed

- The 100 archives were analysed in about a minute (all segments done),
  then the app stayed at "100 / 100 arşiv analiz ediliyor" for more than
  8 minutes; no report, no install button. The list started at `bcps09`.
- Claude checked the running app: no CPU use (waiting, not slow), and
  found the cause in the report step: a lock on the selected game was
  taken twice in one expression (its guard lived until the end of the
  statement), so the analysis thread waited for itself. It came with the
  automatic gameconfig change (A32) and hit every analysis with a game
  selected, not only big batches.
- Fixes: every lock in the report step is taken in its own statement;
  dropped items are sorted naturally (`bcps01`, `bcps02`, … `bcps100`,
  instead of the order Windows hands over); the strip says "Rapor
  hazırlanıyor…" once every archive is done until the report arrives.
- New test `hundred_cars_give_a_report_within_the_limit` (runs in CI):
  100 synthetic cars with a game selected, the full analysis path; it
  fails if there is no report within 60 s (hang) or it takes 30 s or
  more. It reports in about 0.2 s; with the old code back it failed on the
  timeout, so it catches this bug.

### E1, A1, A2, A3, E2 (2026-11-30, after the fix)

Checked by Claude in the game folder and GTAForge's database (game
closed):
- **E1 PASSED.** One `install-mods` transaction holds the 100 cars **and**
  the gameconfig steps: the community `lml\gameconfig\` files were backed
  up and removed, `lml\gtaforge_gameconfig\` written (name "Gameconfig
  3889 (GTAForge, chandlingobject 3000)"). The record lists the disabled
  mod with that transaction. No dialog was shown (owner).
- **A1 PASSED** (install side): 105 cars installed in 13 merged packs
  (`gfveh004` … `gfveh013` new). 208 handling items in total, so A24 asks
  for 1.25 × (2100 + 208) rounded up to 500 = **3000**, the value written.
- **A2 PASSED** (owner): Doctor shows one line "Oyun limitleri: GTAForge
  tarafından yönetiliyor", no button; all GTAForge folders in `lml\`
  belong to installed mods.
- **A3** (owner): the first start failed with Rockstar Launcher error
  7002.1. Not GTAForge: a DPI-bypass tool running on the machine broke the
  launcher's connection; with it closed the game started. Spawn results
  for `bcps01`, `bcps50`, `bcps100` and the load time: see below.
- **E2 PASSED.** `ModManager.log` of that start (copied right after it,
  kept outside the repo): LML parsed `gtaforge_gameconfig` and the 13
  packs, added the gameconfig resource from
  `gtaforge_gameconfig/versions/3889/gameconfig.xml` and all 13 packs; no
  errors or warnings; nothing about the old `gameconfig` folder.

### A1 times, A3, A4 (2026-11-30)

- **A1 PASSED.** Owner's times: analysis 12.4 s (drop to report about
  15 s); "Kur" to "100 araç 10 pakete kuruldu" about 1 min; drop to
  installed about 1.5 min in total. Spec target: 100 cars in about
  10 minutes.
- **A3 PASSED.** Story Mode loaded as fast as before the 100 cars;
  `bcps01`, `bcps50`, `bcps100` spawned and looked normal; no crash.
- **A4 PASSED.** The RS 4 Avant was removed from the Garage (dialog fine,
  card slid out, no error). Its removal transaction rewrote only
  `lml\gtaforge_gfveh001\dlc.rpf`, which now holds the F40 and the
  Bugatti; no gameconfig step (the value is not lowered on removal, A32);
  104 mods left. In game `xkf40competizione` and `bcps` spawned,
  `avantcps` gave "Invalid Model" as expected; no crash. The log of that
  start lists all 13 packs and the gameconfig, no errors.
- Owner design findings: the Garage's ⋯ menu on the bottom row opens below
  the window edge ("Kaldır" hidden); with 105 cars the Garage needs
  search, sort and a filter, and a virtualised list. Fixed before B1.

### B1, B2 (owner, 2026-11-30)

- **B1 PASSED with findings.** The conflict was found (model `gfdup01` and
  the BMW's modkit id 1254, suggestion 1254 → 1255). Findings, fixed
  afterwards: a refused name ("adder") gave no message; the rename was
  offered only on the Chiron's row, the BMW's row showed a warning without
  saying what happens; the suggested name `gfdup012` read badly; the summary
  still said "2 çakışma" after every conflict had a choice.
- **B2 PASSED with a serious finding.** Both cars spawned (`gfdup01` the
  BMW, `gfdupbmw` the renamed Chiron); the BMW could be tuned in Menyoo
  (the modkit id change caused no problem). But the renamed car's plate,
  copied name and card title still said `gfdup01` (result cards and
  Garage); copying the Chiron's plate gave `gfdup01`, which spawns the
  BMW. Fixed afterwards (names shown everywhere are the installed ones).

### B3, B4, C1, C2, C3, D1 (backend part), D2, E3, E4 — automatically verified (Claude, 2026-11-30)

Run on the real game folder (game closed) with
`m2final::m2_final_auto` (src-tauri, ignored test): the same functions the
commands call (analysis, answer, mapping, install, removal, undo last,
limits setting), on a **copy** of the app's database, backups and
gameconfig cache, so the app's own data was not written. Every change went
through the journal; at the end all 6 transactions of the run were undone,
newest first, and the watched game files (`lml\`, `scripts\`, root
`.asi`/`.dll`/`.ini`: 80 files and folders, sha256 each) were compared
with the start: no difference. A rehearsal on a copy of `lml\` ran first;
it found one bug (E4, below), fixed before the real run.

| Test | Result |
|---|---|
| B3 | PASSED: "choose_variant" with 2 options; after the answer no question; dropping the archive again does not ask again |
| B4 | PASSED: only `Legacy/avantcps/dlc.rpf` is installed, the Enhanced copy is ignored |
| C1 | PASSED: `notes.bin` and `sample_plugin.asi` are unrecognised, nothing of them by default |
| C2 | PASSED: the `.asi` mapped to the game folder is installed there (same bytes), `notes.bin` nowhere; the three cars went into a new pack |
| C3 | PASSED: removing the mod removed the `.asi` |
| D1 | Backend PASSED: saving into the game folder is refused, elsewhere allowed. The save dialog itself needs the app; report contents are covered by the UI tests (`exportReport.test.ts`) |
| D2 | PASSED: "undo last install" removed exactly the two remaining mods of the newest install |
| E3 | PASSED: off removes GTAForge's gameconfig, the community one is back with the pinned sha256 |
| E4 | PASSED after a fix: on again (cars installed) puts GTAForge's gameconfig back (3000) and disables the community one. **Bug found in the rehearsal:** turning it on installed nothing, because only cars of a new batch counted; installed cars count now (core test added) |

The test `.asi` was installed and removed again within the run; it is not
in the game folder. D3 + E5 ("Her şeyi temiz duruma döndür") are left to the
owner.

### Fixes after B1 / B2 (2026-11-30)

- A refused name is explained under the name box, which turns red: the
  name is invalid (checked at once), a base-game car ("“adder” oyunun
  kendi aracı, başka bir ad seç.") or taken by another car.
- The other side of a conflict says what happens to the other car
  ("Diğer araç yeniden adlandırılacak: gfdup01 → gfdup01_2"; same for an
  id change or a skipped car).
- Suggested names use a separated suffix: `gfdup01_2`, `gfdup01_3`, …
- The summary says "N çakışma · hepsi çözüldü" when every conflict has a
  planned fix (the suggestion or the user's choice).
- Installed names everywhere: the report row, the result cards and the
  Garage (card, details, plate, copied name) show the name the car is
  installed under, with "gfdup01 → gfdupbmw olarak kuruldu" under the
  title. The Garage reads the stored rename, so the existing B2 record
  shows `gfdupbmw` without a database change.

## Result (2026-11-30)

All tests PASSED except D3 + E5, which the owner runs last or skips. M2
closed.

### D3 + E5 (owner, 2026-11-30): PASSED, slow — fixed

- "Her şeyi temiz duruma döndür": "106 mod, 0 bağımlılık, 0 klasör
  kaldırıldı"; the Garage is empty; the game starts without mods; `bcps01`
  gives "Invalid Model" (expected). Checked by Claude: `lml\` holds only the
  community `gameconfig\` (pinned sha256), no GTAForge pack or gameconfig,
  no GTAForge record in the database; 106 removal transactions and one
  gameconfig removal. `mods.xml` kept a stale `gtaforge_gameconfig` entry
  (harmless, T3).
- It took about 8 minutes with only "Çalışıyor…" on screen: every mod was
  removed in its own transaction and a 10-car pack was rewritten nine
  times before it was deleted.
- Fixes: removals of several mods (undo last install, reset, and the
  Garage) are **one** transaction; a pack that loses all its cars is
  deleted without a rebuild, a pack that keeps cars is rebuilt once
  (core test `removing_many_mods_rebuilds_each_pack_at_most_once`). New
  test `resetting_hundred_cars_is_quick`: 100 synthetic cars reset in about
  0.2 s (limit 10 s), no pack rebuilt. On the real game the time is now
  mostly the journal backing up the deleted packs (needed for undo).
- A full-window progress screen (the shutter in reverse, headlights going
  dark) with "34 / 106 mod kaldırıldı", a bar, the time left and "Pencereyi
  kapatma, işlem sürüyor."; the result also says "GTAForge gameconfig'i
  kaldırıldı, önceki gameconfig geri geldi."; the reset is a red-framed
  button apart from "Son kurulumu geri al"; removing GTAForge's gameconfig
  also removes its `mods.xml` entry.

**M2 closed: every M2-final test passed.**
