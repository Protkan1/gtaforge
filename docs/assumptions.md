# Assumptions and decisions

Rule (spec §14): anything about GTA V formats/behaviour we are not sure of is
written down here and confirmed by the project owner before code depends on it.

Status: **D** = decided by owner · **V** = needs verification in the real game ·
**O** = open question for the owner · **X** = obsolete.

---

## A1 — Shipping CodeWalker's `magic.dat` · X

Superseded by A9. GTAForge does not use CodeWalker, so no `magic.dat` ships.
If NG support is ever approved (roadmap step (c) in `docs/rpf-format.md`), all
key material is extracted at runtime from the user's `GTA5.exe` and cached
in AppData, keyed by the exe hash. No key or key-derived table goes into the
repo or the installer.

## A2 — OPEN-encrypted add-on `dlc.rpf` loads via OpenIV.asi · D (verified 2026-11-29, via LML)

**Result:** a GTAForge-built OPEN `dlc.rpf` (stored and deflated) loads and
the car spawns, through LML `<DlcRpf>` and **without** OpenIV.asi
(`docs/manual-tests/A2-gtaforge-dlcrpf.md`). The OpenIV.asi path itself was
not tested (OpenIV.asi is not installed).

Original text:

We assume a `dlc.rpf` that GTAForge builds with **OPEN** encryption (no AES/NG)
and puts under `mods/update/x64/dlcpacks/<name>/` is loaded by the game through
OpenIV.asi. **This is the first item on the M2 manual test list.**

Since RPF-a the owner can check this before M2 with the example tool:

1. Take a working add-on car pack (a `dlc.rpf` that already loads in the
   game). Extract it with OpenIV into a folder, keeping `vehicles.rpf` etc.
   as **folders** named `*.rpf`.
2. `cargo run -p gtaforge-rpf --example rpftool -- pack <folder> dlc.rpf`
3. `cargo run -p gtaforge-rpf --example rpftool -- list dlc.rpf` and compare
   with OpenIV's view of the original.
4. Replace the original `dlc.rpf` in `mods/update/x64/dlcpacks/<name>/` with
   ours (keep a copy of the original), start story mode and spawn the car.
5. Repeat with `--deflate`. Results also settle A15, A16 and A18.

## A3 — gameconfig.xml is produced by patching the user's own file · D

We read the original `gameconfig.xml` from the user's own `update.rpf` and raise
pool sizes using a build-aware table in `data/`. The patch must be
**idempotent**, and a test in M4 checks this.

Note: reading `update.rpf` needs NG decryption unless the research in A10 finds
another way. M4 depends on how A10 turns out.

## A4 — `update.rpf` editing strategy · V (measure in M2)

The default is: copy → edit the copy → verify → swap atomically, after taking one
clean backup. M2 measures how long this takes for a 100-car batch. If it is too
slow, the alternative is in-place editing protected by the journal and the
clean backup. The disk check requires about 2× the size of `update.rpf` free.

Depends on A10: if dlcpacks can be registered without editing `update.rpf`,
this whole step goes away for add-on installs.

## A6 — App data folder is `%APPDATA%\app.gtaforge.desktop` · D

This is Tauri's `app_data_dir` for the bundle identifier `app.gtaforge.desktop`.

## A7 — Orphaned sidecar process · X

Obsolete: there is no sidecar any more.

## A8 — Checkout path with an apostrophe · D (dev only)

`tauri-winres` writes `'` as `\'` in `resource.rc`, which RC.EXE cannot read.
The owner moved the repo to a path without an apostrophe. Keeping it in place and
setting `CARGO_TARGET_DIR` outside the checkout also works
(`docs/dev-setup.md`).

## A9 — CodeWalker · D

The owner decided (2026-11-27) that GTAForge does not use CodeWalker and will
not ask for permission. The RPF7 library is written from scratch in Rust,
clean-room, from public documentation only. The rules and the disclosure are in
`docs/rpf-format.md`. The submodule and every reference to it have been removed.

## A11 — Enhanced Steam app id and Rockstar registry key · V (partly)

- Steam app id **3240220** for Enhanced was confirmed on the owner's machine
  (2026-11-28). Discovery found and rejected the Enhanced install.
- Seen on the test machine (2026-12-22): the Enhanced key is `...\GTA V Enhanced`,
  and on Steam installs the value is `InstallFolderSteam`. The key
  `...\GTAV Enhanced` was an assumption and is still tried. The Legacy key `...\Grand Theft Auto V` is the
  well-known one.
- The Epic manifest match uses `DisplayName` / `LaunchExecutable` and is not
  yet verified on a real Epic install.

## A12 — Exe version numbers · D (verified 2026-11-28)

- `GTA5.exe` FileVersion is `1.0.<build>.0`, and the build is the third
  number: 3889 on the owner's machine.
- `ScriptHookV.dll` FileVersion is
  `<legacy build>.<rev>.<enhanced build>.<rev>`: `3889.0.1158.13` for release
  "v3889.0 / 1158.13". For Legacy, the first number must equal the game build.
- pelite word order: see `docs/game-detection.md`.

## A13 — Dependencies without a known hash are never installed · D (proposed; LML pinned 2026-11-29)

LML 0.4 Build 9692 is now pinned (`lml_beta_0414.zip`, owner download) and
its file layout is recorded (`docs/manual-tests/T1-lml-install.md`):
the `ModLoader\` folder goes into the game root; the entry point is
`version.dll`. Script Hook V is still unpinned.


LML and Script Hook V publish no checksum. GTAForge therefore cannot install
them until a hash is pinned. The owner downloads the official file once, and
we add its sha256 to `data/dependencies.json`. Until then GTAForge only links
to the official page. LML's install file layout is also unknown (test T1 in
`docs/rpf-options.md`).

## A14 — HeapAdjuster / Packfile Limit Adjuster hashes come from VirusTotal links · D (verified 2026-11-29)

**Result:** the owner's downloads match exactly:
`225d5d-HeapAdjuster-ini.zip` = `a7f8ca3d…2524`,
`f817a9-PackfileLimitAdjuster.zip` = `b3d17fc9…5479`. So the VirusTotal hash
is the hash of the uploaded zip.


The only hash shown on these pages is inside the VirusTotal link. We assume it
is the hash of the uploaded archive. If the file the owner downloads does not
match, the install is refused, and the hash will be corrected from that
download.

## A10 — Registering dlcpacks without editing `update.rpf` · D (LML is the default backend, owner 2026-11-29)

**Update 2026-11-29:** T1, T2, T3 and T5 passed on Legacy 3889
(`docs/manual-tests/`). LML loads add-on `dlc.rpf` packs and loose add-on
cars without touching `update.rpf` and without OpenIV.asi. Still open: T4
(gameconfig), T6, T7, T8 (scale), and the LML licence terms
(`docs/licenses.md`).


**Result (2026-11-27), see `docs/rpf-options.md`.** Lenny's Mod Loader says it
can do three things without editing `update.rpf`:

- load `dlc.rpf` packs;
- load loose add-on vehicles;
- replace `gameconfig.xml`.

None of this has been tested yet, and LML's license is not stated. Next steps:
the owner runs tests T1–T8, then decides whether to adopt LML as a backend. NG
work (step (c)) stays on hold.

Original question:

Question: can extra dlcpacks be loaded without changing
`update.rpf/common/data/dlclist.xml`? For example, an ASI loader that registers
dlcpacks itself. If so, add-on installs need neither NG decryption nor any
`update.rpf` edits. The findings go into `docs/rpf-options.md`, covering
licenses and compatibility with the latest Legacy build. No code is written
until the owner has seen the report.

## A15 — RPF7 layout details our writer chooses · D (verified in game 2026-11-29)

Verified by A2: the game loads archives with this layout
(`docs/manual-tests/A2-gtaforge-dlcrpf.md`). A pack made by another tool
also has root 0 / empty name and a name table padded to 16.


Not stated in any source we could read (`docs/rpf-format.md`, S1–S5):

- the root is entry 0 with name offset 0 and an empty name;
- the name table is padded to 16 bytes and the header stores the padded length;
- data starts at the first 512-byte block after the name table, and each file
  is zero-padded to a block boundary;
- a nested archive's offsets are relative to its own start.

Our reader also treats data that overlaps the header/TOC/name table as
corrupt. Checked by the in-game test in A2.

## A16 — Entry order and nested archives · D (verified in game 2026-11-29)

Verified by A2. A third-party pack sorts children too but does not lay
runs out breadth-first; the game accepts both, so only "children
contiguous, sorted by lower-cased name" matters as far as we know.


We assume the game accepts children of a directory as one contiguous run,
sorted by lower-cased name, laid out breadth-first, and nested `.rpf` files
stored as uncompressed binary entries. The sort order matters if the game
looks names up by binary search; no source says which order it expects.
Checked by the in-game test in A2.

## A17 — Name rules · D (proposed)

Names are UTF-8, at most 1024 bytes, no `/`, `\`, NUL, `.` or `..`. Paths are
unique ignoring ASCII case. These are our own safety rules, not documented
format limits.

## A18 — Compression default · D (owner 2026-11-29: `.meta`/`.xml` deflate, resources and nested `.rpf` stored)

**Update 2026-11-29:** both stored (A2a) and deflated `.meta`/`.xml` (A2b)
load in the game. The third-party pack also deflates its `.meta`/`.xml`.
Still the owner's choice; proposal: make `Deflate` the default for add-on
packs (smaller, same as common tools), keep nested `.rpf` and resources
stored.


The format allows raw-DEFLATE binary entries (S3), but we do not know which
file types the game accepts compressed inside an add-on `dlc.rpf`. The
builder therefore stores everything uncompressed by default;
`Compression::Deflate` is opt-in. Question for the owner: keep "uncompressed"
as the default for add-on packs, or test compressed packs in the game?

## A19 — Resources of 16 MiB or more · D (writing since 2026-12-15)

**2026-11-29:** no sample yet. The avantcps car (LEGACY and ENHANCED) has no
resource of 16 MiB or more (largest 11 099 575 bytes). `rpftool inspect`
prints the raw size field and first 16 bytes of every resource and flags
`size=0xFFFFFF` entries, ready for the next large car.

**Second sample, 2026-11-29:** an HD add-on car with a 15.3 MB texture
dictionary, still below 16 MiB, so no sentinel to study.

**First real sample, 2026-12-01:** an add-on car with three resources of
16 MiB or more (`.yft` 24 730 614 bytes, `.ytd` 44 934 382, `_hi.yft`
24 730 614). All three have the size field at `0xFFFFFF`, and their first
bytes are `52 53 01 37` / `52 53 02 37`, **not** `52 53 43 37` ("RSC7"):
in a large resource the third byte of the magic is a size byte. S3's
formula (bytes 7, 14, 5, 2) gives sizes that match the block gaps to the
next entry (24 730 624 and 44 934 656 bytes of space, i.e. padding of 10
and 274 bytes, under one 512-byte block). So the reader's formula is
confirmed on real data; the earlier doubt about byte 2 is answered. The
owner rule below was applied (the car got its own LML pack, unchanged) and
the car works in the game (owner, 2026-12-01). Writing such resources
(merging these cars) stays off: **owner decision 2026-12-01**, the separate
pack works.

**Writing, 2026-12-15 (owner: the Mai Shiranui ped pack stopped at
install with a 21 MB `.ytd`):** the writer stores such a resource the way
the first real sample does: size field `0xFFFFFF`, the real size in
header bytes 7, 14, 5, 2. Those bytes of the loose file (magic byte 2,
version bytes 5 and 7, graphics-flags byte 14) are lost in the archive, so
the reader gives them back: `C`, 0, 0 and byte 2 of the entry's graphics
flags. The writer only stores a resource this restores exactly (version
below 256, every version seen so far); otherwise the part is blocked at
analysis (`can_store`), never at install. Test: a 21 MB `.ytd` and a
16 MiB − 1 `.yft`, also in a nested archive, read back byte for byte;
built ped packs are checked byte for byte before install. Game test with
the Mai pack open. Cars with such resources still get their own pack
unchanged (owner rule below); map and ped packs GTAForge builds now hold
them.

**Owner rule until A19 is solved:** a car with any resource of 16 MiB or
more is never merged and GTAForge writes no RPF for it. A ready OPEN
`dlc.rpf` is installed unchanged as its own LML mod (`<DlcRpf>`, verified
in T2); loose files are installed as loose files (`<StreamingFiles>` /
`<DataFiles>`, verified in T3). The report shows a short note, and the
limit advisor counts the archives of such packs.


The 24-bit size field of a resource entry is a sentinel at `0xFFFFFF`. S3
says the real size is then rebuilt from bytes 7, 14, 5 and 2 of the data,
but byte 2 is inside the `"RSC7"` magic, so the claim looks incomplete. Our
reader implements S3's formula (a wrong size fails the bounds check, it does
not panic). Our writer **refuses** resources of 16 MiB or more until this is
confirmed. Large HD `.ytd`/`.yft` files hit this limit, so it needs a
decision: the owner could check an existing large resource in a real
add-on `dlc.rpf` (size field and first 16 bytes) for us.

## A20 — Documentation sources derived from CodeWalker · D (owner, 2026-12-21)

S2 and S3 say they were written with help from CodeWalker's source code. We
read only their prose and field tables, never code, and copied nothing. Under
clean-room practice, facts from a spec someone else wrote are allowed, but the
owner should confirm this is acceptable.

Decision (owner, 2026-12-21): accepted. Facts from public format
documentation may be used; the source code of the tools stays off limits.
Recorded in `docs/rpf-format.md`.

## A21 — Names inside resources do not matter for a renamed add-on car · D (verified 2026-11-29, T8)

`vehicle_rename` renames `.yft`/`.ytd` files and every text reference, but
never edits resource bytes. We assume the game links model, textures and
handling only through file names and the `.meta` fields. Hint: the avantcps
resources do not contain the string `avantcps` at all. Verified when the
renamed copies spawn in the T8 stress test.

## A22 — Model names up to 11 characters are safe · D (verified 2026-11-29: `avantcps100` spawns)

`vehicle_rename::MAX_MODEL_NAME = 11` (e.g. `avantcps100`). No source states
the game's limit for `modelName`/`gameName`; 11 is our own bound, checked
in T8 with `avantcps01`…`avantcps100`.

## A23 — Several cars in one add-on pack · D (verified 2026-11-29: 1, 40 and 50 merged packs of 10 cars)

For the merged-pack stress test (`stress build-merged`) we assume one
`content.xml` may list several files of the same type
(`VEHICLE_METADATA_FILE`, `HANDLING_FILE`, `VEHICLE_VARIATION_FILE`,
`VEHICLE_SHOP_DLC_FILE`, one per car under `common/data/<car>/`), that all
cars' resources can share one nested `vehicles.rpf`, and that one shared
`vehiclelayouts.meta` / `dlctext.meta` per pack is enough when the source
copies are identical. File types come from the source pack's own
`content.xml`. Checked when cars from a merged pack spawn (T8).

## A24 — `chandlingobject` sets the add-on car limit · D (verified 2026-11-29, T8)

With the community gameconfig (`chandlingobject 2500`) 400 cars load and
450 crash while the game mounts its own `handling.meta` files; raising only
`chandlingobject` to 5000 lets 450 and 500 load. Limit-advisor rule (build
3889): `setting = max(community value, ceil500(1.25 × (2100 + H)))`, with
`H` = handling items (`CHandlingData` + non-NULL `SubHandlingData`) of all
installed add-ons. Still assumed: that sub-items count at most once each,
and that the base-game usage (≤ 2100) stays the same until the next game
update. Details: `docs/manual-tests/T4-T8-limits.md`.

## A25 — `carcols.meta` ids can be given new values · V

Conflict resolution (M2 2.5) may change a pack's own modkit / siren / light
id in `carcols.meta` (`Kits|Sirens|Lights/Item/id@value`). Seen in real
packs: `carvariations.meta` refers to kits by **name** (`1254_m3g80_modkit`),
and to sirens/lights by number (`sirenSettings` / `lightSettings value`),
usually base-game ones. We assume the game identifies a kit by its numeric
id, that the kit name may keep its old number prefix, and that base-game
ids are below the highest id seen in installed packs (base-game ids are not
known). To be checked in the game with two cars that share a modkit id.

## A26 — Merged-pack details · V

`vehicle_pack` (M2 2.6) relies on what real packs show, not on documents:
- loose `.meta` files get the `content.xml` type that real packs give files
  with the same root element (`CVehicleModelInfo__InitDataList` →
  `VEHICLE_METADATA_FILE`, `CHandlingDataMgr` → `HANDLING_FILE`,
  `CVehicleModelInfoVariation` → `VEHICLE_VARIATION_FILE`,
  `CVehicleModelInfoVarGlobal` → `CARCOLS_FILE`, `CVehicleMetadataMgr` →
  `VEHICLE_LAYOUTS_FILE`, `CExtraTextMetaFile` → `TEXTFILE_METAFILE`,
  `ShopVehicleDataArray` → `VEHICLE_SHOP_DLC_FILE`);
- a listed nested archive with the car's resources is merged into the
  shared `vehicles.rpf`, except archives under `vehiclemods` (tuning parts),
  which keep their own archive;
- language packs (`x64/data/lang/*.rpf`) are not listed in `content.xml`
  (the real pack does not list them; `dlctext.meta` points to them), and
  two cars with language packs never share a pack, because GXT2 text files
  cannot be merged without a documented format;
- a merged pack lists only **one** `TEXTFILE_METAFILE` (`dlctext.meta`):
  the one of the car that ships language packs, otherwise the first car's.
Checked in the game with the first merged real cars (M2 manual test).

## A27 — Nested `.rpf` files that are not OPEN RPF7 · V

Two real packs (same author) contain `x64/data/lang/americandlc.rpf`
whose first bytes are not the RPF7 magic. What it is was not determined
(rule 5: no guessing). GTAForge copies such a file byte for byte into the
merged pack at the same path and treats a language `.rpf` as "has name
text". Checked in the game: the car's name should show as with the
original pack.

## A28 — Display names from a pack's GXT2 text · V (display only)

The report and the Installed screen show "Make Model" from the car's own
`x64/data/lang/americandlc.rpf/global.gxt2` (layout: source S6). Keys are
the Jenkins one-at-a-time hash of the **lower-cased** label: on a real pack
`joaat("bmw")` is exactly the key of the "BMW" text. In the same pack the
model text is keyed by its own text (`joaat("m3 g80")`), not by the
`gameName` label, so the game may not show it. Rule: use the make and
`gameName` labels; if only the make is found and the file holds exactly one
other text, show that one as the model; otherwise fall back to the cleaned
file name. This affects only what GTAForge shows, never what it installs.

## A29 — Note classes: blocker / warning / info · D (owner, 2026-11-29)

Every detection note is one of three classes:

- **blocker:** the part cannot be installed (encrypted or unreadable pack).
- **warning** (`--warn` colour, counted in the summary): a real problem the
  user should look at — missing model/LOD/content files, broken XML, no
  name text, no vehicle models, low confidence (score below 70), a
  conflict, or an engine sound that is neither shipped by the mod nor the
  name of a base-game vehicle (`audio_unknown`; what the game does with an
  unknown sound name was not checked, so GTAForge only points it out).
- **info** (neutral, not counted): facts that need no action — a base-game
  engine sound (`audio_reused`; most add-on cars use one), a large
  resource installed as a separate pack (A19), the chosen variant,
  ignored files.

## A30 — Manual mapping targets · D (GTAForge, owner to confirm)

Unrecognised files are never installed unless the user maps them (M2
2.10). Targets offered in M2:

- **Kurma** (default);
- **game folder**: only `.asi`, `.dll` and `.ini`, never replacing an
  existing file, protected originals refused (`policy.rs`);
- **`scripts\`**: the path below a `scripts/` folder of the mod is kept,
  otherwise the file name.

Mappings are stored per mod (`mod_answer`, key `map:<file>`), installed
through the journal as a separate "manual" part and removed with the mod.
The dialog warns that `.asi`/`.dll` files run when the game starts.
`lml\` and `mods\` targets are not offered yet: placing loose files there
needs mod-type knowledge (handlers, later milestones).

## A31 — Limit advisor, read-only part · D (GTAForge, 2026-11-29)

`core::limits` (M2 2.7) uses the per-build numbers in `data/limits.json`
(3889: base handling usage at most 2100, 25 % margin, rounded up to 500,
base game about 3 750 archives). It finds the LML mod that replaces
`common/data/gameconfig.xml`, reads `chandlingobject` and `ArchiveCount`
from it and `packfile_list_size` from `PackfileLimitAdjuster.ini`, and adds
the handling items and archives of installed and planned GTAForge cars:

- `chandlingobject` ≥ rule value (A24) → OK;
- ≥ 2100 + H but below the rule value → "advised" (information): the
  measured need is covered, the margin is not;
- below 2100 + H → warning. This is conservative: T8 passed 400 cars with
  2500, which only fits if sub-items do not count (A24 open point);
- archives: per-car count (upper estimate, merged packs share some)
  against the lower of `ArchiveCount` and the PLA setting; warning above
  90 %.

An unknown build gets no advice (spec §6).

**Writing (owner decision 2026-11-29):** GTAForge installs its own LML mod
`lml/gtaforge_gameconfig/`, generated from the pinned community file (only
`chandlingobject` raised; comments and credits byte for byte), with the
community package's `install.xml` structure. Other LML mods that replace
`common/data/gameconfig.xml` are disabled in the same journal transaction
by backing up and removing their files (moving the folder away); removing
GTAForge's gameconfig reverts the transaction and brings them back.
`mods.xml` `<Enabled>` is not used: undocumented (rule 5). The pinned file
is cached in the app data folder once seen. Owner test: T9 (passed
2026-11-29). The button flow is replaced by automatic management (A32).

## A32 — GTAForge manages the gameconfig automatically · D (owner, 2026-11-29)

After T9 passed the owner decided that users never see a gameconfig button
or question; most mod users do not know what a gameconfig is.

- **On by default** (Settings → Gelişmiş → "Oyun limitlerini GTAForge
  yönetsin", meta key `manage_limits`).
- **First car install:** GTAForge's gameconfig (A31) is installed silently
  as part of the same journal transaction as the cars. An install without a
  car installs nothing new.
- **Every install and removal:** the value follows A24 for the installed
  plus new handling items; it is raised when needed and never lowered.
- **Other gameconfig LML mods** are disabled without a dialog in the same
  transaction (files backed up and removed, as in A31). One that appears
  later is disabled with the next install or removal. Each disabled mod is
  recorded with the transaction that holds its backups.
- **Removal** (management turned off, or "Her şeyi temiz duruma döndür"):
  GTAForge's files are removed and every disabled mod is put back from its
  backups (`Journal::restore_removed`), without undoing the car installs
  it shared a transaction with. A folder that exists again is left alone.
- **Doctor:** one info line "Oyun limitleri: GTAForge tarafından
  yönetiliyor"; value, handling items and the names of disabled mods are in
  its tooltip. When the pinned community file is not there, the real state
  is shown (e.g. "Gameconfig modu bulunamadı" → Dependencies).
- **Report:** no handling-limit notes while managed; the archive-count
  notes stay (GTAForge cannot change that limit, A31). With management off
  the notes are shown as before (warning when the limit may be exceeded).
- Old records (folder names only) are read as disabled in the gameconfig's
  own transaction.

## A33 — ScriptHookVDotNet version per game build · D (owner, 2026-11-30)

The SHVDN README says game version 1.0.3258.0 or later needs nightly
v3.6.0-nightly.89 or later; the stable v3.6.0 predates that build. Owner
decision:

- build < 3258 → the stable release 3.6.0;
- build ≥ 3258 → the lowest **verified** nightly that supports the build
  (GitHub release digest / sha256 checked), never below the SHVDN version
  the script's assembly references (`pe_facts`);
- the threshold and the build → version mapping live per build in `data/`;
- the user never sees the word "nightly": the dependency is shown as
  "ScriptHookVDotNet (oyun sürümüne uygun)", with one confirmation before
  it is installed.

Which nightly numbers are "verified" for which build is data that is added
only after checking the release notes / a test on the owner's machine
(rule 5).

## A34 — Data folders of root `.asi` scripts · D (owner, 2026-11-30)

Menyoo keeps its data in `menyooStuff\` next to `Menyoo.asi` in the game
folder (seen on the test machine). The write policy allows only root
`.asi`/`.dll`/`.ini` files and `lml\`, `mods\`, `scripts\`, so GTAForge
does not install such a folder; it is listed as unrecognised. Proposal:
allow a root folder named after the `.asi` (`<name>Stuff\`) for script parts,
written and removed through the journal like every other file. Waiting
for the owner.

**Owner decision (2026-11-30):** allowed, with limits: only together with
an `.asi` from the same archive, and only when the folder name starts with
the `.asi`'s name (`Menyoo.asi` → `menyooStuff\`); an existing folder of
that name is never overwritten silently: the same "keep / replace"
question as for `Menyoo.asi`; everything through the journal; removing
the mod removes the folder completely (the user's own files in it, if
any, stay and replaced ones come back). Implementation: `Plan.data_folders`
(checked by `policy::data_folder_ok`, which refuses the game's and known
tools' folders), the script handler's `data_folders`, revert derives the
folders from the original transaction.


## A35 — Which fields name the packs a mod depends on · D (owner decision, 2026-11-30)

Checked before use (rule 5, owner request):
- **Public documentation**: community guides and pack templates show an
  `SSetupData` with `deviceName`, `datFile`, `timeStamp`, `nameHash`,
  `contentChangeSetGroups`, `type`, `order`; level-pack templates also have
  an empty `dependencyPackHash` and `requiredVersion`. No source says what
  a filled `dependencyPackHash` does or how it relates to pack folder names.
- **Real mods on the test machine** (three add-on car packs): none has a
  `dependencyPackHash` or `requiredVersion`; every `content.xml` path is on
  the pack's own device (`dlc_<own name>:/…`).
- **The game's own packs** cannot be read (encrypted), so the link between
  a folder name (`update/x64/dlcpacks/mp2023_01`) and the device it mounts
  (`dlc_mp2023_01:/`?) is not confirmed either.

Proposal: a `content.xml` path on another pack's device
(`dlc_<other>:/…`) means the mod reads files of that pack; the pack counts
as "present" when a folder of that name is in the game's `dlcpacks`. The
code is ready but **off** (`data/compat.json`, `packReferences: false`)
until the owner confirms; it never changes a label while off. Map mods
(M4) are where it matters most.

**Owner decision (2026-11-30):** on. A `dlc_<other>:/` path in a pack's
`content.xml` means the mod depends on pack `<other>`. A pack not found
among the folder names of `update/x64/dlcpacks` (and `mods/…`) gives the
label "⚠ Gereken bir DLC paketi oyununda bulunamadı" with the pack's name:
a **warning, not a blocker**; the mod stays ticked, because the link
between folder names and device names of the game's own packs is still
not confirmed. `setup2.xml` fields are not used. Packs GTAForge merged are
not counted as present (their device is renamed), so a mod that reads from
another add-on car's pack is flagged; this matters for M4.

## A36 — One car crashed the game in GTAForge's merged pack · X (not reproducible, closed 2026-12-01)

Owner finding (2026-12-01, Legacy 3889): one add-on car (model
`palisade26`) makes the game drop frames and crash about 5 s after it is
spawned, twice. The seven other cars installed in the same batch work.

Checked by Claude:
- **Our packing is not changing the car**: its `.yft` / `_hi.yft` / `.ytd`
  in GTAForge's merged pack are byte-identical (sha256) to the original
  `dlc.rpf`; its metas are copied unchanged under `common/data/<model>/`.
  Its `content.xml` lists `carcols.meta` and `dlctext.meta`, which the
  original pack does not have (the original would miss them too). The empty
  tuning archive `<model>_mods.rpf` comes from the original pack.
- **Nothing in the merged pack clashes with it**: no other car uses its
  model, texture dictionary, handling or layout names. Three cars of that
  pack (this one included) ship the same 1.9 MB `vehiclelayouts.meta`
  (byte-identical full copy); the other two work.
- **The one anomaly**: its `vehicles.meta` sets `coverBoundOffsets` to
  `palisade26_COVER_OFFSET_INFO`, a name that its own
  `vehiclelayouts.meta` does not define (that file holds only the game's
  names). Every other car names an entry of the game (`DOMINATOR_…`,
  `AIRTUG_…`, `ORACLE2_…`, `RAPIDGT_…`). Handling values, LOD distances
  and model sizes look normal next to the others.
- **No source** says that an undefined cover-offset name crashes the game
  (searched 2026-12-01); one forum thread links crashes after a spawn to a
  car's `vehiclelayouts.meta` without a conclusion.

Assumption (to be tested): a layout-type name that carries the car's own
model name must be defined in the mod's own `vehiclelayouts.meta`; when it
is not, the game may crash. The vehicle handler now warns about it
(`layout_ref_undefined`, fields `layout`, `coverBoundOffsets`,
`POVTuningInfo`, `explosionInfo`, `firstPersonDrivebyData`). Names of the
game's own entries are never flagged, because they do not contain the
add-on's model name. The warning does not block and changes nothing.

Owner A/B/C test: `docs/manual-tests/A36-palisade.md`.

**Test A (owner, 2026-12-01): no crash.** The mod's own `dlc.rpf`, alone in
an LML folder: 2–3 minutes of driving and tuning, no crash. So the
undefined cover name is **not** the cause; the crash needs GTAForge's
merged pack. (Test C dropped.) The `layout_ref_undefined` warning stays as
a plain warning.

Structural differences between the original pack and the merged one
(same file bytes everywhere):
1. **Load order.** The original `content.xml` lists
   `VEHICLE_LAYOUTS_FILE` **first**, before `VEHICLE_METADATA_FILE`; so do
   the other two real packs that ship a `vehiclelayouts.meta`. The merged
   pack sorts by type and loads every car's `vehicles.meta` first and the
   layouts files later (`vehicle_pack::META_TYPES`).
2. **Three copies** of the same 1.9 MB `vehiclelayouts.meta` (a full copy
   of the game's) are loaded in the merged pack (three cars ship it).
3. Its `dlctext.meta` is dropped (one text file per merged pack, A26); it
   points to no language files, so nothing is lost.
4. Paths change (`common/data/<model>/…`), metas are deflate-compressed,
   the device is `dlc_gfvehNNN`; `CARCOLS_FILE` / `dlctext` entries whose
   files the original pack does not have are left out.

Next tests (one car only, so other cars play no part): **B1** = the car
through GTAForge's merge code alone (`stress one-pack`), **B2** = B1 with
only the layouts entry moved before `vehicles.meta`. B1 crashes and B2 does
not → the load order (1) is the cause. B1 does not crash → the other cars
of the pack (2) or (3) are involved.

**Safety rule until the cause is known (owner, 2026-12-01):** a car is not
merged when the merged pack could not keep what its own pack does
(`VehicleDetail::keep_apart`): its `content.xml` loads its own layouts
before `vehicles.meta` (`layouts_first`), or it lists an existing file of a
type the merge does not handle (`type:<fileType>`). It is installed as
shipped under its own name, and the report says so (`merge_kept_apart`).
On the test machine this affects three of eight cars.

**Test B1 (owner, 2026-12-01): no crash.** The car through GTAForge's merge
code alone (our order, deflate, renamed paths, `dlc_gfab1`): fine, also
with Menyoo tuning, next to the other installed cars. So neither our load
order nor our packing alone causes it; the crash needs the car **inside the
same merged pack as other cars**. B2 dropped. Next, halving the suspects
(cars of the crashing pack: `avantcps`, `bcps`, `m3g80`, `waldlc`):
**T1** = the car plus two more copies of the same `vehiclelayouts.meta` in
one pack (three copies, as in the crashing pack, no other car); **T2** =
the car with `avantcps` and `waldlc` (the two that ship the same layouts
file), renamed with GTAForge's own `rename_pack` so they can sit next to
the installed originals; then **T3** = with `m3g80` and `bcps`; then pairs.

**Test T1 (owner, 2026-12-01): no crash.** Three copies of the layouts
file in one pack are not the cause. T2 next.

**Test T2 (owner, 2026-12-01): no crash** (the car, `abavant`, `abwald`;
each driven). `avantcps` and `waldlc` are out. **T3** next: the car with
`m3g80` → `abm3` (its mod kit 1254 → 1299 with the A25 code, so it does
not clash with the installed original) and `bcps` → `abbc`.

**Test T3 (owner, 2026-12-01): no crash** (the car, `abm3`, `abbc`). No
pair or trio crashes. **T4** next: the crashing pack itself, byte for
byte (sha256 `47e03b9b…`, taken from the journal backup made when the car
was disabled), with the four other cars disabled in GTAForge so the pack
name `dlc_gfveh001` is free. T4 crashes → the five cars together
(size, file count, `vehicles.rpf` size) → halve. T4 does not crash →
something else differed when it crashed (gameconfig, other mods, timing).

**Test T4 (owner, 2026-12-01): no crash.** The crashing pack byte for byte,
all five cars driven, with the same eight cars active as on the evening of
the crash. So the pack itself is not the cause. What still differs from
that evening (checked by Claude from the journal and its backups):
- the gameconfig is the same file (sha256 `3377a7cc…`, `chandlingobject`
  3000, written by the install that evening and not changed since);
- the **LML load order** differs: LML puts new folders first, so T4 was
  loaded before every other mod; that evening the pack sat in the middle
  (`gtaforge_e50w210`, `gtaforge_gameconfig`, `gtaforge_gfveh001`,
  `gtaforge_gfveh002`, `gtaforge_gfveh003`, from the `mods.xml` backup);
- the folder name (`gtaforge_gfveh001_t4`) and stale test entries in
  `mods.xml`;
- that evening was the first game start after the install.
**T5** restores all of that exactly from the backups (folder, `install.xml`,
pack, `mods.xml` order) without rebuilding anything.

**Test T5 (owner, 2026-12-01): no crash.** The crash evening restored byte
for byte from the journal backups: folder `gtaforge_gfveh001`, its
`install.xml`, the pack (sha256 `47e03b9b…`), the LML load order, the same
gameconfig. **Closed as not reproducible** (owner decision): our packing
was clean in five tests (B1, T1–T5); the crash most likely came from
something else running on the machine that evening. Kept anyway: the
safety rule (`keep_apart`: a car whose own pack loads its layouts first,
or lists a file type the merge does not handle, is installed as shipped)
and the `layout_ref_undefined` warning. Test packs were removed through
the journal (`stress revert`), stale `mods.xml` entries pruned.

Side note (owner): the car has a Menyoo plate at the front but **no rear
plate**, also from its own pack (test A): the mod itself, not GTAForge.

## A37 — How map mods are recognised · O (to confirm with the owner's real mods, M4)

- **Map pack**: a `dlc.rpf` that holds `.ymap` (placements) or `.ytyp`
  (archetypes). Public guides for add-on maps ship them in a dlc pack with
  `setup2.xml` / `content.xml` (`DLC_ITYP_REQUEST` for archetypes is named
  in LML's `install.xml` documentation, `docs/rpf-options.md` src 11). The
  file types alone decide; `content.xml` file types are not required.
- **Map replacement (type F)**: loose map files under a folder named like a
  game archive (`x64i.rpf/…`, `update.rpf/…`), or a readme that names an
  `x64<letter>.rpf` (or `update.rpf` together with `.ymap`/`.ytyp`). This
  is a heuristic from how such mods are usually shipped; a mod that slips
  through is shown as "loose map files" and is not installed either way.
- **Menyoo / Map Editor placements (type E)**: an `.xml` whose root element
  is `SpoonerPlacements` (Menyoo) or `Map` (Map Editor). Not confirmed from
  documentation; the owner's type-E download is the check.

## A38 — Menyoo placement files and Map Editor maps · D (owner, 2026-12-01; Map Editor folder confirmed the same day)

Owner decision (2026-12-01): a mod's Menyoo `.xml` must not be left to
the user; GTAForge installs it.

Checked:
- **Target folder**: Menyoo's own `menyooStuff/Spooner/Spooner.readme.txt`
  (shipped with Menyoo, read on the test machine) says "Add Object Spooner
  'map-mod' xml files here". Mods' readmes say the same (e.g. the M4 test
  chalet). Files are recognised by their root element `SpoonerPlacements`.
- **Autoload**: none documented. Menyoo's `menyooConfig.ini`
  `[object-spooner]` section has no such key (test machine); guides load a
  file from the menu (Object Spooner, Manage Saved Files, the file, Load
  Placements); `TeleportToReferenceWhenLoadingFile = true` takes the player
  there. A third-party script (MenyooMapLoaderAuto, gta5-mods) loads Menyoo
  maps by area from its **own** folder; not used, not checked further.
  Sources: gta5-mods pages of Menyoo map mods and MenyooMapLoaderAuto,
  the Menyoo Object Spooner tutorial on GTAForums / GitHub (5mod-tutorials),
  MenyooSP `MenuConfig.cpp` flag list (as summarised by a web search,
  2026-12-01).

Implemented: a `MenyooPlacement` part writes the file to
`menyooStuff/Spooner/<name>.xml` through the journal (Menyoo's data folder,
the A34 mechanism), needs Menyoo (blocked with "install Menyoo from
Dependencies" when `Menyoo.asi` is missing) and never replaces a file
GTAForge did not write. The report tells the user how to load it once.

**Map Editor** (`.xml` with root `Map`): where it loads maps from on start
is not confirmed (one map page mentions a `scripts/AutoloadMaps` folder; no
documentation of the Map Editor itself found). Explained only, until the
owner confirms with a real Map Editor mod.

**Confirmed (2026-12-01)** from `MapEditor.dll` itself (Map Editor by
Guadmaz, the owner's download): its text names `scripts\AutoloadMaps`
(maps loaded on start), `scripts\MapEditor` (its own data) and
`scripts\ObjectList.ini`, `scripts\PedList.ini`, `scripts\VehicleList.ini`;
the "Highway outpost" map page says the same folder. GTAForge now installs
a Map Editor map (root `Map` with `Objects/MapObject`) into
`scripts/AutoloadMaps/<file>.xml` through the journal; it needs Map Editor
(`scripts/MapEditor.dll` in the game or in the batch), otherwise the part
is blocked. Its place is the map's teleport / loading point, else its
first object (A41).

## A39 — OIV packages that only build a map pack · O (owner's in-game test, M4)

The OIV package format has no public specification that we found
(searched 2026-12-01). GTAForge reads only this subset of a package's
`assembly.xml`, as the Interlagos package uses it:
- `<archive path="update\x64\dlcpacks\<name>\dlc.rpf" createIfNotExist="True" type="RPF7">`
  with `<add source="a\b">x\y</add>` (file `content/a/b` of the package
  goes to `x/y` inside the pack) and nested `<archive path="...">` steps
  (nested RPF7 archives inside the pack);
- `<archive path="update\update.rpf">` holding only `<xml path="common\data\dlclist.xml">`
  edits: **skipped**, because LML loads the pack without `dlclist.xml`
  (verified T2, `docs/rpf-options.md`).
Anything else in the package blocks the part ("OIV support comes in M6").
GTAForge builds the pack with RPF-a (resources stored as they are, no
encryption) and installs it like any map pack (own LML folder); files of
16 MiB or more block (A19). The package is never run. Checked
automatically: the built pack holds every listed file at its path (113 for
Interlagos). Open: that the game loads it (owner test H6).

**Owner test H6 (2026-12-01):** the track is drawn but has **no
collision** (people and a helicopter fall through). Checked by Claude from
the journal backup of the installed pack:
- all 43 `.ybn` files are in `x64/levels/gta5/interlagos.rpf`, byte for
  byte equal to the package's files (same RSC7 header: version 43, same
  system / graphics flags), at the paths the recipe gives; that archive is
  the one `content.xml` registers as `RPF_FILE`; `content.xml` and
  `setup2.xml` are the package's own, unchanged. The `.ydr` models in the
  same archive load in game, so the archive itself is read.
- So GTAForge built exactly what the package describes. What differs from
  the three maps whose collision works (Burgershot, Chalet, New Families
  Hood): each of those ships a `_manifest.ymf`; Interlagos has none (its
  files were exported with Sollumz, a Blender add-on). Whether that is the
  cause is **not known** (no documentation; A40). The mod page lists small
  props without collision as a known issue; a community fix titled for
  "add-on racetrack collisions since b2545" exists but its file and text
  are gone (gta5-mods, read 2026-12-01).
- New: every pack GTAForge builds is checked before it is installed
  (`verify_built_pack`): each listed file present and byte for byte equal,
  model / collision / placement / texture files inside an archive
  `content.xml` registers as `RPF_FILE`, every `DLC_ITYP_REQUEST` pointing
  to a file in the pack; the install stops otherwise. The M4 rehearsal also
  compares the collision file count (43 of 43).

## A40 — Map collision and `_manifest.ymf` · O (hypothesis, not used)

Observation (M4, 2026-12-01): three add-on maps with working collision
each ship a `_manifest.ymf` in their pack; the one map without collision
(Interlagos, built from its OIV package) has none. Nothing documents that
static collision (`.ybn`) needs the manifest, and the file is a binary
format GTAForge cannot write. Not used for anything. To be settled by the
owner's A/B (H6 re-test): the same package installed the author's way. If
that has no collision either, the mod is the cause and its hash can go into
the known-issues list (owner-approved).

## A41 — Where a map mod is, without guessing · D for the sources used, O for `.ymap` / script reading (owner, 2026-12-01)

Owner request (M4 close): show "Konum: X, Y, Z" for map, MLO and house
mods, taken from the `.ymap` (and the script). Used now, because each is
plain and documented by the file itself:
1. `data/mod-facts.json` (owner-approved, matched by a file's sha256 and
   size): New Families Hood, X -283.0, Y -1635.0, Z 32.5 (the owner went
   there in test H4b).
2. A Menyoo placement file's `ReferenceCoords` (A38).
3. A readme line `X <n> Y <n> Z <n>` (e.g. Interlagos' teleport point).

Not used, question to the owner:
- **`.ymap`**: the place is inside the binary map data (a compressed RSC7
  resource). We found no public description of its layout; reading floats
  out of it would be guessing (rule 5) and could show a wrong place.
- **Script constants**: Claude read the 30 door positions of New Families
  Hood from the `ldc.r4` float constants of its .NET code (test H4). That
  is a heuristic that happened to work; it can pick up any three numbers.
Proposal: keep the three sources above; add places for mods the owner has
tested to `data/mod-facts.json`; revisit `.ymap` when a documented layout
or our own `.ymap` writer (roadmap) exists.

The same data file lists **settings worth knowing** (file, `[section]`,
key, suggested value): shown in the report and the Garage; one click sets
the suggested value or the mod's own value back through the journal
(kind `mod-setting`), only for listed settings of installed mods. Known
issues and mod facts carry the file's size, so only files of that size are
hashed (a batch of 100 cars is not slowed down).

**Update (2026-12-01):** more sources, each from the mod's own files: a Map
Editor map's teleport / loading point or first object (Highway outpost:
X -1845.5, Y -585.8, Z 10.5); the Burgershot interior's place from the
door its own FiveM `client.lua` hides (X -1179.3, Y -891.5, Z 13.9; added
to `data/mod-facts.json`, keyed by its SP `dlc.rpf`; found there in H3).

`data/mod-facts.json` also lists **file placements** for files the handlers
leave unrecognised, each from a source: Working Burger Shot (author's
page: `irrKlang.NET4.dll` and `ikpFlac.dll` into `scripts`, `ikpMP3.dll`
into the game folder) and Map Editor (`ClearScript.dll`, which it
references, and the three lists its code reads, into `scripts`). They are
applied as the manual mapping (A30) of those files; the user's own mapping
wins. The report says "Yazarın talimatına göre yerleştirilir".

Script data folders: a script's folder next to it (`MyMod.dll` +
`MyMod/Audio/a.wav`) keeps its path below `scripts/`; before, files of a
mod without its own `scripts` folder were flattened (found with Working
Burger Shot, whose code reads `scripts\WorkingBurgerShot\Audio\...`).

**Owner test W / E (2026-12-01), neither worked; cause found:** the
ScriptHookVDotNet log showed NativeUI 1.0 (the copy Map Editor ships) fail
to load on the current SHVDN, and with it MapEditor.dll and
WorkingBurgerShot.dll (type-load errors), so Map Editor never loaded the
map. NativeUI 1.9.1 (`Release.zip`, assembly version 1.9.0.0) was in the
same batch but was not installed: the first mod to bring a shared library
won. Fixed: the newest copy of each shared library in a batch is
installed (`mod_install::newest_libraries`), the older copy says so in the
report (`library_newer_in_batch`); an archive with a generic name
(`Release.zip`) is named after its content ("NativeUI"); NativeUI 1.9.1 is
in the Dependencies screen. Rehearsal `m4_editor_auto` checks all of it.
Script runtimes on the test machine were fine (ScriptHookVDotNet2.dll
2.11.6 present; New Families Hood ran).


## A42 — Legacy v2 scripts and the SHVDN 3.7 nightly · D (compatibility patch, owner approved 2026-12-03)

Owner test (2026-12-01, Legacy 3889, SHVDN 3.7.0-nightly.206): after the
NativeUI fix, `NativeUI.dll` 1.9 loads (API v2 resolved to 2.11.6) and New
Families Hood (API v3) runs, but `MapEditor.dll` and `WorkingBurgerShot.dll`
still fail with `ReflectionTypeLoadException`.

Facts (checked by Claude, no mod code run; .NET reflection-only loading):
- The failing DLLs reference the **legacy** assembly name
  `ScriptHookVDotNet` (MapEditor 0.0.0.0, Working Burger Shot 2.9.0.0; no
  public key token); everything that loads references `ScriptHookVDotNet2`
  / `ScriptHookVDotNet3`. NativeUI 1.0 (legacy name too) failed the same
  way in the first test: 3 of 3 legacy-name DLLs fail, 2 of 2 others load.
- With the legacy name resolved to `ScriptHookVDotNet2.dll` (2.11.6) and
  NativeUI 1.9, all their types load (13 and 102 types).
- With it bound to the nightly's core `ScriptHookVDotNet.dll` 3.7.0.206 in
  the game folder (same simple name, no `GTA.*` types), the exact failure
  class appears: `TypeLoadException` for `GTA.Script` / `GTA.Math.Vector3`.
  SHVDN logs the full exception only when the first loader exception is
  not "file not found", which matches the log (source read: SHVDN
  `ScriptDomain.cs`, zlib licence, 2026-12-01).
- SHVDN GitHub discussion #1829 (2026-11-08): users report legacy v2 mods
  failing on recent nightlies; a maintainer calls it a likely edge case of a
  recent change to script loading; no fix recorded.

Assumption (not proven, the in-game binding was not observed): on this
nightly, legacy-name references bind to the core assembly instead of the
v2 API. Not something GTAForge can fix without changing the mods' files
(never done). GTAForge now offers nightly.211 (GitHub digest) as an update,
and its Dependencies screen reads SHVDN's version from
`ScriptHookVDotNet.dll` (the loader ASI keeps 3.6.0.0, which made a hand
install look "too old") and marks an older copy of a library it did not
install (NativeUI 1.0) as outdated (`fileVersion`).

Compat patch step 0 (`docs/plans/compat-patch.md`, owner test 2026-12-02,
nightly.211; patched copies installed through the journal, originals kept):
- **Working Burger Shot: the patch works.** With its reference renamed to
  `ScriptHookVDotNet2` (2.9.0.0) SHVDN logs "Found 6 script(s) … resolved
  to API version 2.11.6"; cashier, kitchen NPCs and the map icon appear.
  This confirms the A42 assumption for this mod. A later crash
  (`FileNotFoundException` in `DrawTexture`) was GTAForge's: the script
  draws `scripts/WorkingBurgerShot/Textures/shopui_title_burgershot.png`,
  and the script handler had taken every image in a script's folder for a
  screenshot. Fixed in general: string literals of a .NET script that are
  relative file paths (`#US` heap, `pe_facts`) decide where data files go;
  an image the code names is data. Map Editor's three `crosshair*.png`
  were missing for the same reason.
- **Map Editor: a different error after the patch.** SHVDN logs
  `KeyNotFoundException` in `RegisterScriptTypesInAssembly`. Cause (SHVDN
  source, `MakeTargetApisDictPerMajorVerFromAssemblyRefs`): a reference
  named like an API assembly is used with its own version; Map Editor's
  is 0.0.0.0, so SHVDN looks up API major 0, which does not exist. For the
  legacy name SHVDN maps versions below 2.9 to 2.8. The patch therefore
  also has to write 2.8.0.0 into such a reference (prototype updated).
  Reflection-only with that copy: all 172 type and 583 member references
  resolve against the v2 API and NativeUI 1.9 (NativeUI 1.0 → 1.9 is not
  a problem at this level). Not yet tested in game.
- Map Editor's default menu key is F7 (`Settings` constructor writes
  `Keys.F7` into `ActivationKey`; `scripts/MapEditor.xml` does not exist
  yet, so the default applies).

Step 0, second round (owner test 2026-12-03, nightly.211): Map Editor
(2.8.0.0 copy) loads and works, Highway outpost (Map Editor map) loads,
Working Burger Shot works. One remaining effect: its cashiers are seen
from outside and vanish once the player is inside; the menu works without
them. `ScriptHookVDotNet.log` shows no exception (6 scripts started), so
this is taken to be the mod's own behaviour with the interior (not
proven); it is a `note` on its known-issue entry. Nothing GTAForge-related
was found (all files the code names are installed).

Decision (owner, 2026-12-03): the compatibility patch is a GTAForge
feature (`dotnet_patch`, `compat_patch`; rules in
`docs/plans/compat-patch.md`). Offered only on the nightly layout, never a
blocking question, default "no", refused for signed / mixed-mode / unusual
files, never offered for `noPatch` entries, the result re-read and compared
before use, installed through the journal, the store keeps the original.
The Rust rewrite gives the same bytes as the two copies tested in game.
Known-issue entries the patch fixes have `patchFixes`; with the patch
chosen or installed their label is "works with the compatibility patch"
and the Garage / Doctor risk warning is gone; without it the warning
stays.

## A43 — Backup location: thresholds and suggestion · D (owner may change)

Owner request (2026-12-02): backups can move off C:. Decisions made by
Claude where the request gave no number:
- The user picks a folder; backups go into `<folder>\GTAForge Backups`,
  which must not exist or be empty (never mixed with the user's files),
  must not be inside the game folder, the current backup folder or contain
  it. Free space needed: the backups' size plus 256 MiB.
- Doctor line `backups`: warning below 10 GiB free ("tight") and below
  2 GiB ("low"), the same levels as the game disk check; never an error
  (an install only stops if a backup cannot be written).
- Suggestion: only while the default (AppData) location is used, when its
  disk has less than 10 GiB free and another fixed (not removable) disk has
  more free space and at least 10 GiB; the roomiest one is offered.
- A move refuses to start while a journal transaction is pending, and the
  journal refuses installs, removals and undo while a move is recorded
  (`E_BACKUPS_MOVING`).

## A44 — Large mods: no fixed size limit, confirmation above 2 GiB · D (owner, 2026-12-03)

Owner answer (M4.5 question 2). Before unpacking, intake reads the
archive's own listing (zip central directory, 7z header, RAR headers; a
folder is walked) and estimates the unpacked size. Up to 2 GiB nothing
changes. Above 2 GiB the report shows the size, the free space on the
store's disk and the space needed, and asks; nothing is unpacked before the
answer. After a yes the limits of that one import are the estimate plus
2 GiB (room for archives inside the archive, whose content is not listed),
for the total and for one file; the entry limit becomes 200 000. The
zip-bomb protections stay as they are: the compression-ratio check (200)
and the count of bytes really written, which stops an archive that writes
more than it declared. Not enough free space (estimate plus 1 GiB) is an
error, never a question.

Added 2026-12-04 (Claude, M4.5a test L9): 7z and RAR have no per-entry
ratio (often solid), so their whole-archive ratio was only checked after
unpacking; a 3 GiB RAR of zeros was written in full before the refusal.
Now the listed size against the packed size is checked first, and nothing
is written; the check after unpacking stays for listings that lie.

## A45 — Multi-part archives · D (owner, 2026-12-03)

Owner answer (M4.5 question 3). Supported: `name.part1.rar` (any number of
digits), old RAR naming `name.rar` + `name.r00`, `name.r01`, …,
`name.7z.001` and `name.zip.001` (7-Zip's byte split). The user drops the
first part; if another part is dropped, GTAForge uses the first part of the
same set from the same folder, and a set dropped as several files is
imported once. The other parts are looked for in the same folder only. A
missing part is an error that names the file that is missing. RAR sets are
read by the RAR library, which opens the next volume itself; byte-split
7z / zip sets are read as one stream across the parts. The import id is
the SHA-256 of all parts in order.

## A46 — Movable mod store · D (owner, 2026-12-03)

Owner answer (M4.5 question 4). The store (GTAForge's full copy of every
mod, default `%APPDATA%\…\mods`) can be moved from Doctor and Settings like
the backups (A43), with the same rules: the user picks a folder; the store
goes into `<folder>\GTAForge Mods`, which must not exist or be empty, must
not be inside the game folder or the current store. Same crash-safe move
(copy, compare SHA-256, switch in one database transaction, then delete;
an interrupted move is undone or finished at startup). The switch also
rewrites the stored paths of installed and disabled mods. While a move is
recorded, installs, removals, enable / disable and new analyses are
refused, and a move is refused while a report is open or an install runs.
For a mod above 2 GiB whose store is on another disk than the game, the
report suggests moving the store to the game's disk.

## A47 — Hard links from the store into the game · D (owner, 2026-12-03)

Owner answer (M4.5 question 4). When the store and the game are on the same
volume, a file the journal installs unchanged from the store is
hard-linked instead of copied if it is at least 16 MiB and not a text or
settings file (`.ini`, `.xml`, `.meta`, `.json`, `.txt`, `.cfg`, `.toml`,
`.yaml`, `.yml`, `.lua`, `.log`), so a user editing a settings file never
changes the store copy. The journal records each link (source and SHA-256).
On another volume, or if the link fails, the file is copied as before.
Because both names share one content, an edit of the game file changes the
store copy too: before the journal uses a recorded source again (enable,
reinstall) it compares its SHA-256 with the recorded one; a mismatch stops
the change (`E_STORE_MODIFIED`) and the user is told which file.

## A48 — Encrypted map packs: installed by folder layout · D (owner, 2026-12-03), V (in-game test)

Owner answer (M4.5 question 5). A `dlc.rpf` GTAForge cannot read (NG
encryption; keys are out of scope) is still an add-on pack when it sits in
the usual layout (`dlcpacks/<name>/dlc.rpf`, `<name>/dlc.rpf`, or alone):
nothing else in the mod claims it, it is installed unchanged as its own LML
pack (`<DlcRpf>`), and the report says that its content could not be
checked (no conflict, limit or map checks for it). To be verified in game:
LML loads an NG-encrypted add-on `dlc.rpf` from `lml\<pack>\`.

## A49 — Progress and free space · D (Claude, M4.5a; owner may change)

Unpacking and installing report bytes done of bytes in all, not only steps.
The journal hashes each source once while copying and checks the copy
against it (one read of the source instead of two). Before an install the
space the copies need (linked files count as zero) plus 1 GiB must be free
on the game's disk, else the install stops before any change
(`E_NO_SPACE`).

Added 2026-12-04 (owner's test: the bar stood still for 30 s). An import
reports two phases: reading the archive once for its id (bytes of the
archive) and unpacking (bytes written). The UI shows them as one bar
weighted by bytes. For RAR entries above 64 MiB the library preallocates
the file, so the bytes written are taken from the process's own I/O
counters, capped at the entry's size; with several archives unpacking at
once this is an estimate, corrected when the entry is done.

## A50 — Replace mods go only through LML · D (owner, 2026-12-05)

Owner answer (M5 question 1). Every replacement of a game file is an LML
`<FileReplacement>` in the mod's own `lml\<pack>\install.xml`. GTAForge
never copies archives into OpenIV's `mods\` folder and never edits an
original file or archive. A mod that can only work by editing inside an
original archive (a step LML cannot express) is refused with a clear
message.

## A51 — Name lists for vehicles, weapons and peds · D (owner, 2026-12-05)

Owner answer (M5 question 2). Replace mods are recognised by lists of the
base game's names (vehicles exist: `data/vanilla-vehicles.json`; weapons and
peds are added), names only, from public references, sources listed in
`docs/licenses.md`. No game file, model or texture goes into the repo.
Texture targets come only from the mod's own text or are mapped by hand
(A30); never guessed.

## A52 — Two mods replacing the same game file · D (owner, 2026-12-05)

Owner answer (M5 question 3). GTAForge picks one winner per game file; it
never leaves this to LML's load order. Default: the mod installed last
wins; the report shows the conflict before install and lets the user
choose. The losing mod keeps its file in the store, marked inactive. When
the winner is disabled or removed, the loser's file becomes active again
(both `install.xml` files rewritten in one journal transaction).

## A53 — Whole data files made for another build · D (owner, 2026-12-05)

Owner answer (M5 question 4). A whole data file (for example
`handling.meta`) that may be made for an older build is installed with a
warning, not refused. When the mod allows it, entry-level changes are
preferred over replacing the whole file.

## A54 — ReShade and ENB · D (owner, 2026-12-05)

Owner answer (M5 question 5).
- GTAForge never ships or downloads ReShade or ENB binaries.
- It detects whether they are installed. If not, the Dependencies screen
  shows a button that only opens the official download page in the
  browser (no download by GTAForge).
- GTAForge installs presets (through the journal).
- A proxy-DLL clash in the game root (`d3d11.dll`, `dxgi.dll`,
  `dinput8.dll`, `version.dll`, …) is a blocker in the report, except the
  known ENB + ReShade chain.

## A55 — "Online için tüm modları kapat" · D (owner, 2026-12-05)

Owner answer (M5 question 6). The Garage gets one action that disables
every mod GTAForge installed (including root DLLs it installed), and one
that enables them again (the same set). LML and ScriptHookV, which
GTAForge does not install, stay; the UI says so.

## A56 — M5 order · D (owner, 2026-12-05)

Owner answer (M5 question 7). The owner's in-game tests R1–R4 come before
any M5 code. Then M5a → M5b → M5c → M5d; M4.5b after M5d.

## A57 — M5 test mods · D (owner, 2026-12-05)

Owner answer (M5 question 8). Claude picks small test mods that are still
online (one vehicle [Replace], one handling mod, The Division MPX
[Replace], one ped replace); the owner downloads them to
`<WORK_DIR>\m5\`. The list and the R1–R4 steps are in
`docs/manual-tests/M5-R.md`.

## A58 — Replace winner set by LML's load order · D (owner, 2026-12-05), V (R1–R4)

Verified (`docs/manual-tests/M5-R.md`):
- a `<FileReplacement>` with only `<FilePath>` replaces the game file of that
  name in whichever archive the game uses (base or a newer patchday copy);
- when two LML mods replace the same file, **the one later in
  `lml\mods.xml` `<LoadOrder>` wins**; LML keeps an order edited while the
  game is closed.

Owner decision: GTAForge decides the winner (A52) by managing the order of
its own packs in `<LoadOrder>`: the winner of each replaced game file is
placed after the losers. Both mods keep their files installed; switching the
winner changes only the order. `mods.xml` is written through the journal
(backup, temp file, rename, hash check), only while the game is closed; the
`<Mods>` entries and the order of folders GTAForge did not install are left
as they are. This replaces the A52 wording "only the winner's file is
listed".

## A59 — M5b scope · D (owner, 2026-12-08)

Owner answer (M5b question 1). M5b builds B1 (sound archive replacements),
B2 (whole data files), B3 (build warning) and B6 (one winner per file).
B4 (entry-level meta changes) and B5 (`.oiv` replace steps) are built only
if the owner tests R9 / R10 pass. Order: R7–R10 first (Claude prepares the
LML folders by hand, as in R1–R4; the owner only looks in game), then code.

## A60 — Sound mod archives are copied unopened · D (owner, 2026-12-08)

Owner answer (M5b question 2). A sound mod's `.rpf` (for example
`x64/audio/sfx/<NAME>.rpf`) is copied into its LML folder unchanged and is
never opened or decrypted (rule 4). GTAForge knows only the archive's name
and size.

## A61 — Game sound archive name list · D (owner, 2026-12-08)

Owner answer (M5b question 3). Recognising `<NAME>.rpf` as a game sound
archive uses a list of names only, from a public reference, like A51; the
source is recorded in `docs/licenses.md`. Unknown names stay
"unrecognised" and can be mapped by hand (A30).

## A62 — Data files only at confirmed paths · D (owner, 2026-12-08)

Owner answer (M5b question 4). A whole data file is installed only when
its game path is confirmed (by the mod page or an owner test such as R4 /
R8). Others get the note "henüz desteklenmiyor". Backlog: research a way
to support data files whose newest copy is in a patchday pack.

## A63 — Build warning for whole data files · D (owner, 2026-12-08)

Owner answer (M5b question 5). The A53 warning ("may be made for another
game build") is shown on the Garage card, in the install report, and in
the Doctor after a game update (a list of installed whole data files).

## A64 — No merging of data files in M5b · D (owner, 2026-12-08)

Owner answer (M5b question 6). Two mods replacing the same data file: the
user picks one, as in M5a. Roadmap: merging such files per entry (for
example per vehicle in `handling.meta`), needed by users with hundreds of
car mods.

## A65 — M5b test mods · D (owner, 2026-12-08)

Owner answer (M5b question 7). Claude picks small mods that are still
online; the owner downloads them to `<WORK_DIR>\m5\`:
- R7: RealismSoundPack 3.0 (102 MB, loose `x64/audio/sfx` archives);
- R8: "Realistic weapons. meta" 1.1 (35 KB; its game path is read from the
  file after download, `update:/common/data/ai/weapons.meta` expected);
- R9: no download; an entry-level change made by Claude from the R3/R4
  handling mod (Natural Vehicle Dynamics, already in `<WORK_DIR>\m5\`);
- R10: "Ped iPhone Screen Replace [OIV]" 1.0 (112 KB, `.oiv`, texture
  replacement only per its page).

## A66 — Sound archives through LML: not working yet (R7) · O (owner test, 2026-12-08)

R7 failed twice. LML accepted both `<GamePath>audio:/sfx/<NAME>.rpf</GamePath>`
and `<GamePath>x64/audio/sfx/<NAME>.rpf</GamePath>`: its vfs log shows an
override request for each archive. But the game then opened its own
`x64/audio/sfx/` archives, and the log has no "replace" line for them (the
data files in R8 have one). The owner heard no change. This was the same
for the unencrypted `RESIDENT.rpf`, so encryption is not the cause. The LML
wiki has a separate page, "Replace audio archives (.awc)". B1 (sound
replacements) waits until that page is read and a new R7 passes. Until then
sound archives are not installed.

## A67 — LML entry-level data changes (R9) · O (2026-12-08)

The LML wiki's install.xml page (saved by the owner) documents
`<FileEntryReplacement type="...">file</FileEntryReplacement>`. The
replacement file keeps all parent tags and holds only the changed entries.
The page shows only one type, `VEHICLE_METADATA_FILE`. The type names for
`handling.meta` and `weapons.meta` are not in any source we have, and we
will not guess them (rule 5). So R9 was not run and B4 is in the backlog.

## A68 — Results of R8 and R10 · V (owner test, 2026-12-08)

- **R8 (whole data file):** `update:/common/data/ai/weapons.meta` works. LML
  logs a full replace, and an exaggerated pistol entry (damage 1000, very
  strong push) was clearly visible in game.
  - The magazine stayed at 16, not the 100 we set. The owner's pistol had a
    Menyoo extended-magazine attachment. The attachment's own size most
    likely overrides the `ClipSize` in `weapons.meta` (inference: that data
    lives in `weaponcomponents.meta`, which we did not change).
- **R10 (`.oiv`):** a test package was built with the same structure as the
  phone `.oiv`: `<add>` steps into `x64e.rpf\levels\gta5\vehicles.rpf`. It
  was installed as name-only `<FileReplacement>`s and made the Pony2 fully
  red. Both LML logs register the file. B5 (`.oiv` replace steps) is
  approved.

Update 2026-12-08: the LML wiki page "Replace audio archives (.awc)"
(https://www.lcpdfr.com/wiki/lml/replace-audio-archives-awc-r77/, saved by
the owner) explains why R7 failed. LML replaces the single `.awc` files
inside a sound archive, not the archive itself. Its example uses
`<GamePath>audio:/sfx/resident/vehicles.awc</GamePath>`.

R7b uses this form for the 16 `.awc` files of the mod's unencrypted
`RESIDENT.rpf`; `weapons.awc` is one of them. They were read with our own
RPF-a reader. The mod's `WEAPONS_PLAYER.rpf` is NG-encrypted, so its files
cannot be taken out (rule 4) and it is left out.

Until B1 is built, a sound mod gets the note `sound_unsupported`, and the
report says "Ses modları henüz desteklenmiyor" instead of offering manual
mapping. GTAForge treats a mod as a sound mod when it has any of:
- an `.awc` file;
- an `.rpf` under `audio/sfx/`;
- an unencrypted `.rpf` that holds `.awc` files.

## A69 — R7b passed: sound replacements per `.awc` · V (owner test, 2026-12-08)

R7b passed. LML's vfs log has "Replaced audio file" for 15 of the 16
`.awc` files; only `low_latency.awc` had no such line. The owner heard the
weapon and grenade sounds change (about 70 % sure), so the decision rests on
the log.

B1 is built:
- each unencrypted sound archive of a mod becomes one replace part, and
  every `.awc` in it is copied out with
  `<GamePath>audio:/sfx/<archive>/<file>.awc</GamePath>`;
- encrypted sound archives get the note `sound_encrypted` and are never
  opened (rule 4);
- loose `.awc` files, whose archive is not known, get `sound_unsupported`.

The test was undone and `mods.xml` was restored byte for byte.

## A70 — M5c owner answers · D (owner, 2026-12-08)

Owner answers to the M5c questions (`docs/milestones/M5c.md` §4):
1. **Scope:** C1–C6. In visual packs, only files whose game path is
   confirmed (as A62).
2. **ENB:** R12 runs first. If ENB fails, M5c supports ReShade only and ENB
   goes to the backlog.
3. **Bundled binaries:** only the preset is installed, and the user is
   told to install ReShade from the official site. Shader files are
   installed only if their licence clearly allows it; otherwise they are
   left out and the report says why.
4. **The user's own files:** GTAForge asks for each existing `ReShade.ini`,
   `enblocal.ini` or `enbseries.ini` whether to keep it or replace it with a
   backup.
5. **Two ENB presets:** one is used. The other is kept and can be chosen
   from the Garage.
6. **Test mods:**
   - R11: Chromatix Ray Traced ReShade preset 2.0 (3 KB, preset `.ini`
     only).
   - R12: "some vanilla enb" 1.0 (61 KB, free). It uses vanilla
     timecycles and needs no paid mod (its author says NVE is optional).
   - The owner installs ReShade and ENB from their official pages.
   - The ENB page notes that the 2023 San Andreas Mercenaries update
     blocked the DLLs that ENB and ReShade use (not verified on 3889). R6
     checks this first.
7. **Order:** R6 and R11–R13 first, then code.

## A71 — R6: ReShade 6.8.0 (`dxgi.dll`) is not loaded on 3889 · O (owner test, 2026-12-08)

**Facts:**
- The owner installed ReShade 6.8.0 with its official setup (DirectX
  10/11/12, default shaders).
- In game there is no ReShade banner, and Home opens the Rockstar menu.
- `ReShade.log` holds only the setup's placeholder text ("ReShade was not
  loaded by the game") and has the setup's timestamp. ReShade writes this
  log when it starts, so ReShade was never loaded into the game.
- The root has no other `dxgi.dll` or `d3d11.dll`, so this is not a clash.
- The other proxy DLLs in the root are `dinput8.dll` (the Legacy ASI
  loader), `version.dll` (LML) and `xinput1_4.dll`. The last one is the
  ASI loader for the **Enhanced** edition, which is odd in a Legacy
  folder. It is a separate finding, not related to this.

**Not proven yet:** the reason the game does not use a `dxgi.dll` in its
own folder. One public mod page says that since the 2023 San Andreas
Mercenaries update the game blocks the DLLs that ENB and ReShade use. If
the game loads `dxgi.dll` only from the system folder, that would explain
R6.

**Proof planned (R6a):** with the game running, list the `dxgi.dll` the
GTA5 process has loaded and its path. This is a read-only process query.

**Workaround to test (R6b):** load ReShade through the ASI loader that
already works, by renaming the file to `ReShade.asi` **(test, not
verified)**.

Until this is settled, M5c stays as planned. If ReShade and ENB cannot be
loaded on 3889, M5c is reduced to detection plus a warning.

**R6a result (2026-12-08, game running): proven.** The GTA5 process loaded
`dxgi.dll` and `d3d11.dll` from the Windows system folder, not from the
game folder, even though ReShade's `dxgi.dll` was there. In the same
process `dinput8.dll`, `version.dll` and `xinput1_4.dll` were loaded from
the game folder. So the game skips a game-folder copy of `dxgi.dll` while
other proxy names still work.

This matches the block reported since the 2023 update, though Rockstar
has not documented it. It also means an ENB `d3d11.dll` in the game folder
is very likely skipped too (inference; R12 would show it).

Both ASI loaders, the Legacy `dinput8.dll` and the Enhanced
`xinput1_4.dll`, are loaded, and each `.asi` file appears once in the
process. `xinput1_4.dll` is not in GTAForge's records, so GTAForge did not
install it. Its file date (2025-03-22) is near the Enhanced edition's
release.

## A72 — R6b: ReShade loads as an ASI · V (owner test, 2026-12-08)

The ReShade 6.8.0 `dxgi.dll`, renamed to `ReShade.asi`, is loaded by the
Legacy ASI loader. `ReShade.log` says it was initialised from
`ReShade.asi`, and it hooks the system `dxgi.dll` and `d3d11.dll` when the
game loads them. The owner sees the ReShade banner and the menu. LML
add-on cars still work.

Findings:
- **Overlay key clash.** ReShade's default overlay key is Home
  (`[INPUT] KeyOverlay=36,0,0,0`; 36 is the Windows key code for Home). In
  game Home also opens the Rockstar menu. End is key code 35, so
  `KeyOverlay=35,0,0,0`. The other three numbers stay 0; reading them as
  Ctrl/Shift/Alt flags is an inference.
- **No shaders installed.** The setup left no `reshade-shaders/` folder,
  and `EffectSearchPaths` is only `.\`. A preset that needs effects shows
  nothing until the user installs their shader packages with the official
  setup.
- **Personal path.** `ReShade.ini` holds an absolute
  `IntermediateCachePath` under the user's profile. GTAForge never copies
  that line into reports or logs.

**ENB (R12 decision, inference):** the GTA V ENB is a "wrapper" `d3d11.dll`
that the game must load in place of the system one. R6a showed that the
game loads `d3d11.dll` only from the system folder. A wrapper does nothing
when it is loaded under another name, as an ASI or as ReShade's
`[PROXY] ProxyLibrary`, because the game never calls it. So ENB is very
likely unusable on 3889. R12 remains one short test: ENB's `d3d11.dll`
renamed to `.asi`, with the ENB menu (Shift+Enter) as the check. If it
fails, ENB goes to the backlog (A70 answer 2).

The ENB preset "some vanilla enb" also ships `enbseries/enbhelper.dll`, a
third-party binary. If ENB support is ever built, such a DLL is never
installed without the owner's rule (A54).

## A73 — R12: ENB does not work on Legacy 3889 · V (owner test, 2026-12-09)

ENB 0.492 (GTA V, `WrapperVersion/d3d11.dll`, downloaded by the owner),
renamed to `ENBSeries.asi`, with the vanilla ENB preset (without its
`enbhelper.dll`) and `ReShade.asi` moved aside.

- The ASI loader loaded `ENBSeries.asi` (its log lists it), and ENB ran
  its start-up code: it rewrote `enblocal.ini` and `enbseries.ini` during
  the run, adding its default keys.
- In story mode Shift+Enter did nothing; no ENB menu, no visible effect.
- This matches A72: the wrapper only works when the game creates its
  device through it, and the game takes `d3d11.dll` from System32 (R6a).
  Loaded as an ASI, its rendering code is never reached.

Decision: **no ENB support in M5c**; ENB goes to the backlog. M5c is
ReShade only. Reverted after the test.

## A74 — ReShade presets: install rule and "heavy effect" list · D/O (2026-12-09)

- A preset (`.ini` with `Techniques=`, not `ReShade.ini`) is installed to
  the game root under its own file name; ReShade lists it in its menu. A
  file of that name already in the root blocks the part (never
  overwritten). DLLs the archive ships (`dxgi.dll`, `d3d11.dll`, …,
  `ReShade.asi`) are left out (A54). Shaders are never installed (A70);
  the report lists the `.fx` files missing from `EffectSearchPaths`.
- **Heavy effects (O, inference):** effects whose `.fx` file name contains
  `rtgi`, `turbogi`, `radiantgi`, `_gi.fx`, `depth_gi`, `rtao`, `mxao`,
  `ssao`, `gtao`, `miao`, `lsao`, `lsgi`, `quantao`, `nglighting`, `ssr`
  or `sssr` (global illumination, ambient occlusion, screen-space
  reflections) get a warning that they can lower FPS noticeably. Taken
  from the effects' names and their authors' descriptions; no frame
  times were measured. The owner may extend or trim the list.

## A75 — ReShade is moved to an ASI by itself · D (owner, 2026-12-10)

Changes A54 for ReShade only. GTAForge still never downloads or ships
ReShade, but it now uses the user's own copy:

- a ReShade DLL in the user's mod archive is installed as `ReShade.asi`
  (part of the mod, removed with it);
- a ReShade `dxgi.dll` / `d3d11.dll` already in the root is renamed to
  `ReShade.asi` at start-up and on Doctor runs (journal, undoable), with
  a notice.

Safety: only a file whose version resource says ReShade ("crosire's
ReShade"); only with the ASI loader present; never while the game runs;
never over an existing `ReShade.asi`. Setting "ReShade'i otomatik
düzelt" (default on); off brings back the Doctor button.

## A76 — Conflict wording: no "winner" in user-facing text · D (owner, 2026-12-10)

When two mods change the same game file, the one installed last is used and
the user can pick another in the Garage (A52/A58, unchanged). User-facing
text never says "kazanan / kazanır / kaybeden" (en: "winner / wins /
loser"). The mod in use: "Oyunda bu kullanılıyor"; the other one: "Devre
dışı — bunun yerine [mod adı] kullanılıyor"; the rule: "Aynı dosyayı
değiştiren iki mod varsa en son kurulan kullanılır. İstersen Garaj'dan
hangisinin kullanılacağını seçebilirsin." Code identifiers may keep
`winner`. Table in `docs/milestones/M5d.md` §8.

## A77 — How LML loads map replacements · V (in part) / O (2026-12-12, rounds A–C)

From M5d round A (`docs/milestones/M5d.md` §9), LML 0.4 on Legacy 3889:

- **Verified:** a `.ybn` (static collision) replaces the game file by name;
  LML registers it when the game opens the archive that holds it.
- **Verified:** `water.xml` by `<GamePath>update:/common/data/levels/gta5/water.xml`.
  Several `<GamePath>` tags with one `<FilePath>` are treated as a duplicate
  and only the first is used (use `allowDuplicate="true"` for more).
- **Verified (M1'):** replacing game `.ymap`/`.ybn`/models through a ready
  `dlc.rpf` with an overlay `RPF_FILE`, installed unchanged via `<DlcRpf>`
  ("Pink Cage motel pool removed"). A `GROUP_MAP`-only change set did not
  stop it in story mode. The M1 mod was closed as incompatible: it ships
  only `hei_*` files (A78). Round A note: a `.ymap` by name did not take effect (M1). Unknown whether the
  `hei_*` names are wrong for story mode or LML's name lookup misses the
  archive. A loose new `.ymap` as an LML add-on streaming file is not placed
  in the world (M2).
- **Verified (rounds B, C):** a `.ybn` inside a generated dlcpack (overlay
  rpf) is loaded; whether it works as collision is not shown (the M2 mod's
  2019 collision has no interior floor on 3889, by name or in the pack).
- **Verified (round B):** a new `.ymap` inside a generated dlcpack
  (`<DlcRpf>`, one `RPF_FILE`) is placed in the world (M2b: the police
  station interior appeared).
- **Under test (round B/C):** `.ymap` files inside a small dlcpack loaded by
  `<DlcRpf>`, as an `RPF_FILE` with `overlay="true"` for replacements (the
  layout of the working Burgershot pack) and without overlay for new maps.
  If it passes, M5d installs `.ymap` replacements and loose new `.ymap`s as a
  generated dlcpack, and `.ybn` by name.

## A78 — `hei_*` map files are online-map variants · D (owner) / inference (2026-12-12)

Map files whose name starts with `hei_` (`.ymap`, `.ybn`) are the variants
of base map blocks used by the online map. Basis: the "Pink Cage" mod ships
plain names in its story mode `dlc.rpf` and `hei_*` names in its FiveM
build; the M1 mod (only `hei_*` files) had no effect in story mode in three
rounds, M1' (plain names) worked (`docs/milestones/M5d.md` §9–11). Not
verified by documentation. Owner decision: when an archive has `hei_*` map
files, the report warns "Bu dosyalar çevrim içi harita için; hikâye
modunda etkisi olmayabilir"; the files are still installed.

## A79 — Which loose map files are game files, and how they are installed · V (closed 2026-12-12)

A loose map file is taken as a base-game file when its name (after an
optional `hei_` or `hi@`) starts with a base map block prefix
(`crate::map_names::BLOCK_PREFIXES`, from LML's log of the archives the
game opened under `levels/gta5/_citye`, `_cityw`, `_hills` on the test
machine; nothing read from game archives). Any other name is a new file.
This replaces the planned per-mod question of M5d §7 Q2 for map files: no
name is left unknown **(inference: a new map whose author picked a block
prefix would be taken as a replacement)**.

Routes (owner, 2026-12-12, from M1–M3 and M1'): game-named `.ybn` by name
(verified); new `.ymap` in a pack GTAForge builds (verified M2b); ready
`dlc.rpf` as shipped (verified M1'); `water.xml` by update path (verified
M3). Game-named loose `.ymap` also go into the built pack with an overlay
`RPF_FILE` (**not verified**: M1' proves the overlay with a ready pack, M2b
the built pack with a new `.ymap`); the report says so. New `.ytyp`
archetypes in the built pack: **not verified**, the report says so.

**Closed (owner test, 2026-12-12):** the 17 files of the Pink Cage pack,
dropped into GTAForge as loose files, became one built pack plus four
collision parts by name. In game the pool is replaced by the parking lot,
and the player can stand on it. Both routes are verified: game-named
`.ymap` with an overlay `RPF_FILE`, and new `.ytyp` through the built pack.
The "not verified" report notes were removed.

## A80 — A whole base-game archive is installed file by file · V (owner test, 2026-12-12)

M5d round 1:

- **Whole archive:** the Road Fix mod's own `paths.rpf` (unencrypted, 274
  `nodes*.ynd`), installed by LML as the whole archive at
  `update:/x64/levels/gta5/paths.rpf`, crashed the game on the story mode
  loading screen (`ERR_GEN_ZLIB_2`).
- **File by file:** the same 274 files, each replaced by name, work.
- **Rule:** GTAForge never installs a copy of a base-game archive whole. It
  opens it (unencrypted only, rule 4) and installs the entries one by one,
  by name. The report says so: "Bu mod oyunun bütün bir arşivini
  değiştiriyor; güvenli olması için dosyaları tek tek kurulacak".
- **Archive names:** the list `replace::WHOLE_ARCHIVES` holds only
  `paths.rpf` with `.ynd`, which is verified. Other archive names are added
  only after an owner test.

## A81 — NVE's `dlclist.xml` inserts become LML pack registrations · D (owner, 2026-12-12)

NVE Part One inserts 15 `<Item>dlcpacks:/…</Item>` lines into
`update.rpf/common/data/dlclist.xml`. That file is inside an original game
archive, and the decision is "no `dlclist.xml` / `update.rpf` editing".
GTAForge does not write the lines. It registers each listed pack with LML
`<DlcRpf>` instead, the route that already loads map packs without
`dlclist.xml` (A39). **Decided by the owner (2026-12-12):** do not touch
`dlclist.xml`; register NVE's packs with LML `<DlcRpf>`, like our map packs.

## A82 — Files inside base DLC packs and the second copy of metadata archives go by LML game path · V (M6a T1–T5, 2026-12-14)

NVE replaces files inside the game's own DLC packs (`mpheist` and others)
and the same `*_metadata.rpf` names exist both in the base game and in
`dlc_patch/mpheist`. GTAForge installs these by full game path, not by
name. The exact LML path form was not verified when written; owner tests
T1–T5 (2026-12-13/14) passed with NVE installed this way.

## A83 — Shaders, `update2.rpf` and `ptfx_hi.rpf` entries by LML game path · V (M6a T1–T5, 2026-12-14)

NVE writes `.fxc` shaders and files inside `update2.rpf` and
`ptfx_hi.rpf`. GTAForge installs them as LML replacements by game path.
Verified by owner tests T1–T5 (2026-12-13/14).

## A84 — Whole audio archives (NVE Sounds Pack) · D (owner, 2026-12-12)

The optional Sounds Pack replaces `x64/audio/sfx/*.rpf`. These audio
archives are encrypted in the game (rule 4). **Decided by the owner
(2026-12-12):** the Sounds Pack stays out of M6a; the report lists it as
not supported.

## A85 — OIV steps GTAForge maps by itself (M6a) · D (owner, 2026-12-13)

**Decided by the owner (2026-12-13):** go ahead with the proposal, since
every step is journaled and undone by Geri Al and uninstall.

Two rules NVE needs that no earlier decision covers:

1. **A file inside a game archive other than `update.rpf`** (for example
   `x64e.rpf` → `levels/gta5/vehicles.rpf` → `vehshare.ytd`) is installed
   through LML **by name only** (`<FilePath>` without `<GamePath>`). This is
   only done when the name stands for one file: when one package gives two
   different files the same name, or a name is also used by a game-path
   target, the file is left out and listed (`oiv_skip_same_name`; no
   guessing). Files of `update/update.rpf` get their game path
   (`update:/…`, A82/A83 forms still to be confirmed in T1).
2. **A game-root `.bin` file** is allowed only when an `.asi` of the same
   name is in the game folder or in the same plan (`NVE.bin` next to
   `NVE.asi`). The overwrite rule still holds. `policy.rs` is unchanged;
   the journal checks this per plan (`journal::asi_companion`).

Also in this step (from the M6a plan, no new assumption):
- deletes are set aside, never deleted: allowed root files are backed up
  and removed, uninstall puts them back; files in folders GTAForge may not
  change (`nve-shaders`, `reshade-shaders`) stay;
- files the user already has in the game root (an ASI loader, Heap
  Adjuster) are kept, not replaced;
- folders below the root only as A34 data folders (named after an `.asi`
  of the package: `NVE/Libraries/…`);
- launchers (`.bat`) are never installed or run;
- optional add-ons and uninstall packages are listed, not installed (add-ons
  become selectable in a later M6a step).

## A86 — RAGECOOP-V syncs cars and peds by model hash only · O (M7 plan, 2026-12-13)

From RAGECOOP's source (MIT): the vehicle packet carries `ModelHash`, and
the receiving client creates the vehicle locally. If the model is not in
its game (`!Model.IsInCdImage`), nothing is created and there is no
fallback. So both PCs need the same add-on under the same model name, and
GTAForge's renaming (A21) must give the same names on both (`.gfpack`
carries them). Maps, replacements and visuals stay local. To be confirmed
in the two-PC tests C2–C5 (`docs/milestones/M7.md`).

## A87 — Does RAGECOOP-V run on Legacy 3889? · O (M7 plan, 2026-12-13)

The 1.5.4.7 notes (2023) ask for SHVDN and RAGECOOP nightlies on 1.0.3258
and later. A 2026-06 comment says current SHVDN nightlies break RAGECOOP.
GrandCoopV reports Legacy working with SHVDN 3.7.0 nightly and RAGECOOP
nightly 1.5.12.x. Unknown until test C1.

## A88 — What RAGECOOP's client installer does · O (M7 plan, 2026-12-13)

The official guide runs `RageCoop.Client.Installer.exe`. GTAForge never
runs a mod's executable, so it must place the files itself. What the
installer does beyond copying into `scripts/RageCoop/` is not documented.
Read the zip and the installer's public source before coding.

## A89 — Movie (`.bik`) replacements · D (owner 2026-12-13)

**Facts.** In T1 the game hung before the Rockstar logo, on every start.
With NVE's `rockstar_logos.bik` taken out of LML (nothing else changed),
the game started and NVE worked. NVE's file starts with `BIKi`: Bink 1,
2560×1440, 449 frames, 227 MB. The game folder holds only `bink2w64.dll`
(Bink 2; Bink 2 files start with `KB2`). The game's own movie is inside an
NG-encrypted archive, so its format was not read (rule 4).

**Not known (no guessing):** whether the game's Bink 2 player can play a
Bink 1 file at all; no public source found says so either way. The size
streamed through LML is a second possible cause.

**Proposal:**
- A replacement movie whose header is not `KB2` (Bink 2) is **not
  installed by default**. The report says why in plain words: the game
  froze before the logo with such a file in the owner's test, and the
  movie is only the start-up logo. A tick box lets the user install it
  anyway (off by default); Geri Al undoes it.
- A `KB2` movie is installed, with a short note that start-up movies can
  stop the game from starting, and that Geri Al undoes it.
- If the owner wants certainty, one later test: a small `KB2` movie made
  by the owner with RAD's free tools, replacing the logo through LML.

**Decision (owner, 2026-12-13):** as proposed. Built: `oiv::split_movies`
reads the first bytes of each `.bik` replacement; non-`KB2` movies go to
`Package.movies` and stay out unless the answer
`variant:oiv:movies:<dir>` is `install` (tick box in the report, off by
default). The report says which movie stays out and why.

## A90 — A second copy of the same tool under another name · D (owner 2026-12-13)

**Fact.** NVE brings `GTAV.HeapAdjuster.asi`. The user already had
`HeapAdjuster.asi`. GTAForge keeps the user's file only when the name is
the same, so both were installed and both were loaded by the ASI loader.
T1 did not show that this broke anything (the hang was the movie, A89),
but two tools patching the same game limit is at best useless and at
worst a crash.

**Proposal:** GTAForge keeps a short list of known tool families, each
recognised by file-name pattern **and** the PE facts it already reads
(product name, original file name; M3):
- heap adjusters;
- packfile limit adjusters;
- ASI loaders (`dinput8.dll` and others);
- Script Hook V;
- SHVDN;
- ReShade (as `.asi`, `dxgi.dll`, `d3d11.dll`).

If a mod brings a member of a family that the game folder already has
under another name, GTAForge does not install the mod's copy. The report
says: "zaten kurulu: HeapAdjuster.asi; modun kendi kopyası
(GTAV.HeapAdjuster.asi) kurulmadı". Files that are not on the list are
treated as before. LML's own files (`version.dll`, `vfs.dll`) are never
treated as an ASI loader of the mod.

**Decision (owner, 2026-12-13):** as proposed. Built first for the
families whose two copies would patch the same thing twice
(`tool_family.rs`): heap adjusters (`*heapadjuster*.asi`), packfile limit
adjusters (`*packfilelimitadjuster*.asi`) and ReShade (by its version
resource, whatever the file name). Script Hook V, SHVDN and ASI loaders
are left for later: their file sets hold several files on purpose, so a
name rule alone would break them. An OIV package's root file of a known
family is not installed when the game folder has the same tool under
another name; the report says "Zaten kurulu: …". A mod's own ReShade
build next to an OIV package is left out with the reason
`oiv_reshade_build`.

## A91 — NVE-style packages: `update2:/` paths and preset shaders · D/O (M6a, 2026-12-13)

**Facts.** The game has `update/update2.rpf` next to `update.rpf`. LML's
log names it as its own device, `update2:/`, and NVE replaces shaders in
both (`.../win32_40_final/default.fxc` and others). Until now GTAForge
skipped the `update2.rpf` copy as "one name, several files"; only the
`update.rpf` copy went in. The blue, shiny puddles seen in daylight may
come from the shaders the game reads from `update2.rpf` (not shown).

**Built:**
- Files that an OIV package puts into `update/update2.rpf` are installed
  with the LML path `update2:/<path>`, the same form as `update:/` (A83).
  **O:** that LML resolves `update2:/` like `update:/` is read from its
  log, not yet seen in the game; the owner's next test checks it.
- **D (owner, 2026-12-13, "shader'larıyla birlikte"):** a ReShade preset
  may bring its own shader and texture files. They go below
  `reshade-shaders/Shaders/` or `reshade-shaders/Textures/` only, with
  the extensions `.fx .fxh .pfx` and image formats; the user's files of
  the same name are never replaced (policy). NVE's preset is installed
  this way; its own ReShade build (`dxgi.asi`) is not (A90).

**Not installable, unchanged:**
- `v_clouds.rpf`: the archive inside is NG-encrypted. Reading it needs
  the decryption that rule 4 keeps out of scope without the owner's
  approval; a whole-archive replacement crashed the game before (A80).
- Files inside DLC archives (`mpheist`, `mpchristmas2017`,
  `mphalloween`): their LML device names are not known (A83 open).
- `_manifest.ymf` (20 copies): one name for 20 different files, so no
  safe path.

## A92 — NVE's own ReShade build · D (owner 2026-12-13)

**Facts.** NVE ships `dxgi.asi`, a ReShade 6.6.2 build marked as NVE's
(version resource). The NVE README says DLSS and FSR are chosen in the
"NVE" tab of the ReShade menu. The user's ReShade (6.8.0, stock) showed
no NVE add-on in its log. NVE's `.pfx` effects (Glare, Rain) look
encrypted, so stock ReShade probably cannot load them (inference, not
tested).

**Question for the owner:** keep the user's ReShade (now: A90 keeps it,
the NVE tab and the `.pfx` effects may be missing), or replace it with
NVE's build (backed up, Geri Al undoes it)? Only the owner's game test
can tell whether the NVE tab shows up with the stock build.

**Owner test (2026-12-13):** with stock ReShade 6.8.0 there is no NVE tab
in the menu, so DLSS/FSR cannot be turned on.

**Decision (owner, 2026-12-13):** offer the package's own build. Built:
the OIV handler records a ReShade build found next to the package
(`Package.reshade_build`, recognised by its version resource, A90). The
report shows a tick box, off by default (answer
`variant:oiv:reshade_build:<dir>` = `use` / `keep`). When ticked, the
build is written in place of the user's ReShade file (`ReShade.asi`, or
the proxy DLL it uses); the user's file is backed up, and Geri Al or
removing the package puts it back. `ReShade.ini` is not touched, so the
menu key stays (End). Without the tick nothing changes (A90).

**v_clouds.rpf (owner, 2026-12-13):** no NG decryption (rule 4). Moved to
the backlog: only if another way is found.

**Owner test 2 (2026-12-13) and fix:** with the build written in place of
`ReShade.asi`, ReShade 6.6.2 (the NVE build) loaded, once, but the add-on
list showed no NVE entry and no DLSS/FSR. Cause (read from the files, not
from source code): `NVE.asi` is NVE's ReShade add-on (it calls ReShade's
`ReShadeRegisterAddon` and names `dxgi.asi` inside), and the ASI loader
loads plugins in name order. NVE ships ReShade as `dxgi.asi`, which loads
before `NVE.asi`; as `ReShade.asi` it loaded after it, too late for the
add-on to register. Now the build keeps **its own file name**, and the
user's ReShade files (`ReShade.asi`, ReShade proxies) are set aside with a
backup instead. The choice can be switched in the Garage both ways
without a re-install (`mod_install::prepare_reshade_build`); an install
made the older way shows as "off" and is put right by switching it on.


## A93 — Black screen after the intro with NVE's add-on active · V (owner test 4, 2026-12-13)

**Owner test 3 (2026-12-13).** The Garage switch put NVE's build in place as
`dxgi.asi`. The game showed the intro video and then hung on a black screen.
The ReShade FPS counter froze and the GPU load stayed low; the owner closed
the game after about four minutes.

**What the logs show.**
- Only one ReShade loaded: `dxgi.asi`, as the first plugin.
- NVE's add-on registered and started DLSS without errors.
- On its first start the add-on changed the game's Frame Scaling in
  `settings.xml` to 2/3.
- The log simply stops after the last textures load. It records no error
  and no crash.
- The previous start ran fine. The only differences from it:
  1. NVE's add-on is now active;
  2. the user's `ReShade.ini` still turns on the "Generic Depth" add-on,
     which NVE's own `ReShade.ini` turns off;
  3. in-game MSAA 4x and reflection MSAA 4x are still on, which NVE's
     README says must be off.

**Decision (GTAForge side).** When the package's own build is used, the add-ons
that the package's `ReShade.ini` turns off (`[ADDON] DisabledAddons`) are also
turned off in the user's `ReShade.ini`. This is recorded as a
`reshadeIniAddons` change, and the user's value comes back when the switch is
turned off or the mod is removed.

**Open.** It is not known which of the three differences caused the hang.
Owner test 4 runs with the add-on change only. If the game still hangs, the
next step is in-game MSAA off. GTAForge does not write `settings.xml`.

**Closed (owner test 4, 2026-12-13): "Generic Depth and/or MSAA".** With
Generic Depth off and in-game MSAA and reflection MSAA at 0 (`settings.xml`
edited by hand, with a backup), the game started. NVE's ReShade 6.6.2 build
loaded, and the NVE tab offered DLSS and DLSS Frame Generation. Which of the
two caused the hang was not tested separately. GTAForge now handles both:
Generic Depth as above, and MSAA through A94.
Further notes from the test:
- Frame Generation at 4x gave a steady 144 FPS but visible image errors and
  heavy input lag. NVE adds DLSS to the game from outside, so it lacks data
  the game would give a built-in integration. 2x is advised.
- Changing the Frame Generation setting while ReShade was still compiling
  froze the game once. The next start was fine.
- NVE's add-on has no NVIDIA Reflex option (its strings name only XeSS's own
  latency mode).

## A94 — The game's `settings.xml`: MSAA off for mods that ask · D (owner 2026-12-13)

**Decision (owner).** When a mod's documents ask for in-game MSAA off (NVE:
"Players must disable in-game MSAA to use the new volumetric clouds"):
- the report shows a tick box, on by default;
- after the install, GTAForge sets `MSAA` and `ReflectionMSAA` in
  Documents\Rockstar Games\GTA V\`settings.xml` to 0;
- the old values come back when no installed mod wants MSAA off any more
  (removal, Geri Al, disable, or the Garage switch).

**How.**
- The file is written through the journal in a transaction of kind
  `gameSettings`, rooted at that folder. Such a transaction may only
  replace the existing `settings.xml`; any other step is refused, and so is
  creating the file. Its revert uses the same rule.
- Only the two values change. The values replaced are kept in the database
  (`meta`). If the user set MSAA again in the meantime, the remembered
  values are dropped and the file is left alone.
- A mod "asks" when one sentence of its `.txt`/`.md`/`.html` documents
  names MSAA together with must / need to / should and disable / turn off.
  A changelog line that only mentions MSAA does not count.
- Packages installed before A94 are read once from their stored copy; they
  show the switch as off, because GTAForge did not change MSAA for them.
- This is the first place GTAForge writes outside the game folder. It is
  limited to this one file and these two values.

## A95 — Settings a mod changes in `settings.xml` by itself · D (owner 2026-12-13)

**Finding (T2).** NVE's `NVE.asi` changes `settings.xml` itself while the
game runs (it set Frame Scaling, `SamplingMode`). GTAForge did not write
that change, so Geri Al did not put it back.

**Decision (owner).** For mods that may change `settings.xml` themselves,
GTAForge keeps a copy of the whole file from the install. When the mod goes
(removal, Geri Al, disable), the settings the mod changed come back from
that copy. The report shows an info line.

**How.**
- A mod "may change it" when one of its game-root `.asi`/`.dll` files names
  `settings.xml` (ASCII or UTF-16). The fields it may change are the
  `<Name value="` patterns in that file's bytes (NVE: `SamplingMode`).
  Nothing in the mod is run.
- At the next settings sync after the install, GTAForge stores the whole
  file and the field list in the database (`meta`,
  `game_settings.snapshot.<mod>`).
- When the mod is no longer installed, each listed field whose value now
  differs from the copy gets the copy's value back. All other fields stay
  as they are, so the user's own changes elsewhere are kept. The write goes
  through the journal like A94 (`gameSettings`), and the copy is dropped.

**Limit.** GTAForge cannot tell who changed a listed field. If the user
changed one of those fields on purpose while the mod was installed, that
value is replaced by the one from before the install too.

## A96 — Optional add-ons of a package · D (owner 2026-12-13)

**Decision (owner).** The optional add-ons of a mod (NVE: 27 packages
under `Optional Add-Ons/`) are tick boxes in the report, off by default,
with a short description each. Variants that cannot go together allow one
choice. In the Garage, an add-on can be added or removed later without
installing the mod again.

**How.**
- An add-on is an `INSTALL` package under the optional folder; `UNINSTALL`
  packages are not offered. Its group is its folder directly below the
  optional folder (`17. Trash Modifier`).
- Two add-ons cannot go together when they are in the same group or change
  the same game file, root file or pack (for example Performance Boost and
  Darker Nights both change the timecycle files). Ticking one unticks the
  others.
- An add-on that only has steps GTAForge does not do, or that replaces the
  gameconfig (GTAForge manages it, A32), is shown but cannot be ticked.
- Each ticked add-on is installed as its own part of the mod, in its own
  LML folders, and goes to the end of LML's `<LoadOrder>`. LML lets the
  later folder win (A58), so an add-on wins the files it shares with the
  main package.
- Garage: adding plans the same steps as the install; removing takes out
  the add-on's files and puts back what it replaced, and prunes its lines
  from `mods.xml`. Both go through the journal.
- The descriptions are GTAForge's own short words from the add-on names;
  NVE's documents do not describe each add-on.

## A97 — A map port's own copies of the game's data files, from an older build · D (owner 2026-12-14)

Liberty City V Remix (v35, owner's archive) replaces game data files in
`update.rpf` with its own copies, in every layout variant:
`common/data/extratitleupdatedata.meta`, `levels/gta5/gta5.meta`,
`heightmap.dat`, `popzone.ipl`, `popcycle.dat`, `weather.xml`,
`images.meta`, `water_heistisland.xml`, `heightmapheistisland.dat`,
`x64/data/tune/playerinfo.ymt`, `x64/textures/graphics.ytd`, and
`dlc_patch/<name>/content.xml` of 8 to 21 game patches. It also replaces
`water.xml`, `distantlights*.dat`, `trains*.dat` (`common.rpf`) and
`minimap.ymt`, `levels.ymt`, `farlods.ydd` (`x64a.rpf`).

The archive is from December 2023. Its `extratitleupdatedata.meta` lists
patch mounts up to `mpChristmas3` / `mpSum2_g9ec`; Legacy 3889 is newer.
**Not known** whether the game on 3889 runs with these older copies (a
newer patch that is no longer mounted could crash or lose content).
GTAForge installs them like any data replacement (LML by game path, the
game's files are not touched, Geri Al removes them). **Owner decision
needed, and the first game test checks it.**

**Decision (owner, 2026-12-14):** install them through LML as proposed;
the game's files are never touched. The first game test of M4.5b checks
whether 3889 starts with them.

## A98 — `<delete>` steps of an `.oiv` · D (owner 2026-12-14)

The East and South-East variants delete 13 and 9 `dlc_patch/<name>/content.xml`
files from `update.rpf`; every variant also deletes the other variants'
root `.asi` files and bridge packs. LML can replace a game file but not
remove one. Deleting the other variants' files is not needed (GTAForge
installs one variant). For the `content.xml` deletes there is no way that
is not a guess: GTAForge skips them and says so in the report. Effect in
the game **not known**; owner decision needed.

**Decision (owner, 2026-12-14):** skip them. A `delete` inside a game
archive is listed in the report (`oiv_skip_delete`) and never done; a
`delete` of a game-root file stays as before (set aside, back with Geri
Al).

## A99 — The user's SHVDN loader and the settings of tools that stay · D (owner 2026-12-14)

**Fact.** The test machine has SHVDN as `ScriptHookVDotNet-Loader.asi` +
`ScriptHookVDotNet.dll` (newer layout). Liberty City V Remix brings the
older `ScriptHookVDotNet.asi`. The names differ, so the same-name rule
would have installed a second SHVDN loader. The package also brings
`HeapAdjuster.ini`, `PackfileLimitAdjuster.ini`, `ScriptHookVDotNet.ini`,
`NativeUI.xml` next to tools the user already has.

**Decision (owner, 2026-12-14: "HeapAdjuster/Packfile/NativeUI/SHVDN
benimkiler kalsın"):**
- SHVDN's loader joins the A90 families: a root `.asi` whose name starts
  with `ScriptHookVDotNet` is not installed when the game folder has one
  under another name. Only the loader is matched; SHVDN's libraries
  (`ScriptHookVDotNet2.dll`, `…3.dll`) keep the same-name rule.
- A package's file that is not a program (`.ini`, `.xml`, …) with the
  same folder and name stem as one of its programs that stays out is not
  installed either: the user's tool keeps its own settings. The report
  says so (`oiv_settings_kept`).
- A package whose game-root files all stay out and that changes nothing
  else (`Fix Unable to find pattern 21`) is left out as a whole
  (`foreign_kept`).

## A100 — A data folder a script names in its own file · D (owner 2026-12-14)

**Fact.** The add-on `Train and CableCar files` brings `TrainSpawner.asi`
and a root folder `addonRails\` with `trains*.dat` files. The `.asi`
contains the text `addonRails/` (it loads that folder). A34 allows a root
data folder only when its name starts with the name of the package's
`.asi`, so `addonRails\` is not installed; the report lists it
(`oiv_skip_data_folder`). The same `trains*.dat` files also go into
`common.rpf` through LML, so the train may still run without the folder;
**not known**.

**Decision (owner, 2026-12-14: "only if it holds data files"):** a root
data folder is also installed when one of the package's own root `.asi`
files contains its name followed by `/` or `\` (ASCII or UTF-16, any
case; `.asi` files up to 64 MiB are read) **and** none of the package's
files in that folder has a code extension (`asi`, `dll`, `exe`, `com`,
`bat`, `cmd`, `ps1`, `vbs`, `js`, `cs`, `vb`, `lua`, `py`, `msi`, `scr`,
`jar`, `sys`). Same limits as A34 otherwise (`policy::data_folder_ok`,
journal, removed with the mod). Code: `oiv::named_by_asi`,
`Package::named_folders`. Test:
`a_data_folder_the_asi_names_is_installed_when_it_holds_no_code`. The
real `TrainSpawner.asi` names `addonRails/`.

## A101 — Small archive entries and the compression-ratio limit · D (owner confirmed 2026-12-14)

**Fact.** Liberty City V Remix's packages hold a 49 KB `heightmap.dat`
that compresses more than 200:1. The per-entry ratio check
(`deps/archive.rs`, intake) refused the whole 10.8 GB archive.

**Decision:** entries of 1 MiB or less are not held to the per-entry
ratio (`RATIO_FLOOR`); a bomb needs a large output. The entry count, the
per-file size, the total size and the whole-archive ratio of 7z / rar
still apply, and entries above 1 MiB keep the 200:1 check. Tests:
`a_small_file_that_packs_well_is_not_a_bomb`, `limits_are_enforced`,
`a_bomb_inside_a_nested_archive_is_still_refused`.

## A102 — Files a package puts inside its own pack are not installed · D (owner confirmed 2026-12-14)

**Fact.** Liberty City V Remix East replaces `jersey_metadata.rpf` inside
its own `jersey` pack (`<archive path="update\x64\dlcpacks\jersey\dlc.rpf">`).
GTAForge opened that archive (A80) and installed its 27 files with LML
**by name**, among them `_manifest.ymf`, a name every pack of the game
uses. LML's log on the test machine lists the file. Test 1 ended in endless
loading after the story-mode start. Test 1b (those files switched off)
still loaded endlessly, so this was not the only cause; the rule stays.

**Decision:** files a package puts inside one of its **own** packs (a pack
it adds or registers) are never installed by name. They are skipped and
listed (`oiv_skip_pack_edit`); the pack is installed as shipped. Edits
inside the game's own DLC packs keep A82. Building the pack again with the
edit (OPEN archives only, rule 4) is possible later work, after an owner
test. Tests: `a_chosen_layout_installs_with_its_loose_pack_and_the_user_s_tools_stay`,
`steps_become_packs_registrations_replacements_and_root_files`.

**Garage.** An installed OIV package's replacements are listed in groups
(game folder, the archive the package names, or "files GTAForge no longer
installs"); a group switched off is taken out of the LML folder's
`install.xml` through the journal, its files stay, and switching it on
puts the entries back. Used to narrow down a problem without a reinstall.
The package's scripts (root `.asi`, SHVDN scripts in `scripts/`) are one
more group per part; switched off they are taken out of the game folder
through the journal and put back from the mod's store (M4.5b test 4).
A group switched off comes back on after the mod is disabled and enabled
again.

## A103 — Redux v1.21 data files match build 3889 · O (2026-12-14)

Redux v1.21's own changelog says its weapons, population, traffic,
wanted level, dispatch, timecycle, weather and blood files were rebuilt on
the current game's files. GTAForge cannot compare them with the game's
copies: those live in `update.rpf`, which is NG-encrypted (no decryption,
rule 4). Assumed true; the owner's game test decides. Redux's
`gameconfig.xml` is never installed (GTAForge's own, A32).

## A104 — irrKlang is a shared audio library · D (owner, 2026-12-15)

After Hours SP and Working Burger Shot bring irrKlang (`irrKlang.NET4.dll`,
a .NET assembly without an SHVDN reference, and its native plugins
`ikpFlac.dll`, `ikpMP3.dll`). Owner's decision: `ikpMP3.dll` goes in the
game folder, `irrKlang.NET4.dll` and the other `ikp*.dll` in `scripts\`,
wherever the archive has them. irrKlang is a shared library like LemonUI
and NativeUI: written once, every mod that brings it or references it is
a user, removed with its last user. Copies a mod installed as its own
files (mapped by hand) are moved to the shared record when the app starts
(`mod_install::link_irrklang`; database only).

## A105 — the peds.meta entry GTAForge writes for an add-on ped · D (2026-12-15)

Loose add-on ped models (Mai Shiranui V) come without `peds.meta`; the
community writes it with a third-party editor. For GTAForge to install
them it must write the `CPedModelInfo` entry itself: name, female or
male (the readme says), not streamed, and defaults for the rest (ped
type, movement clip set, personality, combat info, …). Those defaults
are not known from documentation GTAForge may use, and the game's own
`peds.meta` is in an encrypted archive (rule 4). Open: which entry to
use, and whether the owner wants this at all.

**Decision (owner, 2026-12-15):** GTAForge builds the pack itself.
Templates the owner chose, inspected (nothing installed):

- *Addon PedSelector 1.19*: its pack has only `setup2.xml`, a content
  file and an empty `peds.rpf`; the ped entries live in a file its own
  editor writes outside the game folder. No template.
- *Custom Female33 (FiveM)*: one entry, `IsStreamedGfx` false, but every
  value is the male one (`CIVMALE`, `move_m@…`, `STANDARD_MALE`) although
  the model is female. Not used.
- *PedFixes v17* (`ffpedfix` pack, Legacy): `common/data/peds.meta` with
  one complete female, not-streamed entry (`CIVFEMALE`, `move_f@generic`,
  `STANDARD_FEMALE`, `Streamed_Female`, …), registered as
  `PED_METADATA_FILE`; the models in an archive registered as
  `PEDSTREAM_FILE`. **This entry is the template**, copied field for
  field; only `Name` changes. Its `residentTxd` is kept, its empty
  `multiTxdRelationships` list is left out.

Rules: one pack per model (`gfped_<model>`, each outfit its own tick
box), `x64/models/cdimages/<pack>.rpf` holds the four model files; the
model name is the spawn name (copyable in the Garage). Female / streamed
come from the mod's ReadMe (the AddonPeds editor line, e.g. "Set it
Female and False (Is Streamed)"); without it the user is asked.
**Still open:** male and streamed peds (no template among the three):
such a part is blocked, not guessed.

## A106 — the male add-on ped entry · D for not-streamed males (owner, 2026-12-16); streamed males O

A105 left male and streamed peds blocked: no template among the three
inspected mods. Most superhero characters are male. Plan: the first male
add-on ped mod the owner brings is inspected the way PedFixes was. A
`peds.meta` there with one complete entry whose values are male
throughout (`Pedtype` `CIVMALE`, `MovementClipSet` `move_m@…`,
`DefaultTaskDataSetName`/personality `…_MALE`, not a female value left
in, the Female33 problem) becomes the male template, copied field for
field, only `Name` changing, the same as the female one. Places to look,
in order: the mod itself (a ready `dlc.rpf` with `peds.meta`), a male
entry in a ped-fix pack like PedFixes, an add-on ped pack that ships a
`peds.meta` for several peds. Until the owner approves one entry, male
parts stay blocked with the "henüz desteklenmiyor" choice. Streamed peds
(`IsStreamedGfx` true, component files) stay out until a mod needs them.

## A107 — ped replace in the game · O (2026-12-16)

Ped replace by the game's own model name (`player_zero.yft`,
`a_m_y_hipster_01.ydd`, props `<model>_p.*`) is supported since M5: a
name-only LML `<FileReplacement>` (A50, A58). That form was verified in
the game for cars and weapons (R1–R4), **not yet for peds**. Ped
component files (`jbib_000_u.ydd` …) inside a folder named after a ped
are not installed (`ped_components_unsupported`): the name alone does
not say which ped's file it replaces. Owner test with the first
character-replace mod: the player or a pedestrian looks like the mod;
uninstall brings the original back.

## A108 — `.ycd` animation files · O (2026-12-16)

`.ycd` (clip dictionaries) are recognised today only inside a car's
folder, where they go into the car's pack. A loose `.ycd` elsewhere is
left as unrecognised. Two cases, decided when a mod shows them:

1. A `.ycd` named like a game clip dictionary (replace): a name-only
   LML `<FileReplacement>` like the other replace files. Needs a list of
   game clip dictionary names (from documentation, not from game
   archives, rule 4) and an owner test.
2. A new clip dictionary a script uses (add-on): a pack GTAForge builds
   with the `.ycd` in an archive the content file registers, the way
   peds go (A105). Which content `fileType` loads clip dictionaries is
   not known yet; it comes from the mod's own content file or public
   docs, not guessed.

Script mods that read a `.ycd` from their own data folder keep it there
(A34, A100).

**Preparation (2026-12-17), for the superhero test mod:** a superhero
mod usually ships a script (`.asi` / `.dll`), the character and its own
animations. Checklist when it arrives: (1) where the mod's ReadMe puts
each `.ycd` (a script data folder → kept with the script, works today;
a game clip dictionary name → replace case 1; a new name → case 2);
(2) for case 2, the `fileType` its own content file or install text
uses; (3) whether its script loads the clip dictionary by name (then the
name must not change). Nothing is built before the mod is inspected.

**Candidates (2026-12-16), for the owner to bring:** *ExtraPeds [DLC
Ready] 1.1* (DgtlBrandxn, gta5-mods.com/tools/extrapeds): a reusable
add-on DLC with ped personality templates "Cop, Swat, Black Ops, Civ
Male and Female"; the most promising, its files decide. The alt:V
streaming guide (docs.altv.mp, stream_peds) links a male template on
pastebin (8ggPMs2x), not reachable from here. *addon streamedped (Male)
V0.3* ships no `peds.meta` (needs AddonPeds): not a template.

## A109 — an add-on ped model used as a replace · O (2026-12-16)

Mods titled "Add-On Ped / Replace" (Improved Spider-Man) ship only
add-on names; for replace the user renames the four files to a game
ped (`player_zero` …). GTAForge could offer "use as a replacement for
…" and write the files under the game name through LML. Not known: which
game peds accept a single-model (non-component) replacement, above all
the story players, whose models use components. Not built until the
owner decides and a game test shows it.

**ExtraPeds 1.1 inspected (2026-12-16, nothing run or installed):** the
`.oiv` adds only a 4 KiB `dlc.rpf` whose `peds.meta` the user fills by
hand; the batch tool pastes text templates. `civmale.txt` is one complete
entry (`CIVMALE`, `MOVE_M@MULTIPLAYER`, `STANDARD_PLAYER_MALE`, male
gesture/facial/viseme sets) but built from the online freemode ped:
`IsStreamedGfx` true, `IsHeadBlendPed` true, `ExpressionSetName`
`expr_set_mp_m_freemode_01`, `Personality` Biker, `RelationshipGroup`
`AMBIENT_GANG_LOST`, `DecisionMakerName` Gang, `PedVoiceGroup`
`SILENT_MP_PVG`. No not-streamed example. Its female template keeps
male values (gesture, facial, pose matcher, capsule), so the author did
not tune them per sex. Not a clean civilian male template; owner to
decide.

**ExtraPeds rejected (owner, 2026-12-16):** online freemode based, gang
behaviour, streamed only. A106 stays open.

**Next candidates (2026-12-16), no page says in words that a `peds.meta`
ships:** *Beastars Ped Pack V1.1* (WolfFire23309): its own dlcpack
folders (`beastars_peds`, `katana`) added to `dlclist.xml`, so the
pack must register its peds itself; mostly male characters (Legoshi,
Louis, Bill). The ReNNie guide (lucienlmy/5mod-tutorials, 2019) links an
"addonpeds dlcpack template" (mediafire) whose `peds.meta` is edited by
hand. Either is inspected only when the owner brings it.

**Redux v1.21 checked (2026-12-16):** no `peds.meta`/`peds.ymt`; its ped
files are `ambientpedmodelsets.meta`, `pedaccuracy.meta`,
`pedperception.meta`, `pedhealth.meta`, `peddamage.xml` (no
`CPedModelInfo` entries). Owner: male add-on peds wait; Beastars not
fetched.

**ReNNie addonpeds template inspected (2026-12-16, nothing installed):**
`dlc.rpf` with `content.xml` (`PED_METADATA_FILE` + two `PEDSTREAM_FILE`
archives, the same layout as A105) and a `peds.meta` with commented
groups: 7 "NORMAL MALES" (`IsStreamedGfx` false) and 8 "STREAMED MALES"
(true), all `CIVMALE`, `move_m@generic`, `expr_set_ambient_male`,
`STANDARD_MALE`, `CIVMALE` relationship group, male gesture, facial and
viseme sets, `Personality` `SERVICEMALES`, walk `move_m@business@c`.
The seven normal males are identical but for `Name`. Each male entry has
36 fields, the PedFixes female 70: missing are props, ped component
names, `Radio1/2`, offsets, `HDDist`, `Sexiness`, `PedVoiceGroup` (the
readme says SILENT_PVG, the lines carry none), `IsHeadBlendPed` and
others; the game then uses its own defaults (not known). Owner to
approve or reject.

**Decision (owner, 2026-12-16):** the ReNNie "NORMAL MALES" entry is the
male, not-streamed template, field for field (36 fields, missing fields
not filled in), one change: `MovementClipSet` `move_m@generic` instead of
`move_m@business@c`. Code: `handlers/ped.rs` `MALE_ITEM`, chosen when the
ReadMe or the user says male. Streamed males stay blocked. First use:
Improved Spider-Man v2.2 (seven outfits; "Closed Eyes" textures as a tick
box per outfit, `ped-alt:<model>`).

## A109 — deferred (owner, 2026-12-16)

Using an add-on model as a replacement waits; replace (A107) is tested
first with a real mod that ships game ped names.

## A110 — Spider-Man crash on entering story mode (ERR_GEN_ZLIB_2) · V (closed 2026-12-17)

Owner test: seven Spider-Man outfits installed as male add-on peds;
the game stops with ERR_GEN_ZLIB_2 ("Failed zlib call") while entering
story mode. Mai (three packs, same path) works.

Checked on the installed packs (copies, nothing changed in the game
folder): every resource in all seven packs is byte for byte the mod's
own file; each one's deflate body inflates whole; content, setup and
`peds.meta` are stored uncompressed, as in Mai's packs; the archive
layout matches Mai's. An independent parse of the raw archive bytes
(public RPF7 layout) agrees. So the packs are written correctly; the
cause is not in what GTAForge wrote, and is not known.

Not yet tested, for the owner: (1) one outfit only (Homecoming) →
if it works, the number of packs or one outfit is the cause; (2) the
outfit alone with the female template (the male entry lacks 34 fields
the female has, e.g. `PropsName`); (3) the mod's own models outside
GTAForge (AddonPeds, as its readme says) → shows whether the models
themselves load on this build.

New check (A110): before install, every resource body in a built pack is
inflated as the game does (`gtaforge_rpf::format::check_resource_body`).
The page sizes the RSC7 flags promise are **not** checked: the only
formula found is in a CodeWalker function (rule 3, not used). The
diagnosis above compared them with a formula from memory, outside the
repo, and all matched; that is not evidence the repo may rely on.

A110 update (owner test 2026-12-17): **Homecoming alone works** (male
entry, model and textures whole, moves as a male). Comparison of the
seven outfits' files (mod's own files, unchanged in the packs):

| Outfits | ydd / yft / ymt | Name |
|---|---|---|
| Homecoming (works), Anti-Venom, Civil War, Symbiote | byte-identical to Homecoming's | no brackets |
| Homecoming (Unmasked), Civil War (Unmasked) | own ydd (shared by the two) | brackets |
| Homecoming (Web Wings) | own ydd | brackets |

So Anti-Venom, Civil War and Symbiote differ from the working outfit
only in their texture (ytd). The three outfits whose ydd differs are
exactly the three with `(` `)` in the model name, so name and model
cannot be told apart from these files. Not known which of the three
causes the crash, if any, or whether the number of packs does.

Next owner tests, one at a time (each after removing the last):
1. Homecoming + Homecoming (Web Wings). Crash → the cause is in Web
   Wings (its ydd or its bracketed name); works → go to 2.
2. Homecoming + both Unmasked. Crash → the Unmasked ydd or the name.
3. Homecoming + Anti-Venom + Civil War + Symbiote (same model, plain
   names). Crash → the number of packs or a texture.
If 1 or 2 crash, a later step could rename the model without brackets
(the spawn name changes); that is not done without the owner's yes.

A110 update (owner tests 2026-12-17, later): Homecoming + Web Wings works
(the bracketed name is not the cause); adding both Unmasked outfits made
story mode hang on a black screen. File comparison (the mod's own files,
copied byte for byte by GTAForge, every one below 16 MiB, every body
inflates whole):

| | Homecoming (works) | Unmasked (both share it) |
|---|---|---|
| ydd | 520,480 B, 768 KiB inflated | 933,267 B, 1,792 KiB inflated; holds `hair` and `uppr` parts besides `head` |
| ytd | 2.8 MB, 9.0 MiB inflated | 3.9 MB, 13.0 MiB inflated |
| yft, ymt | — | byte-identical to Homecoming's |

So the Unmasked model adds parts, but it ships Homecoming's skeleton
(yft) and component file (ymt), which list none of them. That mismatch
is the likely cause (not proven, rule 5); either way it is in the mod,
not in GTAForge. **Decision (owner):** known issue, per outfit: the
entry's `outfit: true` warns at that outfit and starts it unticked
(once; the user may tick it again), the rest of the mod is not marked.
Status D for the handling; the crash cause stays O.

A110 closed (owner test 2026-12-17): the five outfits without the
Unmasked ones (Anti-Venom, Civil War, Homecoming, Web Wings, Symbiote)
installed together all work. The cause is the mod's two Unmasked
outfits; GTAForge's packs were right. Handling: known issue per outfit
(above). Also fixed: a new drop forgets earlier outfit tick boxes, so
every outfit starts ticked and the known-problem ones off.

## A111 — streamed add-on peds (component folders) · O (2026-12-17)

Preparation for the superhero test mod (owner brings it). What is known:

- **Entry:** in the ReNNie template (A106) the "STREAMED MALES" entries
  differ from the approved "NORMAL MALES" entry in exactly one field,
  `IsStreamedGfx` `true` (checked field by field on all 49 entries; the
  `Name` aside, nothing else differs, `MovementClipSet` included). So a
  streamed male would be `MALE_ITEM` with that one value, nothing filled
  in. Streamed females: the PedFixes female (A105) has no streamed
  variant; its `Personality` is already `Streamed_Female`, so the female
  case needs its own check before it is offered.
- **Files:** the template's own comment says a streamed ped is "a folder
  + yft + ymt": `<model>.yft`, `<model>.ymt` and a folder `<model>/`
  with the component drawables and textures (`head_000_r.ydd`,
  `head_diff_000_a_whi.ytd`, `uppr_…`, `lowr_…`, props `p_head_…`). The
  `PEDSTREAM_FILE` archive layout then is the same as today plus that
  folder. Not known yet, taken from the test mod and not guessed:
  whether the folder sits beside the yft in the archive (the template
  comment says so; the readme of the test mod decides), and whether the
  `.ymt` must list exactly the component files shipped.
- **Today:** a ReadMe that says streamed blocks the ped
  (`ped_streamed_unsupported`); component files in a folder named like a
  ped are not claimed as add-on peds (they are left as unrecognised).

Plan, after the owner's yes on the test mod: detect the
`<model>.yft` + `<model>.ymt` + `<model>/` shape, build the pack with
the folder, use the male entry with `IsStreamedGfx` `true`, verify the
same way as A105 (whole resource bodies, A110), and test in the game
(spawn, walk, cutscene not required).

A111 note (2026-12-18): the female side is verified in the game (A114,
Lara: female entry with `IsStreamedGfx` true, component folder in the
ped archive). The male side uses the same method with the male entry
(the one-value difference shown in the ReNNie template), so it will very
likely work too; still to be confirmed with a streamed male mod.

## A112 — JulioNIB script mods (`.ndll`, NIBSHDotNet) · O (2026-12-17)

Test mod: "Superman V2.R3c Free" (JulioNIB, archive name; the script's
own version resource says only 1.0.0.0). Inspected only, nothing
installed or run. The archive holds three OIV packages and three texts:

| Package | What | GTAForge today |
|---|---|---|
| SupermanV2 by JulioNIB | `Scripts/Superman V2.ndll` (2 MB, .NET 4.5.2, obfuscated), `NAudio.dll`, `DirectShowLib-2005.dll`, 107 images / sounds in `Scripts/Superman V2 script files/` | read as an OIV package: 110 files to `Scripts/`; the `.ndll` is not seen as a script, so no needs are checked |
| Suits INI files | six suit `.ini` files (model per suit) | OIV package, 6 files |
| Props (replace) | `p_chem_vial_02b_s.ydr`, `p_gcase_s.ydr` replacing props in `x64g.rpf\levels\gta5\generic\cutsobjects.rpf` (game archive) | read as a replace, then **blocked** as a file "next to an OIV package" (`oiv_companion_later`): wrong, it is a package of its own |

Facts:
- **Script runtime:** `.ndll` is loaded only by JulioNIB's NIBSHDotNet
  ("my custom version of ScriptHookVDotNet v2.10.9", README), from a
  Patreon post, plus his NIBMods Menu. The `.ndll` references the v2
  API assembly (`ScriptHookVDotNet`, namespace `GTA`). ScriptHookV is
  needed. Not known: whether NIBSHDotNet runs on build 3889, and
  whether it replaces or sits beside the SHVDN GTAForge manages (A33).
- **Optional:** the Dismemberment mod (jedijosh920 & CamxxCore,
  gta5-mods) for hiding body parts; the script calls
  `DismembermentASI.asi` by name.
- **No character model in the archive.** Suits name models: `player`
  (keep the current player, works without any model), `Brightburn`
  (gta5-mods add-on ped, free), `Superman_JL_Dreadnot`,
  `superman_black_Dreadnot`, `homelander`, `man_of_steel_black`
  (Patreon). The model name in the suit's `.ini` must equal the
  add-on ped's spawn name.
- **No `.ycd`** in any package and no clip dictionary name in the
  script: it uses the game's own animations. A108 is not exercised by
  this mod.

Plan, each step after the owner's yes:
1. Fix: an OIV replace package in an archive with other OIV packages is
   installed as its own package (not `oiv_companion_later`); the two
   props go as name-only LML replacements (A50, like weapons).
2. NIBSHDotNet as a dependency (metadata only, rule 6; the user
   installs it from the author's page): a `.ndll` in `Scripts/` needs
   it; the report says so before install. Its files are inspected
   first (owner brings them): what it installs, whether it replaces
   `ScriptHookVDotNet.asi`, which builds it supports.
3. Dismemberment as an optional need (a hint, not a blocker).
4. Suits: show the model each suit wants and whether it is installed
   (an installed add-on ped's spawn name matches); first game test with
   `0_keepPlayerChar` (no model), then Brightburn as an add-on ped
   (streamed or not decides A111).

A112 update (owner approved steps 1, 3, 4; 2026-12-17): done.
1. An OIV package read as replacements (`oiv_replace_steps`) next to
   another OIV package is installed as its own package. Trial on the
   real archive (fake game folder): props in their own LML pack, script
   and suits to `Scripts/`, uninstall clean.
3. A script in `Scripts/` (`.ndll`/`.dll`) that names
   `DismembermentASI.asi` gets an info note (optional, never a blocker).
4. Suit `.ini` files (`Scripts/…/Suits/*.ini`, `[general]` `name=` /
   `model=`) are listed on the card with "kurulu / kurulu değil"
   (installed add-on ped spawn names and this batch's peds; `player`
   needs no model). A base-game ped name would show "kurulu değil";
   none of this mod's suits uses one.
Step 2 (NIBSHDotNet as a dependency) waits for its files. Its author's
pages: the README and "Required plugins" text link
`https://www.patreon.com/posts/22783974` and
`https://www.patreon.com/posts/nibmods-menu-22783974`; the author's
setup guide (gtaxscripting.blogspot.com, 2020-09-28) links
`https://www.patreon.com/posts/nibmods-menu-and-22783974` and says to
install its "Setup package.oiv". Patreon refuses automated reading, so
whether NIBSHDotNet replaces or sits beside SHVDN is not known from the
page; it is read from its files when the owner brings them.

A112 update (2026-12-17, NIBSHDotNet inspected, owner's download from
the author's Patreon: "NIBmods Menu and Plugins - GTA 5 Legacy (Rel.
11)"; nothing run). Its "Setup package.oiv" puts:

| File | Where |
|---|---|
| `NIBSHDotNet_loader.asi`, `NIBSHDotNet.dll`, `NIBSHDotNet.xml`, `zNIBSHDotNet_closer.asi` (+ readme) | game root |
| `NIBMods.net.ndll` (the menu), `NAudio.dll`, `NAudio.xml`, `DirectShowLib-2005.dll` | `Scripts/` |
| `weaponsList.txt` | `Scripts/NIBMods script files/` |
| `NIBMods.Dev/SpawnMenu/PreviewImages/area.png` | a root folder |

- It does **not** touch `ScriptHookVDotNet.asi` / `.dll`: "doesn't
  replaces the original ScripthookVDotNet plugin, both can be installed
  at same time"; it loads only `.ndll` files, "other mods by other people
  won't be affected" (its installation text). Its own readme warns never
  to put plugin files (`NIBSHDotNet.dll`, `ScripthookVDotNet.dll`) into
  `Scripts/`. So SHVDN mods (Menyoo plugins, After Hours, Burger Shot)
  are not expected to change; to be confirmed in the game test.
- One risk: regular SHVDN reads every `.dll` in `Scripts/`; `NAudio.dll`
  and `DirectShowLib-2005.dll` there are plain libraries (other SHVDN
  mods ship them too), so SHVDN finds no script in them.
- GTAForge installs the package like any OIV mod; it leaves out
  `NIBSHDotNet.xml` (IntelliSense docs) and the readme as root files it
  does not write, and the `NIBMods.Dev` folder (a preview picture of the
  spawn menu; A34 root folders only next to an `.asi` of their name).
  `NIBSHDotNet.ini` (optional reload key) is not installed.
- Requirements in its text: Script Hook V + ASI loader, .NET 4.5.2, VC++
  2013 and 2015 x64. HELP.txt: test with a clean `Scripts`/`mods`, the
  "keep player character" suit first; the added-peds limit fix guide.

Done (step 2): `nibshdotnet` in `data/dependencies.json` (page only, the
author's Patreon post; detected by `NIBSHDotNet_loader.asi`; release Rel.
11 by sha256, no build listed yet, so it shows "not verified" until the
owner's test). An OIV package with a `.ndll` in `Scripts/` needs it; the
NIB package in the same batch satisfies it. Byte-identical `Scripts/*.dll`
of OIV packages are shared (A104 rule: written once, removed with the
last user); different copies still clash. Trial on both real archives
(fake game folder): install and uninstall clean.

## A113 — Superman V2 props on build 3889 · O (2026-12-17)

The props package replaces `p_chem_vial_02b_s.ydr` and `p_gcase_s.ydr`
in `x64g.rpf\levels\gta5\generic\cutsobjects.rpf` (the package says so).
GTAForge installs them as name-only LML replacements, the mod's files
byte for byte (RSC7 v165, bodies inflate whole). Story mode crashed
(ERR_GEN_ZLIB_2) after the NIB package and Superman V2 were installed
together. Not known: whether the props cause it (3889's own copies are
inside an encrypted archive GTAForge does not read, rule 4), whether the
script needs them for its powers, or whether NIBSHDotNet or the scripts
cause it. Owner test in M6.md (switch off only the props package in the
Garage). Until then no guess goes into code.

A113 update (owner game test 2026-12-17): props on → ERR_GEN_ZLIB_2
entering story mode; props switched off in the Garage → the game loads,
flight and HUD (energy / health) work. **Decision (owner):** the props are
not compatible with 3889 and install switched off. Known-issues entry with
`package: true` (sha256 of `p_gcase_s.ydr`): that replace package installs
with its LML entries off, the report warns, the Garage shows "Prop'lar"
with the problem on its own line and can switch it on. Why they crash is
not researched for now. Status D for the handling; the cause stays O.

A113 follow-up (owner, 2026-12-19): when a mod offers the same props as
an add-on pack and as a replace package (Thor by JulioNIB), the add-on
one is chosen until the user picks the other (`addon_default`); the
replace version stays selectable.

## A114 — streamed female add-on ped entry (Lara Style II) · V (closed 2026-12-18)

Test mod: Lara Style II v2.0a (alex189): `LaraX.yft`, `LaraX.ymt`, folder
`LaraX/` with 129 component files; ReadMe: AddonPeds, "Ped Type: Female",
"Is Streamed: True", spawn name `LaraX`; files go into the ped archive
(`peds.rpf`) with the folder beside the two files.

What GTAForge does (owner approved 2026-12-18):
- Detects `<model>.yft` + `<model>.ymt` + `<model>/` (`.ydd` / `.ytd`)
  without a `<model>.ydd` as a streamed ped; "Ped Type: Female" on its own
  ReadMe line counts as the gender.
- Builds the usual ped pack (A105) with the folder inside the
  `PEDSTREAM_FILE` archive (`…/gfped_larax.rpf/LaraX/…`) and the female
  entry (A105) with `IsStreamedGfx` `true`, nothing else changed. A111
  showed this one-value difference for males in the ReNNie template; for
  females it is **assumed** (no streamed female template): hence O, and a
  report warning until the owner's game test.
- Extras: a folder outside the ped's own folder whose `.ydd` / `.ytd`
  files all carry names of the ped's component files is one tick box
  ("Alternative parts"), off by default; `Part 01` / `Part 02` folders are
  one set (later wins). Sets that share a file exclude each other (Denim
  Jacket and Weapon Holster share `accs_002_u.ydd`).
- Menyoo saved outfits (`<OutfitPedData>` files) are one part for
  `menyooStuff/Outfit/`, ticked by default.

Owner game test (one): install Lara, spawn `LaraX` in Menyoo, walk, change
a few clothes / hair in Menyoo's ped component menu. Works → A114 V;
invisible, T-pose or crash → the streamed female entry needs more than the
one value.

A114 update (owner game test 2026-12-18): Lara installed (no alternative
parts, Menyoo outfits on) → ERR_GEN_ZLIB_2 on "Entering Story Mode",
before the ped was spawned. Checked on the installed pack (a copy, nothing
changed in the game folder):
- all 131 resources in the ped archive are byte for byte the mod's own
  files; every `.ydd` / `.ytd` / `.yft` / `.ymt` in the mod is RSC7
  (versions 165 / 13 / 162 / 2), none is 16 MiB or larger, none is unpacked;
- the outer and inner archive tables are well formed (block offsets and
  sizes agree); the inner ped archive is 111 MB (the working Spider-Man
  ones are about 3 MB);
- the Menyoo outfits are seven plain XML files in `menyooStuff/Outfit/`,
  not a pack; the finish screen counted them as "1 map pack" (label bug,
  fixed: "Menyoo kıyafetleri (7)").

Not known: whether the game accepts a streamed component folder in an
add-on `PEDSTREAM_FILE` archive this way, whether the female streamed
entry needs more fields, or whether the mod itself loads on 3889.
Common point with A80 / A110 / A113: in each, the files are the mod's own,
copied unchanged; Road Fix and the Superman props did not go through
GTAForge's archive writer at all, and five Spider-Man packs built by it
work. So on this evidence the writer is not a shared cause; the cause
here stays O. Next owner test: the mod installed its own way (AddonPeds,
as its ReadMe says) outside GTAForge.

A114 deferred (owner, 2026-12-18): the AddonPeds comparison test is not
done for now. Known-issues entry (`outfit: true`, sha256 of `LaraX.ymt`):
Lara starts unticked with the warning "Oyun hikâye modu yüklenirken
çöküyor, sebebi araştırılıyor"; the user may tick it again. Next step:
try a second streamed add-on ped mod. If it crashes too, the cause is in
GTAForge's streamed ped pack; if it works, the cause is in Lara. Listed in
`docs/release-blockers.md`.

A114 closed (owner game test 2026-12-18, later): Lara works. The first
start gave ERR_GEN_ZLIB_2; the second start of the game loaded fine, so
the crash is occasional, not every time. `LaraX` spawns, walks, no T-pose;
the Menyoo outfits (goth girl, aesthetic casual, real estate agent) load
with the right parts; a fresh spawn wears the 0 parts (hat, T-shirt),
which is normal. So the streamed female entry (female template with
`IsStreamedGfx` true) and GTAForge's streamed ped pack are right. The
report no longer warns "not tested"; the known-issues entry is now
`works` with a note about the one load error on the first start (keyed by
`LaraX/accs_diff_001_a_uni.ytd`), installed ticked. Why the first start
failed is not known; listed in `docs/release-blockers.md`.

## A115 — add-on engine sounds and "put this sound on that car" · O (2026-12-18)

Test mods (inspected, nothing run): "Lamborghini 5.2L V10 Engine Sound"
v3.0 (Aquaphobic) and "Streiter V12 / Nissan Skyline RB26 Engine Sound"
(PantaRei).

| | V10 (Aquaphobic) | RB26 (PantaRei) |
|---|---|---|
| Single player form | `.oiv`: one `<add>` of `mod/aq68lam52v10/dlc.rpf` to `update\x64\dlcpacks\aq68lam52v10\dlc.rpf` plus the `dlclist.xml` line | ready `add-on/sound_str020rb26/dlc.rpf` (classic dlcpacks folder) |
| `dlc.rpf` | `content.xml`, `setup2.xml`, `x64/audio/<n>_game.dat151.rel`, `<n>_sounds.dat54.rel`, two `.nametable`, `x64/audio/sfx/dlc_<n>/<n>.awc` + `<n>_npc.awc` | same, without the `.nametable` files |
| `content.xml` | `AUDIO_GAMEDATA` (`…/audio/<n>_game.dat`), `AUDIO_SOUNDDATA`, `AUDIO_WAVEPACK` (`…/audio/sfx/dlc_<n>`), nothing else | same |
| Other copies | `FiveM Resource/` (with `fxmanifest.lua`), `Documentation/` (`.rel.xml`, `.nametable`) | `fivem/sound_str020rb26/` (with `fxmanifest.lua`) |
| Sound name | `aq68lam52v10`: readme ("replace this line with `<audioNameHash>aq68lam52v10</audioNameHash>`"), the package description and `Documentation/…dat151.rel.xml` (`Item type="Vehicle"`, `Name` `aq68lam52v10`) | no readme; `setup2.xml` `nameHash` `str020rb26`; its joaat hash is in `str020rb26_game.dat151.rel` at the same place as the V10's `Vehicle` item hash in its own file |

What GTAForge does (owner's plan, 2026-12-18):
- **Recognising:** a `dlc.rpf` whose `content.xml` lists only `AUDIO_…`
  files, one `AUDIO_GAMEDATA`, is a sound pack. Sound names are the
  pack's `nameHash` and the stem of `<stem>_game.dat`, **kept only when
  the name's joaat hash is in that `.rel` file's bytes**. This is a
  check, not a reading of the `.rel` format: the format itself is not
  documented in any source we use, so which item the hash belongs to
  (a `Vehicle` item) is known for the V10 from its own XML and **assumed
  for the RB26** (the hash sits where the V10's does). The owner's game
  test with one of them settles it for both.
- **Install:** the pack unchanged in its own LML folder (`<DlcRpf>`,
  like weapons). The V10 keeps its OIV path (A39/A81: the `dlclist.xml`
  line becomes LML's own load). FiveM and documentation copies are left
  out with a reason.
- **"Put this sound on that car":** a car's sound is its `audioNameHash`
  in `vehicles.meta` (both readmes say so; A29 already reads it). The car
  part gets an `audio` change (model → sound); the car's merged pack is
  rebuilt from the stored mod with every change applied (renames first),
  through the journal, like a rename (M2). Only the text inside that car's
  own `<audioNameHash>` changes; the mod's files in the store never do.
  Several cars are one transaction; the values before are stored
  (`sound_batch`, DB v12) so the batch is undone in one step (a new
  transaction). One car can go back to its own sound alone. Only sounds of
  installed mods, base-game car names (A29 list) or the car's own sound
  are accepted. Cars installed as shipped in their own folder (A19, A35,
  A36) are not changed: their pack is the mod's own file. A car whose
  sound mod was removed is flagged ("may have no engine sound").
- **Not known:** whether the game needs anything else for a car to use an
  add-on sound (for example the sound pack loaded before the car pack);
  LML loads both as add-on packs. Settled by the owner's game test.

Owner game test (one), in `docs/milestones/M6.md`. Works → A115 V.

A115 update (owner game test S1, 2026-12-18): the V10 put on nine cars in
GTAForge packs → story mode loads about 10 s, then the game closes without
a message (twice). "Undo" → the game loads; the V10 pack stays installed.
Checked offline (a copy of the app's database, nothing written to the
game folder): the packs GTAForge builds with the sound differ from the
undone ones **only** in each car's `<audioNameHash>` value; same entries,
order, sizes, compression, other cars, `content.xml` and `setup2.xml`;
encoding, CRLF line ends and indentation kept. The undo is a rebuild by
the same code and loads, so the rebuild itself is not the cause. Next
cause checked: A116.

## A116 — an add-on sound pack loads before every car pack; xk hang open · V (closed 2026-12-19)

GTAForge's merged car packs have `setup2.xml` `<order value="9" />`; the
V10 sound pack ships with `order` 52 (the RB26 343). No source we use
says how the game orders packs or what happens when a car names a sound
of a pack that is mounted later. **Assumed** (fits the owner's tests):
`order` decides, and the sound must be mounted before the cars using it.

First fix (dropped): a car pack using an add-on sound got the sound's
order + 1 (53). S1b: one car (bcps) at 53 loads and the V10 is heard;
nine cars at 53 hang on a black loading screen. S1c: only xk599xx and
xkf40competizione at 53 hang the same way. These two are the only packs
with `x64/data/lang/*dlc.rpf` language archives; that they need an early
position is the owner's reading, not proven.

Now (owner, 2026-12-18): **car packs never change their `order`** (always
9). Instead GTAForge's installed copy of an add-on sound pack gets
`order` 8 (`vehicle_sound::SOUND_ORDER`, one below the car packs), at
install, for a ready `dlc.rpf` and for a pack inside an `.oiv`. Only the
number in `setup2.xml` changes; all other entries keep their bytes and
are stored without compression (the V10 ships its small files deflated,
the `.awc` stored; uncompressed entries are valid RPF7, A18). A pack that
already has 8 or less is installed as shipped. The mod's files in the
store never change. A pack with resources or nested archives is refused
(sound packs have none).

Is an earlier sound pack safe? It only adds its own names (`AUDIO_…`
files with its own `dlc_<name>` wave folder) and replaces nothing, and at
52 it was already before many packs. Not known: whether a sound pack
whose data refers to a later Rockstar DLC's audio would then break; the
V10 and RB26 show no such reference we can read (the `.rel` format is not
documented to us). Limit: a mod's own car pack with `order` 8 or less
(none on the owner's machine; all at 9) would still load before the
sound.

S1d (owner, 2026-12-18): sound pack reinstalled at 8, V10 on bcps,
xk599xx and xkf40competizione (car packs at 9) → first start
ERR_GEN_ZLIB_2 on "Entering Story Mode", second start the black
loading screen again. **The order is not the cause of the xk hang.** The
order rule stays (sound at 8, car packs untouched): it is harmless and
S1 (nine cars at 9, sound at 52, game closed) still fits it.

Checked offline after S1d (backups of every version of both xk packs):
- The pack that loads (no sound change) and the pack that hangs (V10,
  order 9) differ **only** in `vehicles.meta` (its data blocks and its
  TOC size fields); every other byte, the nested language archives
  included, is the same. So the rebuild for a sound change does not
  damage the language archives.
- Against the mod's own pack in the store: `americandlc.rpf` (which our
  reader cannot open) is copied byte for byte; the other language
  archives are rebuilt since the first install (stored without
  compression, `global.gxt2` text identical). That pack has always
  loaded, so this is not the cause either.
- The only change that makes the game hang is the sound name on these
  cars. Of the cars tried, the ones that hang or were in the nine-car
  hang and bcps (loads) differ in `FLAG_SPAWN_ON_TRAILER` (xk599xx,
  xkf40competizione, r820 and one of bmwm8 / jesko have it; bcps not).
  **Assumption, not proven:** a car with that flag can be created by the
  game while story mode loads, and doing that with this add-on sound
  hangs it. Owner test S1e in `docs/milestones/M6.md` (r820 alone: the
  flag, no language archives) separates the two ideas.

S1e (owner, 2026-12-18): the V10 on r820 alone hangs the same way. The
language archives are ruled out; the cause is **not proven, but a strong
sign**: every car that hung has `FLAG_SPAWN_ON_TRAILER`, bcps (loads)
has not.

Closed with a safety rule (owner, 2026-12-18; no more test rounds): a car
whose `vehicles.meta` entry has `FLAG_SPAWN_ON_TRAILER` (read from its
installed pack) cannot get an add-on sound. The Garage shows it greyed
with "Bu araca eklenti ses takmak şu an oyunun yüklenmesini takıyor;
ileride düzeltilecek."; the core refuses it too. Its own sound and
base-game sounds stay allowed. Possible fixes (release blockers, not
tried): drop the flag in GTAForge's copy when an add-on sound is put on
the car, or find what about the flag and the sound hangs the load.


Cars installed with their mod's own pack (A19, A35, A36: 13 of the
owner's 22) are not changed: that would mean rewriting the mod's pack
(GTAForge's installed copy, not the store). Possible later (only
`vehicles.meta` inside it changes, the rest as shipped), after S1b.

A116 update (2026-12-19): the stability test found Superman V2 as the
cause of the random failed starts (release blocker 1); every S1 test of
this item ran with Superman V2 installed, so the trailer-flag result is
doubtful. The block is off for one owner re-test
(`vehicle_sound::TRAILER_SOUND_BLOCK = false`): V10 on xk599xx,
xkf40competizione and r820, start the game twice. Both load → the block
and its code go, A116 closes (V). A hang → the constant goes back to
`true`.

A116 closed (owner game test, 2026-12-19, Superman V2 off): the V10 on
xk599xx, xkf40competizione and r820, game started 2 times in 2, the V10
sound clear on all three. One crash after 15 minutes of driving in the
first session (not while spawning; no Windows record); the owner does not
count it as GTAForge's. The trailer-flag block and its code are removed;
the S1 hangs were Superman V2's. The sound pack's load order (`order` 8)
stays. Status V.

## A117 — game shader files (`.fxc`) of a package · D (owner, 2026-12-18)

- A `.oiv` package that replaces the game's shader files (`default.fxc`
  and other `.fxc`, by game path through LML; original files untouched)
  shows a plain warning: the picture may break or the game may not start;
  the Garage removes it with one click.
- The tick box is **off by default**. Off: the shader files are still
  written to the package's LML folder but listed as switched off
  (`oivFilesOff`, as A113), so the Garage switches them on without a new
  install. A package with a file listed as `works` in
  `known-issues.json` (NVE) gets the box **on** by default.
- The Garage shows them as one group ("Ana görüntü dosyaları (shader)").
- **Loose `.fxc` files** (outside a `.oiv`) are not installed: their place
  (`win32_40_final`, `win32_40_lq_final`, `update` / `update2`) is not
  known without a sample (rule 5). Waits for a real archive.
- `<package><gameversion>enhanced</gameversion>` (OIV 2.2, seen in
  "Improved Seminole" 2.2) marks a package for GTA V Enhanced: shown,
  not installed. `gameconfig.xml` edit steps are left out (A32).

## A118 — the game's own engine sounds in the sound picker · D (owner, 2026-12-18)

- The game's own data files (`vehicles.meta` in `update.rpf` and the base
  archives) are encrypted; reading their `audioNameHash` is out of scope
  (rule 4). So the list is **not read from the game**.
- Source: the class headings of the FiveM docs vehicle model page (the same
  page `data/vanilla-vehicles.json` comes from), commit recorded in
  `data/vanilla-sounds.json`: 11 road classes (Compacts … Open Wheels,
  599 names), only names already in `vanilla-vehicles.json`.
- GTAForge already accepted a base-game car's **model name** as a sound
  name (A115, `is_vanilla_vehicle`). **Assumption:** each listed car's
  sound is reachable under its model name. Most base cars use their own
  name; a few may share another car's sound, which then still gives
  *a* game sound. Not checked in the game car by car.
- The picker shows "Eklenti sesler" first, then "Oyunun kendi sesleri —
  <class>". Cars that cannot get an add-on sound (A116) still get the
  game's own sounds.

A116 note (owner, 2026-12-18, after M6): with the V10 sound pack removed
in the Garage, the game still failed to start at random (one silent close
after story mode loaded, one ERR_GEN_ZLIB_2, then a normal start). So the
`FLAG_SPAWN_ON_TRAILER` result and the "xk cars" result above are **not
verified and doubtful**: they may be chance results of a random start
problem (release blocker 1). The block on add-on sounds for such cars
stays for now; it is reviewed once release blocker 1 is understood.
Windows' crash records show the silent closes (13:18, 13:20 during the S1
tests, and 16:04) as one fault: a .NET stack overflow (`clr.dll`,
0xc00000fd, same offset), not the game's streaming code.

## A119 — `.oiv` `dlclist.xml` steps of any form; unreadable language archives · D (owner, 2026-12-19)

1. A `dlclist.xml` step (`<text>` or `<xml>`, any child, `/` or `\` in
   `dlcpacks:`) is never done and never blocks the package (A39): the
   packs it names are registered through LML. Thor by JulioNIB writes
   `dlcpacks:\nibmods_nibthor\`; the reader knew only `/`, took the step
   for a data-file edit and refused the whole mod (regression of
   `6aa07c2`). Only steps that edit other data files block.
2. A car pack's `x64/data/lang/*.rpf` that does not open as OPEN RPF7
   (encrypted or broken in the mod; gfveh002 / gfveh003 on the test
   machine) is left out of GTAForge's merged packs, and the report says
   so (`lang_archive_left_out`). LML skipped it in the game anyway, so the
   result in the game is the same; GTAForge no longer copies a file it
   cannot read (rule 4). Packs already installed drop it at their next
   rebuild. Other unreadable `.rpf` files are still copied byte for byte
   (A27).

## A120 — LSPDFR manual-install archive: layout and new install targets · D (owner, 2026-12-19)

Sample: `lspdfr_049_9695_Manual_Install.zip` (LSPDFR 0.4.9 build 9695,
RAGE Plugin Hook inside; listed read-only, nothing run). The archive root
is the game root:
- root: `RAGEPluginHook.exe`, about 20 `.dll` (EasyHook, SlimDX,
  Mono.Cecil, Gwen, **`XInput1_4.dll`**, …), two `.png`, `RPH_Readme.txt`,
  `licenses/`; no `RagePluginHook.ini`, no SDK;
- `plugins/LSPD First Response.dll` (+ `.pdb`);
- `lspdfr/`: `lspdfr.ini`, `keys.ini`, `LSPDFR Configurator.exe`,
  `data/` (xml, `ai/*.ls`), `chars/`, `audio/scanner/` (about 1030 files,
  68 MB), `lspdfr_license.txt`.

Open for the owner (policy, CLAUDE.md "allowed targets"):
1. `plugins/` and `lspdfr/` are new folders GTAForge would write to (today:
   `mods/`, `lml/`, `scripts/`, root `.asi/.dll/.ini`). Proposal: add both
   to `policy.rs`, journal only, like `scripts/`.
2. Root `.exe` files (`RAGEPluginHook.exe`) and `lspdfr/*.exe`: GTAForge
   writes no `.exe` today. Proposal: allowed only inside a package the
   user dropped that is recognised as RPH / LSPDFR; never run by GTAForge.
3. `XInput1_4.dll` in the root: the notebook already has "an Enhanced
   `xinput1_4.dll` left in the game folder". The archive's copy may
   replace an existing file → explicit intent needed (rule). What RPH
   uses it for is not documented in the archive; not guessed.
4. Root `.png` / `.txt` files: proposal: `.png` next to the exe installed
   (RPH UI skin), readme and `licenses/` not installed.

**Decision (owner, 2026-12-19): yes.** Built in M6.5:
- `policy.rs`: `plugins/` and `lspdfr/` may be written (journal only).
  Below them an `.exe` only by its known name
  (`lspdfr/LSPDFR Configurator.exe`); in the root only
  `RAGEPluginHook.exe`, `cursor_32_2.png`, `DefaultSkin.png` by name
  (`RAGE_ROOT_FILES`). Any other `.exe` stays refused. GTAForge runs none
  of them.
- `handlers/rage.rs` recognises the package by `RAGEPluginHook.exe` or a
  `.dll` below `plugins/`; readme, `licenses/`, `.pdb`, screenshots and
  links are left out.
- `XInput1_4.dll` is its own part and goes in only on the user's word
  (question `rage_xinput`, no default), also where the game folder has
  none. An existing copy is asked about with the usual keep / replace
  question; replaced, it is backed up and put back on uninstall
  (`tests/rage_install.rs`). The report says so plainly.

**Owner test 1 (2026-12-19):** RPH 1.131 started on 3889; LSPDFR loaded
by hand (`LoadPlugin`, F4), the duty menu opened, then "Go On Duty"
froze the game on the loading screen (killed after 5 minutes). Local
findings: every one of the 1078 installed files equals the archive, but
LSPDFR's two **empty** folders (`lspdfr/data/custom`, `routes`) were not
made (empty folders were made only below `scripts/`; fixed: also below
`plugins/` and `lspdfr/`). The RPH log stops when the duty menu closes,
with no error; LSPDFR loads the callout plugins at that moment. No
Windows hang record. Cause not proven; next test: callout packs switched
off, LSPDFR reinstalled. Rule 10: if test 2 also fails, close with a safe
rule and a release-blockers entry. GTAForge does not change RPH's
"load at startup" setting (A125: never edits their files); the Garage
tells how to load LSPDFR by hand.

## A121 — RPH and LSPDFR licences and GTAForge's install · D (owner, 2026-12-19)

- `lspdfr/lspdfr_license.txt` (G17 Media, all rights reserved): personal,
  noncommercial use; "may not copy, modify, rent, sell, distribute or
  transfer any part"; no reverse engineering; telemetry consent.
- `RPH_Readme.txt`: no upload anywhere and no RPH in plugin releases
  without written permission; install = copy everything except SDK and
  Licenses into the game folder, start `RAGEPluginHook.exe`.
- Neither text speaks of a tool installing a copy the user downloaded.
  Reading (not legal advice): GTAForge copying the user's own archive into
  the user's game folder is the install the readme describes, done for
  the user; nothing is distributed, nothing is changed (no patching, no
  repacking, files byte for byte), nothing goes into the repo or the
  installer, GTAForge never downloads them (owner rule kept). "Not
  modify" also means: the compatibility patch (A42) is never offered for
  LSPDFR / RPH files. **Owner decides** whether this reading is enough or
  G17 / the RPH authors are asked first.

**Decision (owner, 2026-12-19): the reading is enough.** Installing the
user's own downloaded official archive unchanged is allowed. Permanent
rule for M7: a `.gfpack` never contains LSPDFR, RPH or any other file
whose licence forbids distribution; only its name, version and official
download link (`docs/milestones/M7.md`, `docs/release-blockers.md`
item 26). Yayın öncesi yazarlara sorulabilir (G17, RPH authors).

- **M7a (owner, 2026-12-21): a `.gfpack` holds no mod files at all**, only
  a list: per mod its name, version, archive name, sha256, install choices,
  car model names and download link. There is no licence allow-list for
  now. GTAForge never downloads from the links (same line as A125: site
  rules, waiting pages, robot checks); the user opens a link in the
  browser, downloads and drops the archive.

## A122 — RPH / LSPDFR plugins and callout packs: layouts · D (owner, 2026-12-19)

Samples (listed read-only):
- DefinitiveCallouts 1.1.1: `Grand Theft Auto V/` wrapper;
  `RAGENativeUI.dll` (root), `plugins/lspdfr/DefinitiveCallouts.dll`
  (+ `.ini`, `.pdb`, `DefinitiveCallouts/Internal/*.ini`). Its readme also
  names a `RAGENativeUI.xml` that the archive does not contain.
- County Callouts 1.0.0: mod-named wrapper; `RAGENativeUI.dll` (root),
  `plugins/LSPDFR/CountyCalls.dll`, `dlGlobal.dll`, `DModding/` (ini,
  xml), `lspdfr/audio/scanner/CC/` (4 files), `screens/` (jpg).
- Case differs (`plugins/lspdfr` vs `plugins/LSPDFR`): targets matched
  case-insensitively, the existing folder's spelling kept.
- `RAGENativeUI.dll` comes with both packs in different sizes: a shared
  library (M3 rule: newest copy, counted per mod). How its version is read
  (assembly version, as for LemonUI) is to be checked on the files.
- Detection proposal: a `.dll` under `plugins/` that references
  `RagePluginHook` → RPH plugin; under `plugins/lspdfr/` that references
  `LSPD First Response` → LSPDFR plugin; read with our PE/.NET reader
  (M3). Not verified on the files yet.

**Decision (owner, 2026-12-19): yes.** Built: detection by place, not by
references (a `.dll` below `plugins/` → plugin; below `plugins/lspdfr/` →
needs LSPDFR too). The package's folder is the anchor's parent, so both
wrappers work. `RAGENativeUI.dll` is a shared library (newest assembly
version, kept while a mod uses it). The report lists RPH / LSPDFR as
needs ("in this batch" when the batch brings them). Checked on the four
sample archives: nothing left unclaimed.

## A123 — ELS 1.05 layout · D (owner, 2026-12-19)

`INSTALLATION FILES/Grand Theft Auto V/`: `ELS.asi`, `AdvancedHookV.dll`,
`ELS.ini`, `ELS/pack_default/POLICE.xml` (+ `@ INFO.txt`, `@ UNUSED/`).
ELS's own notes: one VCF container folder is active (chosen in
`ELS.ini`); each VCF is named after a vehicle model. No licence text in
the archive. ELS is an `.asi` (needs the ASI loader, as today). Open: ELS
as a dependency (Dependencies card) or as a mod; how an ELS car's VCF is
placed (`ELS/pack_default/<model>.xml`) waits for the owner's sample car.
Whether `ELS.ini` names the active pack in a way GTAForge may change is
not decided (owner).

**Decision (owner, 2026-12-19):** ELS is recognised on the Dependencies
screen (detect `ELS.asi`, official page, never downloaded) and the
dropped archive installs through the journal like a script mod. Found
while checking the archive: `ELS.asi` imports `AdvancedHookV.dll`, which
was left out; now a native DLL that an `.asi` imports and that sits next
to it goes with it (`handlers/script.rs`). **Open:** whether ELS 1.05's
`AdvancedHookV.dll` works on 3889 is not known (the separate fix on the
site is for 3258–3521); the game test will show it.

## A124 — BattlEye warning for RPH / LSPDFR · D (owner, 2026-12-19)

The LSPDFR page (owner) says the BattlEye launcher must be off. The
archive texts do not mention BattlEye. How the game's BattlEye state can
be read on the test machine (Steam launch option, Rockstar launcher
setting, a file) is not known to us; not guessed. Proposal: a plain note
in the report (and on the Dependencies card) when RPH / LSPDFR is in the
batch or installed: "LSPDFR çalışması için BattlEye kapalı olmalı (LSPDFR
sayfası)". A Doctor check only if the owner shows where the setting lives
and one test confirms it.

**Decision (owner, 2026-12-19): plain note only, no Doctor check.** In the
report of every RPH / LSPDFR part and on the RPH and LSPDFR Dependencies
cards.

## A125 — what GTAForge never does for M6.5 · D (owner, 2026-12-19)

RPH and LSPDFR are never downloaded by GTAForge: detected, the user is
sent to the official page. A dropped official archive may be installed
through the journal (A121 decided). GTAForge never starts
`RAGEPluginHook.exe` or `LSPDFR Configurator.exe`, never edits their
files, never touches GTA Online.

## A126 — LSPDFR and JulioNIB's mods do not work together · V (owner tests, 2026-12-20)

Owner tests on Legacy 3889, RPH 1.131, LSPDFR 0.4.9695:

| Test | Callout packs | Thor / NIBSHDotNet | Empty LSPDFR folders | Result |
|---|---|---|---|---|
| 1 | on | on | missing | froze on "Go On Duty" |
| 2 | off | on | missing | froze |
| 3 | off | off | made (LSPDFR reinstalled) | passed: character screen opened |
| 4 | on | on | made | froze |

So JulioNIB's mods (NIBSHDotNet) and LSPDFR on together freeze the game
when going on duty; the callout packs and the folders are not the cause.
Why (two .NET hosts in one game process) is not researched. Safe rule
(rule 10, closed after the tests): a plain warning, nothing blocked:
- the report says it when a batch brings LSPDFR while NIBSHDotNet is in
  the game, or brings a JulioNIB mod while LSPDFR is in the game
  (`script_needs`, state `conflict`);
- the Garage says it while both are switched on;
- the known-issues notes of Thor and Superman V2 say it.
Text: "LSPDFR ile JulioNIB modları (Thor, Superman vb.) birlikte
çalışmıyor: göreve çıkarken oyun donuyor. LSPDFR oynayacaksan JulioNIB
modlarını Garaj'dan geçici olarak kapat."

Also from the tests: RAGE Plugin Hook loads LSPDFR on every start once
it is ticked in its settings window (Plugins tab, "Load these plugins on
startup", Save and launch); with RPH in full screen, Alt+Tab can make the
game stop responding (Windowed Borderless avoids it). Both are in the
Garage text. Release blocker 27.

## A127 — ELS cars: VCF files to `ELS/pack_default/` · D (owner, 2026-12-20)

Sample: SFPD Pack by Scorpionfam (lcpdfr, hybrid add-on; listed
read-only). One `DLC/sfpd/dlc.rpf` (four cars) and four loose VCFs
`ELS/<model>.xml` (root `<vcfroot>`, named after the models
`sfpd20fpiu`, `sfpd23chgr`, `sfpd23chgr2`, `sfpd23chgrun`). The readme
says: dlcpack as usual, VCFs into `ELS/pack_default`, and the 32 Siren
Setting Limit Adjuster (SSLA) is needed or "some lights" do not work.

Built (owner's decision): `ELS/` is a place GTAForge may write (journal
only, `policy::RAGE_DIRS`, no `.exe`). Any `.xml` whose text has
`<vcfroot` in an archive without `ELS.asi` is one part to
`ELS/pack_default/<file name>`, needing ELS; removed with the mod, ELS's
own files there untouched (`tests/rage_install.rs`). The car goes into
our merged pack as always. Which pack ELS uses comes from `ELS.ini`;
GTAForge assumes the default `pack_default` (the readme's place) and
does not edit `ELS.ini`.

**Open:** SSLA is not known to GTAForge (no Dependencies entry; not
guessed). The report says in general that a tool the car's readme asks
for must be installed separately. Whether the lights work without it on
3889 is for the owner's game test.

**Owner game test (2026-12-20):** the SFPD car spawns with its model and
livery; ELS loads all five VCFs ("ALL CLEAR") and the keys click, but no
light comes on. AdvancedHookV 0.1 logs only "Service requested from ELS"
(no further line). Likely AdvancedHookV not fitting 3889 (A123); SSLA
missing (this note) may add to it; neither proven. Rule 10, no new test
loop: closed with a safe rule. ELS stays installable and ELS cars install;
a known-issues entry on `ELS.asi` (partial) and a warning on the ELS
Dependencies card and in the VCF part's report say plainly that ELS does
not light the lamps on 3889; police cars without ELS use the game's own
sirens and lights. Release blocker 28.

## A128 — RAGE Plugin Hook: game hangs with text boxes and LSPDFR's police computer · V (owner test, 2026-12-20)

With RPH running, typing a model name into Menyoo's "Input Model" box hung
the game (it worked without RPH), and LSPDFR's police computer (Q) hung
and then closed it. Windows recorded only "stopped responding" hangs of
GTA5.exe (no faulting module); RPH, ELS and SHV logs end with no error.
Both open a text-input / overlay screen while RPH hooks the game's input;
a shared cause in RPH's input handling is likely, not proven. Not from
GTAForge (files byte for byte the official ones, nothing run). Safe rule:
plain tips in the Garage's LSPDFR text (use Menyoo favourites; Q may
freeze the game), with the earlier Alt+Tab tip. Release blocker 28.

**A123 / A127 follow-up (owner, 2026-12-20):** ELS V2 (Beta), lcpdfr file
56001, goes into the Gap round. Its page (search result, not read in full)
says it is written from scratch for Legacy and needs Script Hook V,
ScriptHookVDotNet 3 and the old `ELS.asi` removed. If it does not use
AdvancedHookV it may light the lamps on 3889. Whether it runs older ELS
cars' VCFs is the owner's reading, to be checked on its archive; one game
test once the sample arrives.

## A129 — File names like `AUX.png` are accepted · D (2026-12-20)

ELS V2's archive has `ELSV2/controllers/Generic/{ON,OFF}/AUX.png`; the
intake refused the whole archive as an unsafe name (Windows device name).
On the test machine (Windows 11) such a file is created and read like any
other. Rule now: a device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`,
`LPT1-9`) is accepted only as the last part of a path and only with an
extension; the bare name, or one used as a folder, stays refused (also the
zip crate's own check is overruled for exactly these). Where an older
Windows still maps such a name to the device, the journal's sha256 check
fails and the install is rolled back.

## A130 — ELS V2 (Beta) next to ELS · D (owner, 2026-12-20)

Sample (lcpdfr file 56001, 0.8.1 Hotfix) read locally: `ELSV2.asi` imports
only Script Hook V (no AdvancedHookV); `scripts/ELSV2.dll` targets
ScriptHookVDotNet 3 (guide: 3.6 or newer) with LemonUI; `ELSV2/` holds the
ini, siren controller images and `vehicles/<model>.xml`. Its guide says
legacy ELS VCFs are read unchanged from `ELSV2/vehicles` and that
`ELS.asi` must not be present. GTAForge: the archive installs as a script
mod with its data folder (A34); ELS cars' VCFs go to both
`ELS/pack_default/` and `ELSV2/vehicles/` (each reads only its own
folder); an ELS car's need for ELS is met by ELS V2; ELS V2 with the old
ELS shows "turn the old ELS off in the Garage" (owner: never deleted).
ELS cars installed before this get the second copy when their archive is
installed again (the copies belong to the car, so they leave with it).
Empty `ELSV2/vehicles` is removed on uninstall; an empty `ELSV2/` in the
game root may stay (the journal never removes a root folder). One game
test pending.

## A131 — Lua script mods · D (owner, 2026-12-20)

Sample `Agu_Parkour_MOD` (three `.lua` files, 2015, no readme); its page
says "LUA Plugin required, save the files in the addins folder", tagged
Gtalua. The `addins` folder and the script style (`init`/`tick`/`unload`,
`get_key_pressed`) fit "LUA Plugin for Script Hook V" (10.1 still on
gta5-mods) and its 2023 fork "Lua Plugin (Reloaded)" by JM36; no build
newer than 2023 and no word on 3889 was found. Closed by local check: the
report says plainly that such mods need an old Lua loader and are not
recommended on 3889; GTAForge does not install them. Owner, 2026-12-21: closed as "not
recommended" without a game test (the loader is not on the test machine
and has no word on 3889).

## A132 — A folder a script's code reads goes whole · V (owner test, 2026-12-20)

GTAO Diamond Casino in SP 3.2 stopped the game: Script Hook V could not
create a texture below `scripts/HKHModHelper/textures/`. Local check: the
file was never installed. GTAForge took only files a script's code names
(or a folder named like the script), so `HKHModHelper/` (read by
`HKHModHelperNew.dll`) and most of `DiamondCasino/` (read by
`GTAO_DiamondCasino.dll`) were left out: 404 of 414 files. Now a folder
next to the script whose path below `scripts/` appears in the code goes
whole, pictures included. Earlier suspect (iFruitAddon2 3.1.1 kept in
place of the mod's 2.1.1) not seen: all 51 + 13 scripts of the mod started.
Also: a mod dropped again while installed is no conflict with its own
installed copy (no renames offered); an ELS car's file going to both ELS
folders counts once on the done screen.

## A133 — Diamond Casino off by default; ELS V2 lights closed; key clash · V (owner tests, 2026-12-20)

GTAO Diamond Casino in SP 3.2 with all 414 files (A132) hung the start on
a black "Entering Online" screen; the last log line opened the
multiplayer map archives. With only Casino off (ELS V2, SFPD on) the game
loaded. Known issue (sha256 of `GTAO_DiamondCasino.dll`): "3889'da
önerilmez", unticked by default. The mod also throws in its own podium
menu (a null text), its bug.

ELS V2 0.8.1 with SFPD Pack: all 5 VCFs load, the stages and the siren
follow the keys, G works; J changes only the panel, no lamp; the editor
shows patterns 0. The SFPD VCFs mark extras 1-10 as not ELS-controlled
and their readme asks for SSLA (not installed). Second ELS test without
lights (after ELS 1.05): closed by rule 10, known issue (partial) on
`ELSV2.asi`, release blocker 28.

ELS V2's editor (`ELSV2/ELSV2.ini` `Editor =`) and Map Editor
(`scripts/MapEditor.xml` `<ActivationKey>`) both use F7. When both are in
the game or the batch and the keys match, the report says so and names
both settings (`conflict:key-elsv2-mapeditor`).

Uninstall text: a mod with its own scripts and a library other mods use
said "only the record is removed"; it now says its own files go and names
the libraries that stay.

## A134 — A folder a source script names goes whole · V (local check, 2026-12-20)

Gap round sample WebWheelV 1.2 (`.cs` source script) builds its icon
folder from parts: `Path.Combine(<game>, "scripts", "WebWheelVIcons")`. A
folder next to a source script whose name is a whole string literal of
its code now goes whole below `scripts/` (A132 needed the full path).

## A135 — An OIV package's ReShade presets; "partly installed" in the Garage · D (owner, 2026-12-20)

GTA 5 Redux v1.21 (local check of the owner's install): the package
(3.3 GB, not 30 GB) went in but for 48 steps (27 sound files, 16 files of
the same name in two archives, 5 on purpose); timecycle, visualsettings
and weather files are in. Its 14 ReShade presets were copied to the game
folder, but ReShade kept its own empty `ReShadePreset.ini`: Redux's look
was never on.

Now a package's presets (`.ini` files for the game folder that read as
ReShade presets) are offered in the report, default the one whose name
has "original", else the first; the choice sets `[GENERAL] PresetPath` in
`ReShade.ini` through the journal (the preset files themselves are not
changed) and the old value comes back when the mod goes. The Garage
lists the presets of an installed package and switches them without a
re-install (also for packages installed before this). The Garage shows a
package that left steps out as "partly installed", grouped (sound, same
name, other, on purpose), with the list in the details; it is read again
from the stored copy.

## A136 — Game files a mod's instructions name, replaced by name · O (owner, 2026-12-20; game test open)

Gap round samples: Faster Player Movement (`move_p_m_zero.ycd`,
`move_action@generic@core.ycd` into `x64c.rpf/anim/ingame/clip_move@.rpf`,
three alternative sets and a `BACKUP` folder) and MEZKUI Surf (four
`www_*.gfx` / `.ytd` into `update.rpf/.../scaleform_web.rpf`). Both
readmes name the files and the archive.

Rule: a loose `.ycd` or `.gfx` (and a `.ytd` with the stem of such a
`.gfx`) whose name the mod's text files mention, in a mod whose text
names an `.rpf`, is a name-only LML replacement (`replace` category
`game`). Folders named like "backup" / "original" are the game's own
files, left out. Several folders with the same names are alternative
sets: the user picks one. `__MACOSX/` metadata is an extra, never
installed.

Not proven: LML's log on the test machine shows name replacements of
`.ytd`, `.ydr`, `.yft`, `.ymt` only, never `.ycd` or `.gfx`. Whether
LML replaces those, and whether a name new to the game (MEZKUI's own
`www_mezkui_com` page) is added at all, is the game test; the report says
so. Same-name files of different archives (Redux's 16) stay out: LML
matches by name, so which one is meant cannot be told.

## A137 — Updates of an installed mod's files; a renamed data folder · D (owner, 2026-12-20)

GTA Online Offline Mod 3.0 is only a newer `GTA Offline-Online Mod.dll`
("download 1.0 first"); iFruit Jailbreak ships `iFruitAddon2.dll` 4.0 over
the installed 3.1.1 (owner: allowed, with the old one backed up). Local
check: the only installed mod using iFruitAddon2 is Enable All Interiors,
built against 2.1; whether it runs with 4.0 is part of the game test.

Rule: a dropped script file whose target an installed mod owns is an
update of it when both are builds of the same .NET assembly, the new one
not older and not the same file. It goes in like a file the user chose
to replace (backed up, put back when the update goes); the report says
which mod it updates. An older build or another assembly stays refused
("taken by an installed mod"). The older mod cannot be removed while the
update holds a backup of its file (`E_MOD_UPDATED_BY`), unless both go
together.

The Offline Mod's DLL reads `scripts\GTA Offline-Online Mod Assets\…`
(string literals: `Inventory\PlayerInventory.xml`,
`Weapons\CurrentLoadout.xml`, `Save Data\`, `MissionStuff`,
`TrevorMissions_RonCall.wav`, `Style Save Data`); the archive ships the
folder as `GTA Online Offline Assets`. When at least two files the code
names by full path map one archive folder onto one folder below
`scripts/`, the rest of that folder follows, keeping its layout.

UI notes of the same round (owner, 2026-12-20): a key two mods share is
its own warning box, not a script need, and is said in the report only
when the batch brings one of the two mods (else the Garage). A picture in
a folder named like "icon" is never a mod's cover (WebWheelV); with no
other picture the card shows the silhouette. Ped details say the game
cannot see money and properties while you play an add-on ped; switch
with the character wheel and back.

## A138 — Animation (`.ycd`) replacements are not installed · D (owner, 2026-12-20; rule 10)

A136 replaced loose `.ycd` files by name through LML. Owner game test
(Legacy 3889): with Faster Player Movement installed, far textures stayed
low-detail, the pause map never loaded, no car could be spawned, Franklin
froze getting into his car and cars had no collision. LML's logs showed no
error: both `.ycd` files were accepted. With only Faster Movement
disabled, everything worked again (MEZKUI's `.gfx` / `.ytd` stayed
installed, so they are not the cause). The mod's own `BACKUP/` copy of
`move_action@generic@core.ycd` is 307 KB; its replacement is 22 KB: a
dictionary every ped uses loses most of its clips.

Decision: a mod whose instructions name `.ycd` game files is refused as a
whole (`replace_animation_refused`), without the set question.
`data/known-issues.json` lists the file (sha256), so an installed or
disabled copy is marked "risky on this build" in the Garage. Note for
later (not built): warn when a replacement is far smaller than the
original the mod ships in its backup folder. Release blocker 30.

## A139 — ReShade graphics mods with no preset look like they do nothing · V (owner, 2026-12-20)

GTA 5 Redux was installed weeks earlier; its ReShade preset file
(`ReShadePreset.ini`) stayed empty, so ReShade ran with no effects. For
weeks distant areas looked pixelated and rain hid the road. With the
"Redux Original" preset chosen (A135), both were gone and the look was
right. Rule: a graphics mod that ships ReShade presets is asked for one
at install (default: the one named "original", else the first), it can be
changed in the Garage, and ReShade's earlier preset comes back when the
mod goes.

## A140 — Updates shown in the report and the Garage; the same file is "already installed" · D (owner test 2, 2026-12-20)

Owner test 2 (GTA Online Offline Mod 1.0, then its 3.0 update, then iFruit
Jailbreak). The journal shows the update worked as A137 says: 3.0's install
backed up 1.0's DLL and put 3.0's in; disabling 3.0 put 1.0's back;
disabling 1.0 then removed it. But the user saw none of it: the "updates an
installed mod" note was only under "why", the Garage showed 3.0 as an
unrelated mod, and the remove dialog of 1.0 did not say that 3.0 had to go
first.

Now: the note is also an information line of the report; the Garage card
of an update says which mod it updates; the remove dialog of a mod another
mod updated says to remove the update first (removing it alone stays
refused, `E_MOD_UPDATED_BY`).

iFruit Jailbreak's archive holds the very same `iFruitAddon2.dll` and
`iFruit Jailbreak.dll` (same sha256) that GTA Online Offline Mod brought. A
dropped file whose bytes equal the installed file another mod wrote is no
clash: when all of a part's files are like that, the part is "already
installed (came with …)", shown as information, not as an error. If only
some are, the part is refused as before (the rest would need that mod's
file).

## A141 — A patch mount added to `extratitleupdatedata.meta` is left out, with the files only it loads · V (owner test, 2026-12-20)

Updated DLC Vehicle Spawn Colors 3.0 (`.oiv`) puts 35 `carvariations.meta`
files (the colours DLC cars spawn with) into
`update.rpf/dlc_patch/<pack>/common/data/` and adds one patch mount
(`dlc_mp2026_01:/` → `update:/dlc_patch/mp2026_01/`) to
`common/data/extratitleupdatedata.meta`. All 35 packs are in the game on the
test machine. `update.rpf` is encrypted (rule 4): the original file cannot
be read, so the mount cannot be merged in.

Rule: an `<xml>` step that only adds `SExtraTitleUpdateMount` items to that
file is left out and does not block the package. Files the package puts
below such a mount path are left out with it, since the game would not
read them. The other files go in by LML game path
(`update:/dlc_patch/<pack>/common/data/carvariations.meta`), like Redux's
`update:/dlc_patch/mpluxe/common/data/handling.meta`, which LML's log
accepted on the test machine. Any other edit of the file still blocks the
package. The Garage lists both left-out items as "on purpose".

Not proven: whether the game reads these 34 files through the existing
patch mounts (colours of a DLC car vary after a few spawns). The owner's
next game test checks it; mp2026_01 cars are expected to keep their old
colours.

## A142 — A new in-game web page cannot be added; the mod's own site is left out · D (owner, 2026-12-20; rule 10)

Owner game test (MEZKUI Surf): the replaced `www_eyefind_info.gfx/.ytd`
works (the Eyefind list shows the mod's site with its picture), but the
mod's own page `www_mezkui_com.gfx/.ytd`, a name the game does not have,
stays blank. LML's log treats both pages the same ("registered", "possible
streaming replacement"), so the log cannot tell whether a new name is
added; the blank page shows it is not. No proven way to add a new
scaleform web page is known (a DLC pack route would be a guess, rule 5).

Rule: when a mod's named game files include `www_eyefind_info.gfx`, its
other `www_*` pages are new sites: left out, and the report says the site
will not open and the mod works in part. The surf script itself
(`MezkuiSurf.dll`) names the site only for buying boards and a beach GPS
point; renting on foot, home storage and carrying boards on a car do not
need it. Release blocker 31.

Also from this test: Updated Spawn Colors works in the game (a DLC car
spawned in five different colours), so A141's route is confirmed.

## A143 — Simmy Motels Redux 2.1 does not load on Legacy SHVDN 3.7.0 · D (owner, 2026-12-20; rule 10)

The script's assembly says API 3.6, so the API-version check called it
compatible. In the game the constructor throws MissingMethodException for
`GTA.FeedPost GTA.UI.Notification.PostTicker(string, bool, bool)`; the
installed SHVDN has `FeedPost` but not this overload (it came with the
Enhanced-era builds). Closed as a known issue (sha256 plus size, unticked by
default), release blockers 32. Gap noted, not built: checking each member
reference of a script against the installed SHVDN API would catch this
before install. Version 2.0 of the mod was not tested (no archive).

The game's ReShade is 6.8.0; its log cannot tell the full add-on build from
the standard one, so GGX waits (owner, 2026-12-20).

Checked again (2026-12-21): the file name and size do not tell the builds
apart, and the binary holds the texts of both cases. What does tell them
apart: ReShade's in-game Add-ons tab says whether this build has limited or
full add-on support, and with an `.addon` file present a limited build logs
that it skipped it. GGX waits for that check.

## A144 — A story character's look by name: closed by rule 10 · D (owner, 2026-12-21)

Archive entries whose folder ends in a space or dot (`v2/1 teddy /`) were
refused; they are now stored as Windows itself would name them (trailing
spaces and dots dropped, then the usual strict check), for every archive
kind.

A mod whose name, paths or readme name Michael, Franklin or Trevor
(`player_zero/one/two`) and brings loose ped component files is a
replacement by name through LML. Only textures, one per folder, are
installed; each folder is a look and the user picks one (label: the folder
name without its number). The report warns that another character may use
a texture of the same name: the game's ped archives are encrypted, so it is
not known locally (rule 4, rule 5). Franklin's New Face V2 brings
`head_diff_000_a/b/c/d_bla.ytd`, one per folder: each look replaces a
different texture variation of the same head, so which one shows depends on
the variation Franklin wears; the game test answers it. A mod with models
(`.ydd`) or several parts per folder (Ryder over Franklin: head, hair,
beard, clothes, hats with names every ped uses) is refused with a plain
reason.

Game test 1 (owner, 2026-12-21): no change. LML's vfs log registered the
texture as a replacement for the bare name `head_diff_000_a_bla.ytd` and
no game file was replaced by it. Assumption for test 2 (community
knowledge, not proven locally because the ped archives are encrypted): a
streamed ped's files are known to the game as `<ped>^<file>`
(`player_one^head_diff_000_a_bla`). The target is now that name. If test 2
shows no change either, the feature is closed by rule 10. Test 2 (owner,
2026-12-21): no change on texture variations 0-9, no NPC changed. Closed:
every story-character part is refused with a plain reason, release
blockers 33. The archive name fix stays. While a part
waits for an answer the summary bar says so instead of "nothing to
install".

## Waiting tests (owner, 2026-12-21)

iFruitAddon2 4.0 with Enable All Interiors: not needed now (EAI works with
3.1.1; 4.0 comes only with Offline Mod 3.0 or Jailbreak, both off). Check
it when Offline Mod is switched on again.

## A145 — RAGECOOP-V client (M7c), status V (C1, 2026-12-21)

- Official client 1.5 (`RageCoop.Client.dll` 1.5.4.7): its own installer
  copies the whole `RageCoop` folder to `scripts/RageCoop/`, requires
  ScriptHookVDotNet 3.6.0 or newer and brings LemonUI.SHVDN3 (strings in
  `RageCoop.Client.Installer.exe`). GTAForge installs the folder the same
  way, without the installer, `.pdb` and `.xml` files; LemonUI is reported
  as needed. The installer's Menyoo menu-key check is not repeated.
- No local evidence that it runs on build 3889 (the DLL names no build);
  the owner's C1 test decides. Status stays O until then.
- RageCoop+ (client 1.0.x): its installer downloads the real files over
  plain http from a third-party server and the archive carries its own
  ScriptHookVDotNet; refused (`ragecoop_plus_refused`).
- The server is never installed or run by GTAForge; the client shows a
  plain guide (Radmin VPN, host's Radmin IP). A .NET 6 runtime hint comes
  from user reports on the mod page, not from a test.
- Owner C1 test (2026-12-21): the client loads but its main script stops
  at the first tick with `MissingMethodException`: it calls the internal
  `SHVDN.NativeMemory.FindPattern(string, string)`, which the installed
  ScriptHookVDotNet nightly (3.7.0.x) no longer has (it has
  `FindPatternBmh` / `FindPatternNaive`). RageCoop+ clients call the same
  method; that archive ships its own older ScriptHookVDotNet for this
  reason. So RAGECOOP-V 1.5.4 does not run with current SHVDN nightlies.
  Its menu key (`MenuKey` in `scripts/RageCoop/Data/RageCoop.Client.Settings.xml`,
  default F9) also equals Menyoo's Spooner hotkey (F9).
- Compatibility patch, second kind (`member_patch`, owner decision
  2026-12-21): the installed copy's two calls are pointed at
  `SHVDN.MemScanner.FindPatternNaive` and `SHVDN.MemDataMarshal.ReadFloat`
  (signatures equal, read by reflection from 3.7.0.211; with the patch every
  ScriptHookVDotNet call of RageCoop.Client.dll resolves). Offered only when
  the game's core has the new places and no `FindPattern`; asked at install,
  default No. RageCoop.Core.dll calls none of them. Behaviour of
  `FindPatternNaive` against the old `FindPattern` (both a plain scan of
  the game module by name) is not proven; C1 decides. Licence: the RAGECOOP
  documentation says MIT, which allows changes; the copy is made on the
  user's machine and never redistributed.
- Same method for Simmy Motels (release-blockers 32,
  `Notification.PostTicker`): possible only if that method moved under the
  same signature; not checked yet.
- **Verified (owner C1, 2026-12-21):** RAGECOOP-V 1.5.4.7 with the
  compatibility patch (FindPattern → MemScanner.FindPatternNaive,
  ReadFloat → MemDataMarshal.ReadFloat) runs on Legacy 3889 with
  ScriptHookVDotNet 3.7.0.211: menu, connection to a local server and to a
  public server, chat, 15 minutes without a crash. Known issue entry with
  `patchFixes`. **Owner decision 2026-12-22:** with no answer the patch is
  now on for files whose hash is a known issue with `patchFixes` (fix seen
  in the game); every other file keeps the default No. The user can still
  say No. Two-player test pending.

## A146 — Ready add-on ped packs (`dlc.rpf` with `peds.meta`), status V (2026-12-22)

- Facts from one released pack (read locally, 2026-12-22): `content.xml`
  lists `common/data/peds.meta` as `PED_METADATA_FILE` and one archive as
  `PEDSTREAM_FILE`; the archive holds `<model>.yft/.ydd/.ytd/.ymt`. The
  author's ReadMe says to add the pack to `dlclist.xml` and to spawn the
  model by name in a trainer.
- `peds.meta` is listed through the device `dlc_<name>CRC:` while
  `setup2.xml` names `dlc_<name>`. Taken as the pack's own second device,
  not as a reference to another pack (A35).
- `peds.meta` also named a ped with no model in the pack. Only names whose
  `.yft` is in the pack are shown as spawn names.
- Assumption: LML loads such a pack unchanged from its own folder, as it
  does for ped packs GTAForge builds (A105, same file types). **Verified in
  the game** (owner, 3889, 2026-12-22): recognised as an add-on ped,
  installed, and spawned by name in Menyoo; model and textures fine.

## A147 — Store of a game folder · O (2026-12-22)

- A folder below `steamapps\common` is shown as Steam, one with a `.egstore`
  folder as Epic. The second is common knowledge about the Epic launcher, not
  seen by us on a GTA V install yet. It only chooses the store name shown.
- The Rockstar value name `InstallFolderEpic` is likely, not seen. Every
  `InstallFolder*` value is read, so nothing depends on it.

## A148 — LML does not load a folder without `install.xml` · O (2026-12-22)

LML's documentation and our tests know a mod folder only through its
`install.xml` (`docs/rpf-options.md`). The "Oyun açılmıyor" helper turns car packs off by taking away
that one file, and Doctor reports a gameconfig without it as not loaded. If a
version of LML loads such folders after all, the helper's car step does
nothing and the LML step still catches the fault. Not tested in the game on
its own.
