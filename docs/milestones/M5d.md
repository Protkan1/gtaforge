# M5d — map and world replacements

Status: **map part CLOSED by the owner, 2026-12-12 (§19).** Plan approved
2026-12-10 (§7); owner tests M1–M3, M1', the app test, round 1 (minimap,
paths) and the loose Pink Cage test passed. Open for M6/M7: the shader
replacement step of GTA V Remastered: Enhanced (§18).

M5d is the base of **M4.5b** (large map ports such as Liberty City): what
a port needs besides its own dlcpack are replacements of the game's own
world files. No full Liberty City port is used for tests (LCPP taken down,
M4.5 §1); M5d proves each piece with small public mods.

## 1. Mod types in scope

| # | Type | Typical files | Where the game has them | Route |
|---|---|---|---|---|
| D1 | Map / terrain edit of Los Santos ("type F") | `.ymap` (incl. `_strm_*`, `_lod`), `.ytyp`, `.ybn` (static collision), sometimes `.ydr`/`.ytd` with game names | base map archives (`x64*.rpf/levels/gta5/...`) **(not verified per file)** | LML `FileReplacement` **by name** (A58) **(test)** |
| D2 | Removed / hidden buildings (empty or trimmed `.ymap`) | `.ymap` with a game name | as D1 | as D1; same file name twice = conflict |
| D3 | Level data files | `water.xml`, `heightmap.dat`, `popcycle.dat`, `popzone`-like files | `update.rpf/common/data/levels/gta5/` [M5 §5] | LML `FileReplacement` **by game path** (like `handling.meta`, R4/R8) **(test)** |
| D4 | Traffic / ped paths | `nodes*.ynd` with game names ("Paths Fixes", `nodes491.ynd`) [M5 §5] | base archives | by name **(test)** |
| D5 | Minimap / pause map | minimap and "minimap sea" `.ytd` [M5 ref 10] | frontend archives | by name **(test)** |
| D6 | The same things inside `.oiv` | `<add>` / replace steps into base map archives | as the package says | reuse R10 (A68): `<add>` into a base archive → name-only replacement |
| D7 | Add-on map that **also** edits the base map | dlcpack (M4) **plus** loose game-named `.ymap`/`.ybn` | both | one mod, two parts: the M4 pack and a D1 replace part |

Out of scope: editing a game file's contents (merging two `.ymap`s,
moving one entity), `dlclist.xml` / `update.rpf` edits (LML loads packs,
T2), converting GTA IV assets, anything for Enhanced.

## 2. What GTAForge does

| Part | Proposal |
|---|---|
| E1 Detection | Today M4 refuses loose map files with game-like names (`map_replacement`). M5d turns this into a **Replace / Map** category of the replace handler. A file counts as a game file when: (a) its folder in the archive mirrors a base archive path (`x64*.rpf/levels/gta5/...`, `update.rpf/...`), (b) the readme or `.oiv` says replace, or (c) its name is on a **name list**. |
| E2 Name lists | Like `vanilla-vehicles.json`: names only, from **public documentation** (gtamods wiki, mod pages), never extracted from game archives (rule 4, encrypted). Expected to be incomplete → unknown names ask the user (M5a question "game file or new file?"). |
| E3 Level files by path | `water.xml`, `heightmap.dat`, `popcycle.dat` get a confirmed `<GamePath>` each (owner test per file), like A62 for `handling.meta`. |
| E4 Conflicts | One used mod per game file: the one installed last, the user can choose another in the Garage (M5a). **New:** two different files that cover the **same place** (a `.ymap` and its `_strm`/`_lod` siblings, or two mods editing neighbouring blocks) are not detectable by name; report a soft warning when two installed map replacements share a name prefix (e.g. `hw1_`, `dt1_`) **(inference)**. |
| E5 Add-on vs. replace map | An add-on map (M4) placed where a replace map also edits: shown as "aynı bölge" only when both bounding boxes are known (M4 `.ymap` extents) **(inference)**. |
| E6 Game updates | Replaced map files are tied to a build: listed in the Doctor after a game update (like A63 data files). |
| E7 Collision safety | A `.ybn` replacement that is broken drops the player through the world. Report line: "Çarpışma (collision) dosyası değişiyor". No automatic check in M5d (the collision auto-fix stays research, A39/A40). |
| E8 Size | Map overhauls can be hundreds of files / hundreds of MB → reuse M4.5a (store, hard links, multi-part). |

## 3. Liberty City preparation (M4.5b)

M5d delivers the pieces a port needs; M4.5b only combines them:

| Port need (M4.5) | M5d piece |
|---|---|
| N4 water | D3 `water.xml` by path; two maps with `water.xml` = the last installed is used + warning (merge is out of scope) |
| N5 paths | D4 `nodes*.ynd` |
| N6 zones | open: no public source for `popzone` / `zonebind` paths (M5 §5) |
| N7 minimap | D5 |
| N8 hiding LS | D1/D2 empty `.ymap` replacements |
| N9 world limits | D3 `heightmap.dat`; extents open |
| gameconfig / limits | our managed gameconfig (A32); check map pools; detect Static Bounds / PLA adjusters |

## 4. Risks

| Risk | Why | Mitigation |
|---|---|---|
| R-A Unknown game names | The game's archives are encrypted; we cannot list their files (rule 4) | public name lists + the user's answer; wrong guess = file loaded as add-on or ignored, never a game file changed (LML) |
| R-B Name collisions across folders | the same file name can exist in several base archives **(not verified)**; name-only replacement (A58) replaces all of them | owner test M1 below; if it misbehaves, ask for a path and use `<GamePath>` |
| R-C Broken collision / falling through the map | bad `.ybn` | warning line, one-click remove/disable, Garage "sorun var" mark (backlog) |
| R-D Two map mods in one area | not visible by name | prefix / extent warning (E4/E5), user picks |
| R-E Game updates | Rockstar patches change base `.ymap`s; an old replacement can remove new content | Doctor list after a build change (E6) |
| R-F Load limits | many replaced/added map files hit streaming / bounds limits | limit advisor + detect adjusters (M2/M4) |
| R-G Size | large overhauls | M4.5a store and links |
| R-H Legal | GTA IV assets in LC ports are Rockstar's | GTAForge never ships or converts; installs only what the user has (M4.5 note) |

## 5. Owner tests before code

| Test | What | Pass |
|---|---|---|
| M1 | one loose `.ymap` replacement by name (a "removed building" mod) | the building is gone in game; removal brings it back |
| M2 | one `.ybn` replacement together with its `.ymap` | no falling through, change visible |
| M3 | `water.xml` by `<GamePath>` (a water / flood mod) | water changes; removal restores |
| M4 | a minimap / pause-map replacement (Realistic Menu Map) | new map in the pause menu |
| M5 | `nodes*.ynd` (a "Paths Fixes" mod) | traffic follows the new path |
| M6 | a map overhaul with many files (GTA V Remastered: Enhanced 6.0-SP, 101 MB) | loads, FPS and collision fine, full removal |
| M7 | an `.oiv` map package with `<add>` steps into base archives | same as the loose version |
| M8 | add-on map (M4) + a replace map in another area | both load |

Claude prepares each by hand with a backup and removes it afterwards, as
in R1–R12. The owner picks and downloads the test mods (§7, Q5).

## 6. Acceptance criteria (proposal)

1. D1–D7 detected; game-named map files are no longer refused but
   installed as LML replacements.
2. Level files D3 installed by confirmed game path.
3. One used mod per game file, shown with the wording of §8; the prefix /
   area warning shown.
4. Map replacements listed in the Doctor after a game update.
5. Install, disable, enable, remove through the journal; fault-injection
   test for a large map replacement.
6. Owner tests M1–M8 passed (or a failed one documented and moved).

## 7. Owner's answers (2026-12-10)

All proposals approved.

1. **Scope:** D1–D7, no file merging. If two mods change the same file,
   the one installed last is used; the user can pick another in the Garage.
2. **Unknown names:** one question per mod (not per file): "oyun dosyası
   mı, yeni dosya mı?".
3. **Area warning (E4/E5):** a soft warning only, never a blocker.
4. **`water.xml` from two mods:** the last installed is used, plus a
   warning; merging stays in the backlog.
5. **Test mods:** the owner picks and downloads them into `<WORK_DIR>`.
6. **Order:** tests M1–M3 first (they decide name vs. path), then code,
   then M4–M8.
7. After M5d: the M5 final test (NaturalVision Evolved, GTA 5 Redux),
   then M4.5b.

## 8. Wording rule for conflicts (owner, 2026-12-10, A76)

User-facing text (app, report, Garage, notices, user-facing doc parts)
never says "kazanan / kazanır / kaybeden" (or "winner / wins / loser").
Code identifiers may keep `winner`.

| Situation | Text (tr) | Text (en) |
|---|---|---|
| The mod whose file the game uses | "Oyunda bu kullanılıyor" | "The game uses this" |
| A mod whose file another mod replaces | "Devre dışı — bunun yerine [mod adı] kullanılıyor" | "Disabled — [mod name] is used instead" |
| The rule | "Aynı dosyayı değiştiren iki mod varsa en son kurulan kullanılır. İstersen Garaj'dan hangisinin kullanılacağını seçebilirsin." | "If two mods change the same file, the one installed last is used. You can choose which one is used in the Garage." |

## 9. Owner tests, round A (2026-12-12)

Setup: three LML folders by hand (`<WORK_DIR>\m5d`, backup of
`lml\mods.xml`), all three in one game start. Mods: "Cleaned Up Mirror
Park [YMAP]" 1.0 (M1), "Vinewood Police Station Interior [YMAP/Map
Builder]" 1.1 (M2), "GTA V Flood Mod" 1.1.1, preset "12m Flood, Calm" (M3).

| Test | Install | In game | LML log (summarised) |
|---|---|---|---|
| M3 | `water.xml` by `<GamePath>`, two paths given | **PASS**: Vespucci beach flooded | Two `<GamePath>` tags with one `<FilePath>` count as a duplicate; LML used only the first, `update:/common/data/levels/gta5/water.xml`, and logged it as a full replacement. So the update path works (**verified**); `common:/` was not tried |
| M1 | 6 `hei_id2_*.ymap` + 4 `id2_*.ybn` by name | **FAIL**: building foundations still there. (The player fell because the test point's Z=60 was below the ground, not because of the mod) | Each `.ybn` was registered as a replacement right after the game opened its archive (`indust_02/id2_21_g.rpf`, `id2_rdb.rpf`), so the collision **was** replaced. The six `.ymap` files were never matched to a game archive; LML registered them only after all DLCs were loaded, the same way it registers new files |
| M2 | `policevw.ymap` as an add-on streaming file, `hw1_09_0.ybn` by name | **FAIL**: empty shell, the player falls | `hw1_09_0.ybn` registered right after `hollywood_01/hw1_09.rpf` opened (replaced). `policevw.ymap` registered as a new streaming file but not shown in game |

Findings:

- Replacing a map file **by name works for `.ybn`** (verified, 5 files). The
  owner's hypothesis "names do not work for map files, paths do" does not
  hold for collision.
- **A `.ymap` by name did not work here.** Either the `hei_*` names of this
  mod are not the names the story mode map uses in the area, or LML's name
  lookup does not reach the archive that holds them **(not verified)**. A
  `.ymap` loose in LML as an add-on streaming file is not placed in the
  world (M2).
- The working Burgershot map pack (M4) replaces base map files with `hei_*`
  `.ymap`s inside its own `dlc.rpf` (an `RPF_FILE` with `overlay="true"`).
  That is the route tested in round B (A77).

## 10. Owner tests, round B (prepared 2026-12-12)

- M1b: the six `.ymap` files in a small dlcpack (`dlc.rpf`, one
  `RPF_FILE` `x64/levels/gta5/m5dmirror.rpf`, `overlay="true"`), loaded by
  LML `<DlcRpf>`; the `.ybn` files stay name-only replacements.
- M2b: `policevw.ymap` in a small dlcpack (`m5dpolicevw.rpf`, no overlay,
  it is a new file); `hw1_09_0.ybn` stays name-only.
- M3 unchanged.

Round B result (2026-12-12):

| Test | In game | LML log (summarised) |
|---|---|---|
| M2b | **PARTLY**: the interior (desks, lockers, lights) is there; no floor, the player falls | Both test dlcpacks mounted as extra DLCs after all game DLCs; the inner `m5dpolicevw.rpf` opened. `hw1_09_0.ybn` again replaced by name. The `.ybn`'s bounding box (x 429…666, y −135…33, z 58…141) contains every entity of `policevw.ymap` (x 558…648, y −67…20, z 70…100), so it is the right collision block; it has no floor for this interior on 3889 **(inference: the mod's collision is from 2019; its page has 2024 "no collision" comments)** |
| M1b | **FAIL**: foundations still there (falling: test point below ground, as in round A) | `m5dmirror.rpf` opened, last of all packs; no patchday archive of the area was opened after it. The six `.ymap`s carry their own names inside (`hei_id2_21_g…`, parent `hei_id2_21_g`), so they are consistent; still no effect. |

Round C (prepared): M1c = the six `.ymap`s only (no `.ybn`), pack order
999; M2c = `hw1_09_0.ybn` moved **into** the
dlcpack (overlay rpf) to check that collision works from a generated pack
too, as M5d would install a whole map mod as one pack. If M1c fails, M1
counts as an incompatible mod and another removal mod is tested.

Correction (owner, 2026-12-12): the falls at Mirror Park in rounds A and B
came from the test coordinate (Z=60 is below the ground there), not from
the mod's `.ybn` files; the earlier note "this mod removes collision" was
wrong. Test coordinates from now on give Z 2–3 m above the ground.

Round C result (2026-12-12):

| Test | In game | Verdict |
|---|---|---|
| M1c | foundations and materials still there | **M1 closed: incompatible mod.** Its `hei_id2_*` `.ymap`s have no effect on 3889 by name (A) or in an overlay dlcpack loaded last (B, C). Its page and archive do not match (the page names a `deletemirrorpark.ymap` the archive does not have); most comments say it does not work. Replaced by "Pink Cage motel pool removed" (M1') |
| M2c | at (636, 0, 95) the furniture is there (desks, map board, lockers); the player cannot stand and falls straight through, also with the `.ybn` inside the pack | **M2: `.ymap` via dlcpack ✓; the mod is partly incompatible because of its own collision.** Its 2019 `hw1_09_0.ybn` replaces the right block (log, bounding box) but has no interior floor on 3889 **(inference)** |

What M5d keeps from M1–M3:

- `.ybn` by name: works (LML replaces it when the game opens its archive).
- A new `.ymap`: only through a generated dlcpack (`<DlcRpf>`, `RPF_FILE`);
  a loose LML streaming file is not placed.
- `.ybn` inside a generated dlcpack (overlay rpf): loads; this mod's
  collision itself is the problem, so the route is not disproved
  **(not verified with a good collision file)**.
- `.ymap` replacing a game map block: not shown yet (M1 incompatible);
  M1' decides it.
- Level files by game path: `water.xml` via
  `update:/common/data/levels/gta5/water.xml` works (M3).

## 11. M1' — "Pink Cage motel pool removed" 1.1 (prepared 2026-12-12)

The archive has three builds of the same mod: FiveM and alt:V (loose
`stream/` files) and a ready Singleplayer `dlc.rpf` (an OPEN archive;
device `dlc_nopool`, one `RPF_FILE` `x64/nopool.rpf` with
`overlay="true"`). Installed unchanged as an LML `<DlcRpf>` pack.

- The SP pack replaces base map blocks with their **plain** names
  (`hw1_16_strm_0.ymap`, `hw1_rd_critical_0.ymap`, `hw1_rd_strm_1.ymap`,
  `hw1_16_0.ybn`, `hw1_rd_0.ybn`, …) plus a new `pk_no_pool.ymap`; the
  FiveM build of the same mod uses `hei_*` names for those blocks. So
  `hei_*` appear to be the online-map variants of base blocks, and the M1
  mod (only `hei_*` files) would not touch the story mode map **(inference;
  M1' tests it)**.
- Risk: the SP pack enables `nopool.rpf` only in a `GROUP_MAP` change set
  (`associatedMap` `MO_JIM_L11`), not at startup and not in `GROUP_MAP_SP`.
  Whether story mode applies it is unknown **(not verified)**; if M1' fails,
  the next round adds the change set to `GROUP_STARTUP` in a copy.

Result (owner, 2026-12-12): **M1' PASS.** In the Pink Cage courtyard the
pool is replaced by a striped parking lot; the player stands everywhere, no
falling. So:

- Replacing a game `.ymap` (and its `.ybn`, models) works through a dlcpack
  with an overlay `RPF_FILE`; the author's `dlc.rpf` installed unchanged by
  LML `<DlcRpf>` is enough (**verified**).
- The `GROUP_MAP` change set (`MO_JIM_L11`) did not stop the pack in story
  mode (**verified** for this pack).
- Mirror Park (M1) is explained by its file names: it ships only `hei_*`
  map files, the online-map variants of the blocks (the same mod family's
  FiveM build uses `hei_*`, its SP build plain names). Story mode does not
  load them, so the mod has no effect there (**inference, consistent with
  M1 and M1'**).
- New rule: a map file named `hei_*` gets the report warning "Bu dosyalar
  çevrim içi harita için; hikâye modunda etkisi olmayabilir" (owner,
  2026-12-12; A78).

## 12. Install routes for M5d code (from M1–M3, M1')

| Content | Route | Basis |
|---|---|---|
| `.ybn` with a game name, loose | LML `<FileReplacement>` by name | M1, M2 log (verified) |
| New `.ymap` (no game block), loose | generated dlcpack (`dlc.rpf`, one `RPF_FILE`, no overlay) via `<DlcRpf>` | M2b (verified) |
| Ready `dlc.rpf` that overlays game map files | installed unchanged via `<DlcRpf>` (as M4 packs) | M1' (verified) |
| Level files (`water.xml`) | LML `<FileReplacement>` with `<GamePath>update:/common/data/levels/gta5/<name>` | M3 (verified) |
| Loose game-named `.ymap` | not verified; generated dlcpack with an overlay `RPF_FILE` is the candidate (M1 had only `hei_*` files, so it proved nothing) | open |
| `hei_*` map files | warning (A78), still installed | owner |

## 13. Code (2026-12-12)

What the routes of §12 became (details in `docs/handlers.md`, "Loose map
files"):

- `crate::map_names`: base map block prefixes (A79) and the `hei_` check.
- Replace handler: category `map` for a loose `.ybn` named after a block,
  by name; `water.xml` (root `WaterData`) as a data file by game path.
- Map handler: loose `.ymap` / `.ytyp` (+ new collision, models, textures
  next to them) become one pack GTAForge builds and checks before install;
  ready `dlc.rpf` packs unchanged (M4). FiveM, alt:V and RageMP copies are
  left out.
- Report: `hei_*` warning (A78); "not verified" notes for game-named loose
  `.ymap` and for new `.ytyp`.
- Doctor: map collision replacements are listed with the data files after a
  game update (E6).

Not in this step: minimap / pause map (D5, M4), paths (D4, M5), `.oiv` map
packages with `<add>` into base archives (D6, M7), other level files than
`water.xml` (their game paths are not verified).

## 14. Open items (2026-12-12, after the code push)

**Not verified in game** (the report marks both, A79):

1. A loose `.ymap` named after a base block, installed into the pack
   GTAForge builds (overlay `RPF_FILE`). M1' proves the overlay only with a
   ready pack, and M2b proves the built pack only with a new `.ymap`.
2. New `.ytyp` archetypes loaded through the built pack.

**Next steps:**

- **App test of the M5d code** (owner): drop these into GTAForge and check
  the report, install, game, and removal:
  - `M3 Flood 12m (water.xml test).zip` (in `<WORK_DIR>\m5d`): data part,
    update path;
  - policevw: built pack plus the replace part `hw1_09_0.ybn`;
  - Pink Cage: the Singleplayer `dlc.rpf` unchanged, with alt:V / RageMP
    left out.
  - In-game checks: Pink Cage pool → parking lot (313.5, −199.6, 56);
    policevw Vinewood police station (636, 0, 95) (an earlier message to
    the owner gave a Vespucci coordinate by mistake, owner correction
    2026-12-12); flood water level raised.
- **Owner test rounds** (few tests, combined):
  - **Round 1 (M4 + M5 together, different files):**
    - M4 minimap / pause map texture: Realistic Menu Map,
      `gta5-mods.com/misc/expanded-pause-map`;
    - M5 traffic paths (`paths.rpf`): Faster AI Traffic,
      `gta5-mods.com/misc/gta-v-road-fix`.
    - Inspect both archives first. GTAForge has no route for either yet:
      the minimap is a frontend texture, and paths are level files whose
      game path is not verified. They become tests D5 and D4.
  - **Round 2 (M8):** Grapeseed Revamped [YMAP],
    `gta5-mods.com/maps/grapeseed-revamped-ymap`. This measures the two
    unverified routes above.
  - **Round 3 (M6 + M7):** GTA V Remastered: Enhanced and an `.oiv` map
    package that adds into base archives. **The links are still open:** no
    reliable page has been found yet, so search again before round 3.
- Test coordinates: Z 2–3 m above the ground.

## 15. App test of the M5d code (2026-12-12) — PASS

- **Report:** all three mods recognised correctly:
  - policevw: map pack plus replacement;
  - Pink Cage: map pack;
  - Flood: replacement with one warning.
- **Install:** no problems.
- **In game:**
  - Pink Cage: the parking lot is there;
  - flood: Vespucci is under water;
  - Vinewood station (636, 0, 95): the furniture is there.
- **Removal from the Garage:** no error. Checked technically: the journal
  shows one install and three removals as committed, all eight installed
  files are gone, and `lml/mods.xml` lists exactly the folders that exist,
  with no M5d entry.
- **Police station finding (owner, certain):**
  - the player can stand on the furniture, which brings its own collision;
  - the player falls as soon as they touch the floor;
  - the interior floor is missing from the mod's own `hw1_09_0.ybn`.
  - So this is caused by the mod, not by GTAForge or LML. This replaces the
    "(inference)" in round C.
- **Owner fixes from this test:**
  - "Uyumluluk bilinmiyor" now reads "Henüz test edilmedi" (neutral
    colour);
  - the four tested mods are in `data/known-issues.json` by hash, with a
    verdict (works / partial / broken): Pink Cage 1.1 works, Flood 12m
    works, policevw partial (no interior floor), deletemirrorpark broken
    (online-map files);
  - the finish screen first gives the number of mods when several kinds
    were installed ("3 mod kuruldu: 2 harita paketi, 1 değiştirme").

## 16. Round 1 (M4 + M5 together, 2026-12-12) — FAIL, being split up

**Setup:** three LML test folders at once (outside GTAForge, `setup_r1.py`
in `<WORK_DIR>\m5d`):

- Minimap Expansion Mod (RODEBLUR, 2016): 13 `minimap*.ytd` replaced by
  name;
- Road Fix (2026): the whole `paths.rpf` at
  `update:/x64/levels/gta5/paths.rpf`;
- its `bctls` traffic-light pack (`dlc.rpf` as shipped,
  `EXTRACONTENT_LEVEL_PACK`, order 2, with `hei_cs2_*` and `lr_cs4/cs6_*`
  placements).

**Result:** the game crashed on the story mode loading screen with
`ERR_GEN_ZLIB_2` ("Failed zlib call").

**Logs** (saved outside the repo, summarised):

- LML took all three. The 13 textures were registered as streaming
  replacements. `paths.rpf` was registered as a full replacement, and the
  game opened the replaced archive. The bctls pack was loaded and its two
  inner archives opened.
- The log ends about 15 s later, right after the last DLC metadata archive.
  On a good start, the next step opens the base level metadata archives
  (`_cityw`, `_citye`, `_hills`), so the crash came where the game starts
  streaming level data.
- **No log names the file that failed.**

**Files checked (outside the game):**

- every resource of the three parts has an intact `RSC7` header and its
  data decompresses completely:
  - 13 `.ytd` (version 13);
  - 274 `nodes*.ynd` (version 1);
  - 7 `.ymap` (version 2).
- So no file is plainly corrupt. Whether the declared sizes in the header
  flags match is not checked (no documented size rule in the repo yet).

**Undo:** `undo_r1.py`. Afterwards the LML folder and `mods.xml` hold
exactly the 25 GTAForge folders and no test entry.

**Next (split up, owner):**

1. Minimap only (installed now).
2. If that passes: the paths as 274 `nodes*.ynd` replaced by name, instead
   of the whole archive (`setup_r1.py paths-ynd`).
3. Then bctls alone, if still needed.

**What this means for GTAForge (evaluation, decided after the split):**

- A mod that replaces a whole base-game archive (here `paths.rpf` in
  `update.rpf`) swaps every file in it for the author's copy, which may
  come from another game build. GTAForge cannot compare it with the game's
  own archive: that one is encrypted (rule 4).
- A cheap check before install can catch broken archives: every resource
  must decompress and keep its header. The files of this round would have
  passed it, so it does not explain this crash.
- If step 2 works and the whole archive was the cause, the better route is
  to install the archive's files one by one, by name (as with the `.ybn`
  files, A77), never the whole archive. The report would then warn: "Bu mod
  oyunun bütün bir arşivini değiştiriyor; dosyaları tek tek kurulur."
- If the minimap textures are the cause: a warning for old replacements of
  frontend textures (2016 files on build 3889).

### 16a. Split, step 1: minimap only — PASS (2026-12-12)

- **Result:** the game started cleanly and the pause map is expanded.
  - Quality is low and the east part of the map is black: these are the
    mod's own old 2016 textures, not GTAForge.
- **The crash did not come from the minimap.** The cause is the whole
  `paths.rpf` or bctls.
- **Known mods list:** Minimap Expansion was added by hash with "works (old
  low-resolution textures, east part missing)". The entry is keyed by
  `minimap_0_0.ytd`, so `.ytd` files can now be named by an entry; only
  files of a listed size are hashed.
- **Step 2 (installed now):** minimap removed. The paths go in as 274
  `nodes*.ynd` replaced by name (`setup_r1.py paths-ynd`), without bctls.
  - If it crashes: bctls alone.
  - If it passes: bctls added, for one last round.

### 16b. Split, step 2: paths as 274 single files — PASS (2026-12-12)

- **Setup:** the 274 `nodes*.ynd` from the mod's `paths.rpf`, replaced by
  name (`<FileReplacement>` without a game path).
- **LML:** all 274 were registered as streaming replacements.
- **Result:** the game started cleanly. In front of Pink Cage, traffic
  drives a little faster than normal.
- **Conclusion:** the contents of `paths.rpf` are fine. The crash came either
  from replacing the whole archive or from bctls.
- **Step 3 (installed now):** the 274 `.ynd` stay and bctls is added.
  - Crash: bctls is the cause.
  - Pass: replacing the whole archive is the cause. GTAForge then installs
    mods that replace a whole base-game archive file by file and says so in
    the report.
- **Test coordinate for the traffic lights:** Grapeseed, (2700, 4790, 46).
  It comes from two signal placements in
  `blaine_county_traffic_signals.ymap`, at (2692.8, 4808.6, 43.4) and
  (2710.1, 4767.4, 43.4).
  - **(inference)** How they were read: float triples in the map range,
    repeating every 128 bytes in the decompressed file. The `.ymap` layout
    was not decoded.

### 16c. Split, step 3: paths + bctls — PASS; round 1 closed (2026-12-12)

- **Result:** with the 274 `.ynd` and bctls together, the game started
  cleanly and did not crash.
- **Cause of the crash (certain):** replacing `paths.rpf` as a whole
  archive. The same files installed one by one, by name, work (A80).
- **bctls:** not the cause, but its traffic lights could not be verified in
  game. At (2700, 4790, 46) there is a highway and no junction is visible:
  - either the coordinate inference is wrong;
  - or the `hei_*` files are for the online map (A78).
  - Recorded as **"not verified"**, with no further test (owner).
- **Code:**
  - a copy of `paths.rpf` is opened, and its `nodes*.ynd` become one
    replace part, by name;
  - the report says "Bu mod oyunun bütün bir arşivini değiştiriyor; güvenli
    olması için dosyaları tek tek kurulacak" (A80; test
    `a_whole_paths_archive_is_installed_file_by_file`).
- **Known mods list:** Road Fix added as "works (when the files are installed
  one by one)".
- **Clean-up:** the test folders were removed with `undo_r1.py`.
- **Round 1 overall:** M4 (minimap) ✓, M5 (paths) ✓ through the per-file
  route, bctls unverified.

### 17. Round 2 candidate Grapeseed Revamped — no test (2026-12-12)

- **Archive contents:** a FiveM resource (`__resource.lua`) and one
  `GrapeseedRevamp.ymap.xml`. That is the text (XML) form of a `.ymap`,
  which a map editor converts. There is no binary `.ymap` and no `.ytyp`.
- **Why no test:** it measures neither of the two unverified routes (a
  game-named loose `.ymap`, a new `.ytyp`). GTAForge does not convert XML
  map files, and the folder is a FiveM build in any case.
- **Next candidate:** GTA V Remastered: Enhanced (Larcius, 6.0-SP). Its
  page and changelog mention `.ytyp` files and edits to existing
  placements, so it may cover both routes and the planned M6 test at once.
  The archive must be inspected before a test.

### 18. GTA V Remastered: Enhanced 6.0-SP — no test; loose Pink Cage test prepared (2026-12-12)

**Archive contents:**

- `GTA V Enhanced/vremastered/dlc.rpf`;
- `GTA V Legacy/GTA V Remastered Enhanced v5.6.oiv` (the Legacy build is
  5.6), uninstaller and Liberty City V Remix compatibility `.oiv`s.

**The Legacy `.oiv` does two things:**

- adds `dlc.rpf` as `update/x64/dlcpacks/vremastered/dlc.rpf`;
- replaces the game shader `common/shaders/win32_40_final/default.fxc` in
  `update.rpf`.

**The pack:**

- 194 `.ymap` and 37 `.ytyp`, all new names (`vremastered_*`);
- five `RPF_FILE` entries with overlay false, `EXTRACONTENT_LEVEL_PACK`;
- it only adds, and has no game-named placements.

**Conclusion: it measures neither unverified route**, so no test was set
up. For M6/M7: today GTAForge would refuse this `.oiv`, because the shader
step is a step other than building a map pack (`oiv_other_steps`).
Installing the shader means replacing a base-game file; open.

**Instead:** a loose test archive built from the verified Pink Cage pack
(`<WORK_DIR>\m5d\M5d loose Pink Cage (game-named ymap + ytyp test).zip`).
It holds the 17 files of `nopool.rpf` as loose files:

- three game-named `.ymap` (`hw1_16_strm_0`, `hw1_rd_critical_0`,
  `hw1_rd_strm_1`);
- two `.ytyp`;
- models;
- four game-named `.ybn`.

GTAForge's analysis (checked with a probe):

- one built map pack (`gfmap_desertos_pinkcage_ground_*`) with the notes
  "replace unverified" (3 `.ymap`) and "archetypes" (2);
- four collision replace parts by name.

The expected result is known from M1' (parking lot instead of the pool), so
the test measures both routes at once.

## 19. Loose Pink Cage test — PASS; M5d map part closed (2026-12-12)

- **Report:** "1 harita parçası · 4 değiştirme".
- **Result:** installed through GTAForge. At (313.5, −199.6, 56) the pool
  is replaced by the parking lot, and the player can stand on it. Removed
  from the Garage.
- **Verified:** a game-named loose `.ymap` replaces its block through
  GTAForge's built pack, and new `.ytyp` files load through that pack.
  - A79 closed.
  - The "henüz doğrulanmadı" report notes were removed.
- **Fix:** the finish screen now counts parts like the report, including a
  map mod's collision replacements ("1 mod kuruldu: 1 harita paketi, 4
  değiştirme").
- **Map part of M5d closed (owner).**
  - Supported:
    - ready packs as shipped;
    - loose map files in a built pack;
    - game-named collision by name;
    - `water.xml`;
    - a whole `paths.rpf` file by file (A80);
    - minimap textures by name: the 13 `minimap*.ytd` names, one replace
      part `minimap` (round 1; GTAForge code added at closing).
  - Not verified: bctls traffic lights.
  - Open for M6/M7: the Remastered shader step (`default.fxc`).
- **Next: M5 final test** with NaturalVision Evolved and GTA 5 Redux.

## 20. M5 final test scope (owner, 2026-12-12)

- **M5 final test:** NaturalVision Evolved only (Legacy, razedmods.com,
  "November 2026 Update").
- **GTA 5 Redux moved to the M6 test.** GTAForge refuses its `.oiv` XML
  edit steps today. Its source is also unclear: gta5redux.com claims v1.21
  for build 3889, but its authorship is not confirmed, and ModDB only has
  1.3 from 2018. It is tested together with M6 `.oiv` XML support, once a
  reliable source is clear.

## 21. M5 final test: NaturalVision Evolved (November 2026) — GTAForge cannot install it today (2026-12-12)

**Package:** "NaturalVision Evolved - Single Player Package.zip", 14.85 GB,
176 entries. The main install is three `.oiv` packages, about 11 GB in all.
The rest:

- 23 optional add-ons, each its own `.oiv`;
- ReShade shaders and `dxgi.asi`;
- an uninstaller `.oiv`.

**What the three main packages do** (`assembly.xml`, read without
extracting):

- **New packs** (Part Two and Three are only this): `NVE`, `NVE_2`,
  `NVE_3`, `NVE_carcols`, `NVE_vehicles`, … as
  `update/x64/dlcpacks/*/dlc.rpf`. The largest are about 3.7, 3.5 and
  1.9 GB. They are enabled by 15 `dlclist.xml` text inserts.
  - This part fits GTAForge's own-pack route (LML `<DlcRpf>`; `dlclist.xml`
    is not needed, A39). Whether each pack loads that way is not tested.
- **Whole base-game archives** in `update.rpf`: 20 `*_metadata.rpf` (base
  and `dlc_patch/mpheist`) and `cloudhats/v_clouds.rpf`.
  - A80 only allows `paths.rpf`, so this is not supported.
- **Files inside base DLC packs** (`mpheist`, `mpbiker`, …, about 15
  `dlc.rpf`) and in `update2.rpf` and `ptfx_hi.rpf`.
  - Not supported.
- **Loose game data files:** about 69 `.meta`, 69 `.xml`, 10 `.dat`,
  27 `.ymt`, 10 shaders (`.fxc`), `.ytd`, `.ypt`, a `.bik` video.
  - Only a few of these names have a confirmed game path (A63), so most are
    not supported.
- **Root code files:** `NVE.asi`, `NVE.bin`, `dinput8.dll`,
  `GTAV.HeapAdjuster.asi`, and the DLSS / FSR / XeSS libraries.
  - The `dinput8.dll` and Heap Adjuster here are copies of user
    dependencies.
- **Two `.bat` launchers.** GTAForge never installs or runs these.
- **11 deletes in the game folder,** among them `d3d11.dll`, `dxgi.dll`,
  `d3d12.dll` and `reshade-shaders` files. These are the user's own files
  (for example ReShade), and GTAForge never deletes them.

**Today's result:** the `.oiv` has steps other than a map pack or model
files (`text`/`insert`, `delete`, data files, archives), so the report
refuses it (`oiv_other_steps`). Nothing would be installed.

**Size and time if it were dropped anyway:**

- the archive is 14.85 GB and asks for the >2 GB confirmation (A44);
- unpacking it into the store copies about 15 GB, and the nested `.oiv`
  packages may be unpacked as well;
- on the test machine this is bound by disk speed and takes minutes.
- These figures are an estimate (not measured).

**Proposal:** the NVE install belongs to M6 (`.oiv` with text edits, data
files, archives inside base packs, a decision on deletes), like Redux. The
M5 final test is then closed as "analysed, refused correctly". The owner
decides.

## 22. App test hang (owner, 2026-12-12) — root cause and fixes

**Symptoms:**
- Doctor → Checks stayed empty, and Refresh did nothing.
- Disk usage stayed empty.
- A dropped 14.8 GB NVE zip showed only "Çalışıyor…".
- The process used almost no CPU, and nothing was logged after start-up.

**Root cause:** `doctor_run` took the database lock twice in one
statement. The `disabled_mods` and `reshade_auto` fields of the
`DoctorInput` literal each called `lock(&state.db)`. A temporary guard
lives until the end of its statement, so the second lock waited for the
first one forever, on the same thread. Every later command that needs the
database then waited behind it, including the disk usage cache and the
analysis.
- The bug came in with the ReShade auto-fix (2026-12-10). It shows up as
  soon as the Doctor runs with a game selected.

**Fixes:**
- **Doctor:** reads those values first, one lock at a time.
- **Disk usage scan:** holds the lock only to read the rows and to save the
  result, never while the disk is walked. It sends
  `disk-usage://progress` (folders and files read).
- **UI:**
  - the checks show a skeleton while they run;
  - the disk view shows a moving bar with "N klasör ve dosya tarandı",
    plus loading and error states;
  - the analysis strip estimates the time left from a live clock;
  - once the archives inside an archive go past the estimate, the strip
    shows "içindeki arşivler açılıyor · X yazıldı" with a moving bar,
    instead of standing at 100 %.
- **Disk view names:** they now match the Garage (clean names).

**Verified in the app** (dev build, test machine):
- the checks fill in;
- a disk scan takes under 1 s, and drill-down plus the Garage link work;
- the NVE analysis shows a bar, bytes, time left and Cancel, then the
  nested phase, and ends after 87 s.

**NVE finding (for the M6 plan):** the analysis ends with
`E_ARCHIVE_LIMITS`.
- The confirmed budget (A44) is the outer zip's unpacked size (about
  15 GB) plus 2 GB.
- GTAForge then unpacks the three nested `.oiv` packages as well (about
  11 GB more). The budget runs out at `NVE_chiliad/dlc.rpf`.
- The "Gereken" figure in the large-mod dialog (16 GB) also leaves the
  nested content out.
- Options for the owner:
  - count nested archive listings in the estimate;
  - do not unpack a nested archive that is itself a large package;
  - or keep the refusal until M6 handles NVE.

## 23. NVE budget decided, M5 closed (owner, 2026-12-12)

**Budget (owner's choice: count nested archives in the estimate).**
- Before the analysis, `intake::estimate` lists the nested archives in the
  zip's headers, without unpacking them:
  - a stored nested zip is listed in place, and so are zips inside it,
    down to the depth limit;
  - a deflated nested zip, or an `.rpf` / `.oiv` file, counts with its own
    size, and the estimate is marked "approximate".
- The budget is the outer content plus the nested content.
  - The confirmed limit (A44) is set from this budget, so the size cap
    plus 2 GiB, the ratio limit and the depth limit still apply.
  - A bomb inside a nested archive is still refused (test).
- The large-mod dialog shows the split: "dış arşiv 15 GB + içindeki 54
  paket ~15 GB".
- The free-space check before the analysis uses the same total.
- NVE measures 14.85 GB outer plus 14.88 GB nested (54 archives), which
  takes 0.07 s to read.

**Refusal reason.** An `.oiv` install package that GTAForge cannot install
now gets one note for all its packages ("Bu bir OIV kurulum paketi (53
paket). GTAForge bunu bugün kuramıyor …"). Below it comes one line per kind
of step it needs, with counts:

| Kind of step | NVE count |
|---|---|
| new DLC packs | 22 |
| text inserts | `dlclist.xml`, `gameconfig.xml` |
| whole game archives | 31 |
| files inside the game's own DLC packs | 26 packs |
| loose data files | 197 |
| `.asi` / `.dll` code | 12 |
| launchers (never run) | 2 |
| deletes | 52 |

The mod's row shows "OIV kurulum paketi: GTAForge bunu henüz kuramıyor
(M6a)". Before, each package got its own technical line, and packages that
start inside a DLC pack got no line at all.

The counts were checked on NVE's own 53 install scripts, read from the
zip into a scratch folder.

**M5 closed (2026-12-12).** M5 final = NVE inspected and refused with a
clear reason. Its install is M6a (`docs/milestones/M6a.md`). Then come
M4.5b and the rest of M6 (Redux). Roadmap updated.
