# M5b — audio, data files, OIV replace steps (DRAFT, no code)

Status: **owner answers 2026-12-08 (A59–A65); R7–R10 next, then code.** Builds on M5a (one LML folder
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
