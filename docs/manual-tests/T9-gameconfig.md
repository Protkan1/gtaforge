# T9 — GTAForge's own gameconfig (owner test, pending)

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
