# M5b — audio, data files, OIV replace steps

Status: **R7–R10 done 2026-12-08 (A66–A68); B2, B3, B5, B6 built, owner test next.** Owner answers: A59–A65. Builds on M5a (one LML folder
per replacement, winner by GTAForge's load order, A58). Labels as in
`M5.md`: **(verified)**, **(not verified)**, **(inference)**, **(test)**.

## 1. Scope proposal

| Part | What the mod ships | Proposed route | State of knowledge |
|---|---|---|---|
| B1 Sound replace | whole archives `x64/audio/sfx/<NAME>.rpf` (RealismSoundPack: "Mods → x64 → audio → sfx") | `<FileReplacement>` with `<GamePath>audio:/sfx/<NAME>.rpf</GamePath>` in our replace folder; the `.rpf` is copied **unchanged** | LML `audio:/` form **(not verified)**; the mod's `.rpf` may be NG-encrypted (made with OpenIV): we never decrypt it (rule 4), only pass it through **(inference)** |
| B2 Whole data files | `handling.meta`, `vehicles.meta`, `carcols.meta`, `carvariations.meta`, `weapons.meta`, `pedpersonality.ymt`… with game names | `<GamePath>update:/common/data/<file></GamePath>` (the R4 form, **verified** for `handling.meta`) | Other files' game paths **(not verified)**; some live in patchday packs, where a base path would have no effect **(inference)** |
| B3 Build warning | a whole data file is always "maybe made for another build" (A53) | warning on the card and in the report; re-check list after a game update (Doctor) | GTAForge cannot read the game's own copy (encrypted), so it cannot compare entries **(inference)** |
| B4 Entry-level changes | mods that change a few handling / weapon entries | LML's entry-level meta change (`VehiclesMetaChange` example) | **(not verified)**, syntax only from a wiki excerpt; needs an R test before any code |
| B5 OIV replace steps | `.oiv` whose `assembly.xml` replaces files inside game archives | each "replace file at archive path" step → a `<FileReplacement>` by path; anything else (XML edits, adds to archives we do not own) refused with a message | `assembly.xml` read already exists for map packs (A39); full OIV stays M6 |
| B6 Conflicts | two mods, same audio archive or data file | same as M5a: one winner, card lines, "Çakışmalar" filter; **no merging** of data files | **(inference)**: merging two `handling.meta` needs entry-level knowledge (B4) |

Not in M5b: graphics (M5c), map / level files (M5d), add-on sounds and
radio packs (M6).

## 2. Proposed owner tests before code (like R1–R4)

| Test | What | Pass |
|---|---|---|
| R7 | RealismSoundPack's `.rpf` files by hand in an LML folder, `audio:/sfx/<NAME>.rpf` | new gun sounds in game; LML log registers each archive |
| R8 | a second data file besides `handling.meta` (e.g. `carcols.meta` or `weapons.meta`) by `update:/common/data/…` | change visible; newer DLC items still work |
| R9 | one entry-level change (one car's top speed) in LML's entry-level form | that car changes, all other cars and newer DLC cars unchanged |
| R10 | one small `.oiv` with only replace steps, done by hand as `<FileReplacement>`s | same result as the OIV's own install |

Claude prepares the folders and `mods.xml` order by hand as in R1–R4,
with a backup, and removes them afterwards.

## 3. Open questions for the owner

1. **Scope:** B1–B6 as above, or split (B1 + B2 + B3 first, B4 + B5
   later)? Proposal: B1, B2, B3, B6 in M5b; B4 and B5 only if R9 / R10
   pass.
2. **Encrypted mod archives (B1):** copy a sound mod's `.rpf` unchanged
   without reading it (GTAForge then knows only the archive's name, not
   what is inside)? Proposal: yes; never decrypt (rule 4).
3. **Sound archive names:** to recognise `<NAME>.rpf` as a game audio
   archive GTAForge needs a list of the game's `sfx` archive names (names
   only, like A51). Proposal: a list from a public reference, recorded in
   `docs/licenses.md`; unknown names stay "unrecognised" and can be mapped
   by hand.
4. **Data files in patchday packs (B2):** a mod made for a file whose
   newest copy is in a patchday pack would have no effect at the
   `update:/` path. Proposal: support only files whose path the mod page or
   an R test confirms; others with a clear "not supported yet" note.
5. **Build warning wording and place (B3):** on the card and in the
   report, plus a Doctor list after a game update? Proposal: yes.
6. **No merging (B6):** two handling mods → the user picks one (like
   M5a), never a merged file? Proposal: yes.
7. **Test mods:** RealismSoundPack 3.0 (102 MB) for R7; the handling mod
   from R3/R4 for B2; Claude picks a small `carcols` / `weapons.meta` mod
   and a small replace-only `.oiv`, still online, for R8 / R10. OK?
8. **Order:** R7–R10 first, then code, as with M5a? Proposal: yes.

## 4. Owner tests R7–R10 (2026-12-08)

Claude prepared the folders and `mods.xml` by hand, with a backup. They were
removed afterwards and `mods.xml` was restored byte for byte.

| Test | Result | Evidence |
|---|---|---|
| R7 sounds | **fail** (A66) | LML logs an override request for `audio:/sfx/…` and for `x64/audio/sfx/…`, but the game opens its own archives and no "replace" line follows; no change heard |
| R8 `weapons.meta` | **pass** (A68) | "full replace" line in the vfs log; an exaggerated pistol (damage 1000, strong push) is clearly visible; the magazine size follows the attachment |
| R9 entry-level | **not run** (A67) | syntax found (`FileEntryReplacement type=…`), but only the vehicles type is documented |
| R10 `.oiv` | **pass** (A68) | a test `.oiv` with the phone package's structure makes the Pony2 red; both LML logs register the file |

## 5. What was built

- **B2, whole data files** (`handlers/replace.rs`):
  - `handling.meta` (root `CHandlingDataMgr`) goes to
    `update:/common/data/handling.meta` (R4);
  - `weapons.meta` (root `CWeaponInfoBlob`) goes to
    `update:/common/data/ai/weapons.meta` (R8);
  - each file gets its own replace folder with a `<GamePath>`;
  - other known data file names get the note "henüz desteklenmiyor" (A62);
  - data files of add-on packs and cars, and of FiveM resources, are left
    alone.
- **B3, build warning.** Every data claim carries `data_file_build`, which
  shows in the report. The Garage card has a warning line. After a game
  update, the Doctor lists every installed data file
  (`dataFiles` / `afterUpdate`).
- **B5, `.oiv` replace steps:**
  - an `.oiv` whose steps are all `<add>` of a model or texture file into a
    base-game archive (`x64*.rpf`, `update\update.rpf`) becomes one replace
    part, with one name-only `<FileReplacement>` per step;
  - if any other step is present (XML edits, other archives, deletes), the
    whole package is refused with the note `oiv_step_unsupported`;
  - `.oiv` map packages stay with the map handler (A39).
- **B6, conflicts.** Same as M5a: one winner per game file, decided by the
  order of GTAForge's own packs. The card lines, "Bunu kullan" and the
  Conflicts filter also cover data files and `.oiv` parts. Nothing is
  merged (A64).
- **Not built:** B1 sounds (A66) and B4 entry-level changes (A67). Both are
  in the backlog.

## 6. Owner test list (M5b)

1. Drop `Realistic weapons meta v1.1.zip`.
   - The report shows "Veri dosyası" and the build warning.
   - Install it. The card shows the warning line.
   - In game, the pistol behaves as the mod describes.
2. Drop `R10-red-pony2-test.oiv` (`<WORK_DIR>\m5\`).
   - The report shows "OIV paketi … yalnızca dosya değiştirme adımları".
   - Install it. In game, the Pony2 is red.
   - Remove it. The original Pony2 comes back.
3. Drop the phone `.oiv` (`Ped Phone Screen Replace.rar`). It is installed
   the same way.
4. Drop `Natural Vehicle Dynamics` (handling), then a second
   `handling.meta` mod. They show as a conflict, and "Bunu kullan" switches
   the winner.
5. Drop `RealismPack-v3.rar`. No sound archives are installed, and
   ArchiveFix and the key files are never copied.

Also: a dropped `.oiv` file is unpacked at the mod's root and is recognised
there (root element `package`). An XML file whose root element comes after
a long comment (the real Natural Vehicle Dynamics `handling.meta` has a few
KB of notes) is now read up to 64 KiB, so its type is recognised.

## 7. After the owner's app test (2026-12-08)

The app test passed. Four replace mods (weapons meta, the Yet handling mod,
the phone `.oiv` and the R10 `.oiv`) were installed together. The Pony2 was
red in game, and all four were removed cleanly from the Garage.

Fixes:
- **Sound mods:** the report card now says "Ses modları henüz
  desteklenmiyor (yakında)" and no longer offers manual mapping (A66).
- **`.oiv` names:** the card name is now the package name from
  `<metadata><name>`. Without one, it is the file name without `.oiv`.
- **R7b prepared** (A66 update): the `.awc` files of `RESIDENT.rpf`, each
  with `audio:/sfx/resident/<name>.awc`. It waits for the owner's in-game
  test.

## 8. B1 sound (2026-12-08, after R7b, A69)

- An unencrypted `.rpf` holding `.awc` files becomes a "Ses" replace part
  named after the archive. Each `.awc` is taken out at install time into
  `replace/<archive>/<file>.awc`, with
  `audio:/sfx/<archive>/<file>.awc`.
- Conflicts work per `.awc`: two sound packs replacing `resident/weapons.awc`
  get one winner, as in M5a.
- Encrypted sound archives (RealismPack's `WEAPONS_PLAYER.rpf`) get the
  note "Şifreli ses arşivi … kurulamaz". ArchiveFix and the key files are
  never copied.

Owner test: drop `RealismPack-v3.rar`. The report shows "resident.rpf: 16
ses dosyası" and the encrypted-archive note. Install it. In game, the
weapon sounds change; LML's vfs log has "Replaced audio file" lines.
Remove it from the Garage and the original sounds come back.
