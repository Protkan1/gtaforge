# T9 — GTAForge's own gameconfig (owner test, PASSED 2026-11-29)

Goal: GTAForge installs `lml\gtaforge_gameconfig\` built from the pinned
community file (only `chandlingobject` raised, A24/A31), disables the
community mod `lml\gameconfig\` in the same journal transaction (its files
go to the GTAForge backup), and gives it back when removed.

Why not `<Enabled>false</Enabled>` in `mods.xml`: what LML does with it is
not documented (rule 5). Moving the folder away is what T3 already showed
to be safe (a folder that is not there is not loaded; the stale `mods.xml`
entry caused no error) and T2 showed LML adds a returning folder again.

## Steps

| # | Do | Expect |
|---|---|---|
| 1 | Game closed. App → Doctor → Kontroller | "Araç sınırı: chandlingobject 2500 …" row with "Gameconfig'i yükselt" |
| 2 | Click it | Dialog: `2500 → 3000`, lists "Gameconfig 3889 (GTAForge T4)" `lml/gameconfig` with file count; says it can be undone |
| 3 | "Kur (chandlingobject 3000)" | "GTAForge gameconfig'i kuruldu"; Doctor shows "GTAForge gameconfig'i kurulu … Devre dışı bırakılan: lml/gameconfig" |
| 4 | Look in `<GAME_DIR>\lml\` | `gtaforge_gameconfig\install.xml` and `gtaforge_gameconfig\versions\3889\gameconfig.xml`; no `gameconfig\` folder |
| 5 | Start the game → Story Mode, spawn one of the five cars | Loads as before, no crash |
| 6 | Close the game. Open `<GAME_DIR>\ModManager.log` (LML) | It loaded `gtaforge_gameconfig` and replaced `update:/common/data/gameconfig.xml` from `versions/3889/gameconfig.xml`; nothing about `gameconfig` (old folder) failing |
| 7 | `lml\mods.xml` | An entry for `gtaforge_gameconfig` was added by LML; the old `gameconfig` entry may stay (harmless, T3) |
| 8 | App → Doctor → "Kaldır" on the GTAForge gameconfig row → confirm | `gtaforge_gameconfig\` gone, `gameconfig\` back with the same files |
| 9 | Start the game once more | Loads with the community gameconfig as before |

## Record

Pass / fail per step, the lines of `ModManager.log` that mention the
gameconfig (summarised in own words, no quotes), load time. Keep the
GTAForge gameconfig installed after step 9 if wanted: repeat steps 2–3.

## Result (2026-11-29, Legacy 3889, the test machine): PASSED

- Owner: installed with the Doctor button, the game started, a car was
  spawned and driven for a while, no crash. Removed with "Kaldır": the
  community gameconfig came back and the game started again without
  problems.
- Checked afterwards by Claude (files only, game closed):
  - `lml\gtaforge_gameconfig\` is gone; `lml\gameconfig\` is back and its
    `versions\3889\gameconfig.xml` has the pinned sha256 (`bfcce0c9…1058`),
    so the journal gave back the exact file.
  - `lml\mods.xml` holds an entry for `gtaforge_gameconfig` with the name
    from our `install.xml` and chandlingobject 3000. Only LML writes that
    entry, so LML parsed and registered our mod in the run with it
    installed. The entry stays after removal (stale, harmless, as in T3).
  - `ModManager.log` is rewritten on every game start, so only the last
    run (after removal) is in it: LML parsed the community `gameconfig`
    install file and the three car packs and added the community
    `versions/3889/gameconfig.xml` resource; no errors. The log of the run
    with our gameconfig is therefore not available; the `mods.xml` entry
    and the owner's in-game check stand in for it.
- Lesson for later tests: copy `ModManager.log` right after the run that
  matters.
- Follow-up (owner decision, same day): no button any more; GTAForge
  manages the gameconfig automatically (A32). The steps above describe the
  old button flow; the automatic flow is checked in `M2-final.md` E.
