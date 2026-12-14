# M6a — NaturalVision Evolved install

Status: **closed 2026-12-14** (owner tests T1–T5 passed; result at the
end of this file). Approved by the owner 2026-12-12. A81 decided
(no `dlclist.xml` edit, LML `<DlcRpf>`), A84 decided (Sounds Pack out of
M6a). Before each game test the owner gets one short step (what to drop,
where to look; Z 2–3 m above the ground).

Order changed by the owner on 2026-12-12: M6a comes next, then M4.5b, then
the rest of M6 (Redux, add-on peds / weapons / sounds, …). NVE is popular
and must install.

Test material: the owner's download "NaturalVision Evolved - Single Player
Package.zip" (November 2026 update, 14.85 GB) in the Windows Downloads
folder. It is read from there and never moved.

## 1. What the package asks for (measured, M5d §21 and the report)

The package has 53 `.oiv` packages:

- Parts One, Two and Three of the main install;
- 23 optional add-ons, most with an INSTALL and an UNINSTALL package;
- one uninstaller.

The M5 report counts their steps (all packages together):

| Kind of step | Count | NVE examples |
|---|---|---|
| New DLC packs (`update/x64/dlcpacks/*/dlc.rpf`) | 22 | `NVE`, `NVE_2`, `NVE_3`, `NVE_vehicles`, … (Part 2 and 3 are only this) |
| Text inserts | 2 files | `dlclist.xml` (15 `<Item>dlcpacks:/…</Item>`), `gameconfig.xml` (an add-on) |
| Whole game archives | 31 | `*_metadata.rpf` (base and `dlc_patch/mpheist`), `cloudhats/v_clouds.rpf` |
| Files inside the game's own DLC packs | 26 packs | `mpheist`, `mpbiker`, `mpchristmas2017`, … |
| Loose data files | 197 | `.meta`, `.xml`, `.dat`, `.ymt`, shaders `.fxc`, `.ypt`, `.bik` in `update.rpf`, `update2.rpf`, `ptfx_hi.rpf` |
| Code files in the game root | 12 | `NVE.asi`, `NVE.bin`, DLSS / FSR / XeSS DLLs, `dinput8.dll`, `GTAV.HeapAdjuster.asi` |
| Launchers | 2 | `GTAV - RPH Launcher - … .bat` |
| Deletes | 52 | `d3d11.dll`, `dxgi.dll`, `d3d12.dll`, older NVE `.asi`, `reshade-shaders` files |

## 2. Rules that shape the plan

- **Never change an original game file.** `dlclist.xml`, `gameconfig.xml`
  and every target above live inside `update.rpf`, `update2.rpf` or other
  game archives. GTAForge does not edit them. It lets LML replace or add
  them at load time, as today (M5 §0).
- **The journal is the only writer.** Every step is undoable with Geri Al.
- **Nothing from the package is run.** That includes the `.bat` files and
  any installer.
- **Whole archives are never installed whole** (A80). They are installed
  file by file, by name or by game path.
- **No guessing** (rule 5). Every route that has not been verified gets a
  numbered assumption and a game test before it counts as done. The open
  ones are A81–A84 (section 5).

## 3. Features, in build order

Each step ends with tests on made-up fixtures, then a dry run of the real
NVE package. The report must show the right plan for NVE, and nothing is
installed until the game tests.

1. **OIV engine.** Read every step of an `assembly.xml` into one plan
   (today two partial readers exist: the map subset A39 and the name-only
   replacements). Each step becomes a planned GTAForge action, or a clear
   "not supported" line. This is the base for every later step. Public OIV
   documentation only (clean room).
2. **New DLC packs.** `add …/dlcpacks/X/dlc.rpf` goes to an LML
   `<DlcRpf>`, as today for map packs (A39). The `dlclist.xml` text inserts
   that enable those packs are **turned into these registrations**, not
   written into `dlclist.xml` (A81, which needs the owner's OK). Load order
   follows the package: Part One, then Two, then Three.
3. **Loose data files by game path.** The OIV gives each file's exact
   target, for example `update:/common/data/…` or `update2.rpf`. GTAForge
   installs it as an LML `FileReplacement` with that `GamePath`; `water.xml`
   (M3) already works this way. Shaders (`.fxc`), `ptfx_hi.rpf` and
   `update2.rpf` targets are not verified (A83).
4. **Whole archives, generalised.** A80 is extended from `paths.rpf` to
   any game archive an OIV replaces: open it (unencrypted only) and install
   each entry. The same metadata archive names exist in the base game and
   in `dlc_patch/mpheist`, so entries go by game path, not by name, so that
   the right copy is replaced (A82).
5. **Files inside the game's own DLC packs** (`mpheist` and others), by
   LML game path inside the pack. The path form for a base DLC pack is not
   verified (A82).
6. **Root code files.** `.asi`, `.dll` and `.bin` go to the game root
   through the journal (existing ASI rules, M3). `dinput8.dll` and
   `GTAV.HeapAdjuster.asi` are dependencies GTAForge already knows: if the
   user has them, the user's copy is kept and the report says so. The
   DLSS / FSR / XeSS DLLs are installed as mod files (never run by
   GTAForge).
7. **Delete steps.** Nothing is deleted. Each file that exists is moved
   aside through the journal (backed up, then removed), like the ReShade
   move (A72, A75). Geri Al puts it back. The report lists every file and
   says why (for example "eski ReShade dosyası: NVE kendi ReShade
   ayarlarını kullanıyor"). Files that are not there are skipped quietly.
   Protected originals are refused (policy).
8. **Launchers.** `.bat` files are not installed and never run. The report
   adds one line on what they would do (start the game through RAGE Plugin
   Hook) and that it is not needed.
9. **Optional add-ons in the report.**
   - Each add-on becomes a tick box, off by default. Its INSTALL package
     is used; its UNINSTALL package is not needed, because Geri Al undoes
     it.
   - Variants that exclude each other become one choice: trash density ×
     3, night vision green / white, sounds with or without vanilla sirens.
   - Add-ons that write into NVE's own packs (`dlcpacks/NVE/dlc.rpf` and
     others) are layered on top of NVE's pack with LML game paths. Undo
     then removes the layer only.
   - The "Gameconfig for Vehicle Mods" add-on is replaced by GTAForge's
     managed gameconfig (A32), and the report says so.
   - The "Sounds Pack" replaces whole audio archives. It stays not
     supported in M6a unless A84 is verified.
10. **Report, finish screen, Garage.**
    - NVE shows as one mod with its parts and chosen add-ons.
    - Sizes (about 15 GB in the store, hard-linked on the game's disk).
    - The moved-aside files.
    - Uninstall restores everything.

## 4. Game tests (owner, NVE itself)

| Test | What | Pass |
|---|---|---|
| T1 | Main install (Parts 1–3), no add-ons | Story mode loads; NVE weather and lighting visible at a fixed spot (coordinates given at test time); 10 minutes of driving, no crash |
| T2 | Geri Al of T1 | Game as before; the moved-aside files are back; `lml` clean |
| T3 | Simple add-ons: White Street Lights, Darker Nights, Parallax Roads | Each change visible; no crash |
| T4 | Add-ons that write into NVE's packs, plus one variant choice: High-Quality Weapon Decals, Brighter Emergency Lights, trash density | Visible; switching the variant works |
| T5 | Coexistence with the current setup (about 500 cars, maps, ReShade, managed gameconfig) | Loads and plays; the car limit is still managed |

**Estimate:** 5 game tests, plus 2–3 bisect tests if T1 crashes, as in
M5d round 1 where one whole archive was the cause.

## 5. Open assumptions (owner decisions, `docs/assumptions.md`)

- **A81:** NVE's `dlclist.xml` inserts are not written. Each listed pack
  is registered with LML `<DlcRpf>` instead (A39 has worked this way for
  map packs). Owner OK needed, because the owner's list said "dlclist.xml
  metin ekleme".
- **A82:** files inside base DLC packs and the two copies of the
  metadata archives are replaced by LML game path. The exact path form is
  verified in T1; until then, not verified.
- **A83:** shaders (`.fxc`), `update2.rpf` and `ptfx_hi.rpf` entries by
  LML game path. Verified in T1.
- **A84:** whole audio archives (Sounds Pack) by LML. Out of M6a unless a
  test passes.

## 6. Risks

- **A whole-archive crash** like `ERR_GEN_ZLIB_2` (A80). Mitigation: file
  by file, by game path; bisect parts if T1 fails.
- **LML path forms for base DLC packs or shaders do not work** (A82, A83).
  Mitigation: those parts are refused with a clear note and the rest is
  installed only if the owner agrees. NVE without them may look wrong, so
  ask first.
- **Size:** about 15 GB in the store plus hard links. The report and the
  Doctor show it (sizes feature). Analysis takes about 90 s with progress.
- **Load order and conflicts** with installed replace mods (for example
  another timecycle). The existing conflict rules apply (A76 wording).
- **Updates of NVE:** a new package replaces the old install as one
  undoable step. Later.
- **Clean room:** OIV format from public documentation only. Sources are
  listed in this file when used.

## 7. Done when

- The NVE report shows every step mapped to a planned action or a clear
  reason.
- T1–T5 pass, and Geri Al restores the game.
- Tests:
  - core: the OIV plan, each step kind, move-aside and restore, add-on
    choices;
  - UI: the add-on boxes, variants, moved-aside list, sizes;
  - fault injection on the new write paths.
- Docs updated: this file, `handlers.md`, roadmap, A81–A84.

## 8. Log

**2026-12-12, app check before coding (owner's request).**
- With the new budget (outer archive plus nested packages, about 30 GB),
  the NVE analysis runs to the end in the app: 205–288 s, with the byte
  count shown going only up (it used to drop when a nested archive was
  replaced by its content; fixed).
- The first full report was wrong. It offered 20 pieces of NVE as
  separate mods:
  - the `.asi` files;
  - its DLC packs, as add-on cars with renamed models (`mule3` →
    `mule3_2`);
  - its ReShade preset.

  Nothing was installed.
- **Fixed** (`engine::keep_oiv_files_whole`): files inside an `.oiv`
  folder can only be taken by a claim built from that package's
  `assembly.xml`.
- **Also fixed:** a mod with an OIV package GTAForge cannot install is
  not installed in pieces either. NVE's own ReShade files (`dxgi.asi`,
  `NVE.ini`, shaders, outside the packages) get the blocker
  `oiv_package_part`. Notes about single files inside the packages
  (sounds, ped parts) are left out; the package note explains the mod.
- The report now says "Kurulamaz · Kurulacak bir şey yok", followed by
  the package note and one line per kind of step.

**2026-12-12, OIV install (coding).**
- New: `oiv.rs` (reader, mapping), `handlers/oiv.rs` (one claim per main
  package), `mod_install::plan_oiv_part` (journal steps), uninstall of
  every LML folder of the part, the root `.bin` rule (A85, proposed).
- Dry run on the real NVE tree (fake game folder, nothing written to the
  game): 3 parts (Part One, Two, Three), 1766 file steps, 16 LML folders
  (13 + 2 packs, 1 folder of replacements), root files `NVE.asi`,
  `NVE.bin`, DLSS/FSR/XeSS libraries, data folder `NVE`; the existing ASI
  loader and Heap Adjuster are kept. Left out with a warning: 20 copies of
  `_manifest.ymf` and a few same-name shaders and data files
  (`oiv_skip_same_name`), `v_clouds.rpf` (holds another archive).
- Tests: `tests/oiv_install.rs` (install, uninstall with the set-aside
  file back, failing write changes nothing, companion files wait, `.bin`
  alone refused) and the handler/reader unit tests.
- A85 decided by the owner on 2026-12-13 (reversible, so the proposal
  stands).

**2026-12-13, T1 (owner): NVE installed, the game hangs before the logo.**
- The install worked: "3 OIV paketi kuruldu". Not installed, as expected:
  NVE's own ReShade preset and its `dxgi.asi`.
- The game froze twice on a black screen before the Rockstar logo, then
  showed "not responding". The owner closed it and did not use Geri Al.
- Logs (summarised; raw logs stay outside the repo):
  - The ASI loader loaded every `.asi`, including **two heap adjusters**:
    NVE's `GTAV.HeapAdjuster.asi` and the one the user already had under
    another file name. GTAForge kept existing files only by **same name**,
    so this was missed.
  - Script Hook V started normally and registered NVE's scripts.
  - LML parsed every NVE folder without errors.
  - The last file step before the hang was LML replacing
    `update:/x64/movies/rockstar_logos.bik` (NVE's logo video).
  - The user's ReShade (`ReShade.asi`) was loaded together with
    `NVE.asi`. NVE normally ships its own ReShade build as `dxgi.asi`.
  - Windows logged only "application hang", with no module.
- Suspects, not decided (no guessing): NVE.asi with the user's ReShade
  build; two heap adjusters; the logo video through LML.
- Bisect step 1 (owner's plan): NVE's ASI part (`NVE.asi`, `NVE.bin`,
  `GTAV.HeapAdjuster.asi`, DLSS/FSR/XeSS libraries, the `NVE` folder) was
  set aside with a journaled plan: backed up, removed, verified. It was run
  by a temporary helper with its own journal in `<WORK_DIR>`, because
  Claude's shell cannot reach the app's real database. **It must be
  reverted with the same helper before Geri Al or uninstall in the app.**
  The DLC and LML part stays in place.

**Gaps seen in T1, to fix later in M6a:**
1. `v_clouds.rpf` is not installed: it holds another archive, so NVE's
   clouds are missing.
2. Eight files are not installed because one name stands for several
   different files: the shader `update2.rpf/.../default.fxc`,
   `mpheist/.../vehicles.meta`, `_manifest.ymf` (20 copies), and others.
   These need their game path (A82/A83 forms).
3. The "Tanınmayan 713 dosya" line: about 686 of them are files of the 27
   optional add-on packages and the 23 uninstall packages; about 30 are
   NVE's ReShade shader folder (`ReShade Shaders/reshade-shaders`). The
   report should name these groups instead of calling them unrecognised.
4. The finish screen lists "Kurulmadı: NVE / dxgi.asi" in red, like an
   error. These were left out on purpose. Say so ("bilerek kurulmadı"),
   and say it with the actual reason (NVE's ReShade waits for the package
   step; a ReShade is already installed).
5. **A same-kind file under another name** (a second heap adjuster) must
   not be installed next to the user's one. A rule is needed: known
   tools, recognised by content or name family, are kept once. To be
   written as an assumption, then asked.
6. The report's header lists blocked parts ("ReShade preset'i + … + ASI
   eklentisi olarak tanındı") as if they were installed.

**After T1 (2026-12-13), built:**
- A89 and A90 decided and built (`docs/assumptions.md`): the Bink 1 logo
  movie stays out by default with a tick box; a second heap adjuster (or
  ReShade) under another name is not installed.
- Gap 2: the `update2.rpf` files (default.fxc and the vehicle shaders)
  now install as `update2:/…` (A91). The DLC-archive files and
  `_manifest.ymf` stay out, with their reason.
- Gap 1: `v_clouds.rpf` stays out: NG-encrypted inside (rule 4) and a
  whole-archive replacement crashed before (A80). Waits for the owner.
- NVE's ReShade preset installs with its shaders and textures below
  `reshade-shaders/` (A91); its `dxgi.asi` stays out (A90, A92 open).
- Gap 3: the files of the optional add-ons and uninstall packages are
  counted as the package's unused files, by group, not as unrecognised.
- Gap 4: the finish screen shows parts left out on purpose as
  "Bilerek kurulmadı: … — <reason>", not as a warning.
- Gap 6: the report header names only the parts that install.
- An info line for heavy graphics packages (shader replacements): FPS may
  drop; when the package brings DLSS/FSR libraries, the line says where
  to turn them on.
- The two journal changes made outside the app during T1 (logo movie,
  second heap adjuster) were reverted with the same helper; the game
  folder matches the app's database again. The helper was deleted.
- Next owner step: remove NVE in the Garage, install it again with this
  build, compare daylight at Legion Square.

**T1 re-install (owner, 2026-12-13):** NVE installed again with the new
build: report "1 görsel preset · 3 OIV paketi", movie box unticked, finish
screen "Bilerek kurulmadı: dxgi.asi". The game started and NVE works (night
seen; daylight not checked yet). FPS stays well below the usual cap. The
first start compiled ReShade's effects for about 2 minutes; ReShade keeps
the compiled effects in its cache folder (`IntermediateCachePath`, cache
on), which held about 1800 files afterwards, so later starts should be
faster; the next start checks it. No NVE tab in stock ReShade, so A92 was
decided and built (the package's own ReShade build, by choice).
v_clouds.rpf: no (rule 4), backlog.

**App fixes found during T1 (2026-12-13):**
- White window at start in dev mode: a second Vite rewrote the running
  server's dependency cache (`docs/dev-setup.md`); `npm run dev` now stops
  first when port 1420 is taken. Production has no Vite; a root error
  boundary shows a reload button instead of a blank window.
- Install button gone after a page change during a long analysis: the
  result went to the page that was gone. The Kurulum state now lives in a
  store (`store/installSession.ts`); progress is heard on every page, and
  a running analysis or install shows in the side bar.
- Waiting for the app to start: `tools/start-app.sh` waits at most 2
  minutes for the app's own start line.

**A92 test (owner, 2026-12-13):** the build loaded (one ReShade, 6.6.2),
no crash, NVE effects loaded, but no NVE add-on and so no DLSS/FSR. Cause
and fix in A92 (load order: the build must keep the name `dxgi.asi`).
Performance seen: 60 FPS with the GPU about half busy, system RAM nearly
full. Facts found:
- NVE's README: the in-game **MSAA must be off** for its volumetric
  clouds; Shader Quality Very High and DirectX 11 are required. The test
  machine had MSAA and reflection MSAA at 4x and V-Sync on (game
  settings file), which can explain part of the FPS loss and a fixed 60.
- The "Performance Boost" add-on changes only timecycle weather files and
  `visualsettings.dat` (less lighting, shorter draw distance for peds,
  cars, shadows): it helps the GPU, not RAM.
- No RAM line in the report for now: the 14.4/15.8 GB was the whole
  system (other programs included), NVE's README names no RAM need, and
  the game's own use was not measured. The next test measures it (task
  manager, the game's process); decide the line after that (no guessing,
  rule 5).

**Garage and Kurulum fixes (2026-12-13):** the ReShade build choice can be
switched in the Garage; the last finish screen on the Kurulum page goes
when a mod is removed, disabled or rolled back, and when a new batch
starts.

## Owner test 4 and A94 (2026-12-13)

- **A93 closed.** With Generic Depth off and MSAA off, the game started with
  NVE's ReShade build and the NVE tab (DLSS, Frame Generation).
- **A94.** MSAA off for mods whose documents ask for it: a tick box in the
  report, on by default, and a switch in the Garage. `settings.xml` is
  changed through the journal; removal and Geri Al bring the old values
  back.
- **Tip.** The report and the finish screen give the NVE tip:
  - End → NVE → Graphics → DLSS;
  - Frame Generation 2x, because 3x–4x adds lag and image errors when DLSS
    comes from outside the game;
  - there is no Reflex option;
  - do not change settings while ReShade shows "Compiling".

## T2 — Geri Al of NVE, checked on the test machine (2026-12-13)

Before Geri Al, the owner's hand edit of `settings.xml` was undone, and
MSAA was turned off again with the new Garage switch. That put it under
A94: a `gameSettings` transaction, with 4,4 remembered.

"Son kurulumu geri al" then listed NVE only and removed it in one
transaction, followed by a `gameSettings` transaction that set MSAA back
to 4,4.

The check covered every file the install and the three later ReShade
switches touched (1,844 paths) against the journal's own records:
- **Files the install created:** none of the 1,842 is left. The 155
  folders it created are gone, except for the three below. `lml/` has no
  NVE folder left.
- **Files the install replaced** (`ReShade.asi`, `ReShade.ini`):
  - `ReShade.asi` is byte-for-byte the user's own file again, and
    `dxgi.asi` and `NVE.asi` are gone;
  - `ReShade.ini` has the user's `PresetPath` again and an empty
    `DisabledAddons` (it had none before; ReShade reads both the same).
- **`settings.xml`:** MSAA and reflection MSAA are back to 4, and the
  remembered values are cleared.
- **The database:** no NVE rows are left.

**Not removed, by design.** These are files the game wrote while it ran,
not files GTAForge installed, so GTAForge leaves them:
- NVIDIA NGX log files in `NVE/Libraries/DLSS/data/`, which keeps the
  `NVE/Libraries/DLSS` folders;
- NGX log files in `data/`;
- `ReShade2.ini`;
- the game's Frame Scaling in `settings.xml`. NVE's add-on set it to 2/3
  on its first start, and its value before NVE is not known.

**Open.** The owner starts the game once after Geri Al.

## T3–T5 (next)

- **T3:** simple add-ons on top of NVE: White Street Lights, Darker
  Nights, Parallax Roads. Each one should be visible, with no crash.
- **T4:** add-ons that write into NVE's packs (High-Quality Weapon
  Decals, Brighter Emergency Lights, trash density), plus one variant
  choice. Switching the variant must work.
- **T5:** NVE together with the full current setup (about 500 cars, maps,
  ReShade, managed gameconfig). The game loads and plays, and the car
  limit is still managed.

The optional add-ons are selectable now (A96): tick boxes in the report,
and a switch in the Garage. Settings that NVE changes itself come back
with its removal (A95).

**T3+T4 in one test (owner 2026-12-13).** Install NVE with White Street
Lights, Darker Nights, Parallax Roads and More Trash Density (an add-on
that writes into NVE's packs). Check the street lights and the roads at
night, and the trash in an alley. T5 follows when this passes.

### T3+T4, first run — black screen after the intro (owner 2026-12-13)

**Seen.** NVE was installed again with four add-ons and its own ReShade
build. Twice the game stopped on a black screen after the intro, as in
A93 before its fix.

**Cause (found from the journal, not the add-ons).** In one install, both
the preset step and the ReShade build step change `ReShade.ini`. Each built
its file from the copy on disk, so the preset step, which ran last, wrote
`DisabledAddons=` back to empty. Generic Depth was on again, which is the
A93 black screen. The earlier A93 check switched the build in the Garage,
a separate step, so it did not show this.

**Fix.** An install now writes `ReShade.ini` once, with both changes
(`mod_install`, test in `oiv_install.rs`). On the test machine the Garage
switch was turned off and on again, through the journal; `DisabledAddons`
is `Generic Depth` again and the add-ons were not touched.

**Also changed after this run.**
- The finish screen lists the add-ons installed, and no longer shows the
  package's own ReShade build as "left out on purpose".
- The report shows the choices first (ReShade build, MSAA, movie,
  add-ons, conflicts). Notes, warnings and file lists are under a folded
  "Ayrıntılar" section, with the warning count on it.
- The add-on list has a search box and a "ticked only" filter.
- A tick on an add-on no longer analyses the whole mod again; it changes
  the report in place, and the box changes at once.

NVE's own settings file (`NVE.ini`, Frame Generation and so on) is the
mod's file: Geri Al removed it and the new install brought NVE's default.
The owner sets those again in NVE's menu.

## Result — M6a closed (owner 2026-12-14)

**T3+T4, second run ✓.** After the `ReShade.ini` fix, the game started
with NVE, its own ReShade build, MSAA off and four add-ons (White Street
Lights, Darker Nights, Parallax Roads, More Trash Density). At Legion
Square at night the nights were clearly darker, the street lights white
and the road surfaces had depth. The owner skipped the daytime trash look;
LML's log on the test machine shows the three More Trash Density files
(`procedural.meta`, `v_bush.ytyp`, `v_rubbish.ytyp`) added from the
add-on's folder, and no other folder provides them.

**T5 ✓.** NVE runs together with the owner's full setup (cars, maps,
scripts, managed gameconfig).

**Done-when check (section 7).**
- Report: every step mapped or a clear reason; choices first, details
  folded (T3+T4 follow-up).
- T1–T5 passed; Geri Al restored the game (T2).
- Tests: OIV plan and step kinds, move-aside and restore, add-on choices
  and the Garage switch (`oiv_install.rs`); UI boxes, variants, search,
  finish screen (`mods.test.tsx`); fault injection on the OIV install and
  on the Garage add-on switch; the `gameSettings` transaction rules.
- Docs: this file, roadmap, A81–A96; NVE is in the known mods list
  (`data/known-issues.json`, keyed by its `NVE.asi`) as working, with the
  advice: its own ReShade, MSAA off, no logo movie; `v_clouds.rpf` is not
  installed (encrypted inside, rule 4).

**Left for later.** `v_clouds.rpf` (A91, backlog); the Sounds Pack (A84,
M6); High-Quality Weapon Decals and Brighter Emergency Lights were not
looked at in the game, only installed by the same path as the four above.
