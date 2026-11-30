# M3 — manual test list for the owner (script mods)

Game closed unless a step says otherwise. Paths: `<GAME_DIR>`,
`<WORK_DIR>`, `<DOWNLOADS_DIR>`. Claude checks the game folder, the
database and the logs after the steps marked (C) and records the results
here (no paths, no log quotes).

Before starting: restart the app (`npx tauri dev`) so it runs the new code.

## R. Cars, progress screen, reset speed (owner request)

| # | Do | Expect |
|---|---|---|
| R1 | Install the 100 cars of `<WORK_DIR>\m2-final\A1\` again (drop all, "100 aracı kur") | As in M2-final A1 (about 1.5 min); GTAForge's gameconfig installed again |
| R2 | Garage → any car → ⋯ → Kaldır | The full-window progress screen (headlights going dark, counter, bar, "Pencereyi kapatma") shows while it runs, then the card slides out |

R3 (the reset) comes at the very end (Z1), so it measures 100 cars plus
the scripts.

## S. Script mods

Archives in `<DOWNLOADS_DIR>`: `0cf657-TrainerV.rar`,
`b5c98a-SimplePoliceMenu [v2.0].rar`, `65ad47-MPMenu 3.1.1.zip`,
`937e7f-LemonUI.zip`, `6f8580-MenyooSP.zip`. Menyoo is already installed by
hand on the test machine.

| # | Do | Expect |
|---|---|---|
| S1 | Drop the five archives together | Summary "0 araç · 4 script"; at the top "Script'lerin ihtiyaçları": ScriptHookVDotNet (oyun sürümüne uygun) not installed (needed by Police Menu and MP Menu, at least 3.7.0.166) with "Bağımlılıklara git"; "Hazır: Script Hook V, LemonUI.SHVDN3 (bu partide)". The word "nightly" appears nowhere |
| S2 | Open the rows | TrainerV: "Script Hook V script'i olarak tanındı", `TrainerV.asi`, `trainerv.ini` → game folder. Police Menu: `scripts\SimplePoliceMenu.dll` + `.ini`, `.pdb` unused. MP Menu: the Legacy DLL + `MPMenu.ini` → `scripts\`, the Enhanced files unused. LemonUI: only `LemonUI.SHVDN3.dll` → `scripts\`, the other platforms unused |
| S3 | Menyoo row | Question "Bu modun dosyaları oyunda zaten var…" with "Mevcut olanı koru, bunu kurma" and "Üzerine yaz…". Click **Mevcut olanı koru** → row says "Mevcut dosyalar korunuyor". (`menyooStuff\` is listed as unrecognised: see question Q1) |
| S4 | "Bağımlılıklara git" → ScriptHookVDotNet (oyun sürümüne uygun) → install, confirm once | Installed; shown without "nightly". Back on Install, drop the five archives again: the SHVDN line is gone from the problems |
| S5 | "4 parçayı kur" | Done. (C) game folder: `TrainerV.asi`, `trainerv.ini`, `scripts\SimplePoliceMenu.dll`, `.ini`, `scripts\MPMenu_Legacy.dll`, `scripts\MPMenu.ini`, `scripts\LemonUI.SHVDN3.dll`; your `Menyoo.asi` unchanged |
| S6 | Story Mode. Open the menus: Police Menu (key in `SimplePoliceMenu.ini`, F7 by default), MP Map Menu (F5), the trainer (its key, see its readme), Menyoo (your usual key) | All four open; no crash. Close the game. (C) Claude copies `ScriptHookV.log` and the SHVDN log and checks that the scripts loaded |
| S7 | Garage → Tür: "Script'ler" | The four script mods; details list their files |
| S8 | Garage → LemonUI → Kaldır | Progress screen; (C) `scripts\LemonUI.SHVDN3.dll` is **still there** (Police Menu and MP Menu use it) |
| S9 | Optional: drop `6f8580-MenyooSP.zip` alone → "Üzerine yaz" → install, then Garage → Menyoo → Kaldır | (C) after install `Menyoo.asi` is the archive's; after removal your own `Menyoo.asi` is back, byte for byte |

## Z. Reset speed (last)

| # | Do | Expect |
|---|---|---|
| Z1 | Settings → the red "Her şeyi temiz duruma döndür" → confirm. **Time it** from the click to the result text | Progress screen the whole time with a moving counter "N / M mod kaldırıldı", bar, time left and "Pencereyi kapatma". Result names the mods and "GTAForge gameconfig'i kaldırıldı, önceki gameconfig geri geldi." Expected: seconds to a few tens of seconds (was 8 minutes) |
| Z2 | (C) | `lml\` holds only the community `gameconfig\`; no GTAForge script file left; `scripts\` may stay as an empty folder; `Menyoo.asi` is yours |

## Questions for the owner

- **Q1 (A34): Menyoo's `menyooStuff\` folder.** Menyoo keeps its data in a
  folder next to `Menyoo.asi` in the game folder. The write policy allows
  only root `.asi`/`.dll`/`.ini` files and the `lml\`, `mods\`, `scripts\`
  folders, so GTAForge does not install `menyooStuff\` (it shows as
  unrecognised). Allow a data folder named like its `.asi`
  (`<name>Stuff\`, confirmed for Menyoo on the test machine) in the game
  folder?

## Result (2026-11-30, Legacy 3889): PASSED

- R1, R2 (owner): 100 cars installed again; removing one car took about
  12–15 s with the full-window progress screen working.
- S1–S5 (owner): "0 araç · 4 script"; the SHVDN warning; no "nightly"
  in the report; Menyoo kept; SHVDN installed from Dependencies with the
  hash check, the warning gone after dropping again; four parts installed,
  `Menyoo.asi` untouched.
- S6 (owner): Simple Trainer, MP Map Menu (Legacy build), Simple Police
  Menu and Menyoo all opened in game, no crash.
- S7 (owner): Garage "Script'ler" shows the four, details list the files.
- S8 (Claude, from the journal): removing the LemonUI mod wrote no file
  step; `scripts\LemonUI.SHVDN3.dll` stayed until the final reset removed
  it with the last scripts using it.
- Z1 (owner): "Her şeyi temiz duruma döndür" about **1 minute** (was 8
  minutes) with the progress screen throughout; result "102 mod, 1
  bağımlılık, 0 klasör kaldırıldı. GTAForge gameconfig'i kaldırıldı, önceki
  gameconfig geri geldi."
- Z2 (Claude): `lml\` holds only the community `gameconfig\` (pinned
  sha256); `scripts\` is empty; no GTAForge script or SHVDN file left
  (SHVDN's own log stays); `Menyoo.asi` has the same date and size as
  before the test; database empty, schema v7.
- S9 skipped (owner).
- A34 decided by the owner (see `docs/assumptions.md`); eleven findings
  fixed afterwards (M3.md, progress).
