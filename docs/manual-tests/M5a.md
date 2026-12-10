# M5a — replace mods (owner, in game)

Mods: the R1/R2 test archives in `<WORK_DIR>\m5\` (Pony2 Surfer3, The
Division MPX, Generic SWAT Ped). Before: game closed, LML installed, the
R test folders removed (done 2026-12-05). GTAForge detects all three as
replacements (checked against the archives: Pony2 3 files, MPX 5 files,
SWAT 6 files).

| # | Do | Expected |
|---|---|---|
| E1 | Drop the three archives in GTAForge (Kurulum) | Each shows one "Değiştirme (replace)" part (`pony2`, `w_sb_smgmk2`, `s_m_y_swat_01`); the summary says "3 değiştirme"; no conflict box |
| E2 | Install. Look in `<GAME_DIR>\lml\` and `lml\mods.xml` | Three folders `gtaforge_rep_<model>` with `replace\` + `install.xml`; their lines at the end of `<LoadOrder>` |
| E3 | Start the game: spawn `pony2`, take the SMG Mk II, spawn `s_m_y_swat_01` | Same as R1/R2: Surfer3, MPX, new SWAT |
| E4 | Drop `<WORK_DIR>\m5\pony2-surfer3-RED-test.zip` (made by Claude: the Surfer3 Pony2 with its livery textures in `pony2.ytd` made solid bright red; models unchanged. The first BLUE version only swapped red and blue, which did not show on the green-black car) | Conflict box "Aynı oyun dosyasını değiştiren modlar" for `pony2`; "Yeni modu kullan" pressed by default. Choose "Kuruluyu koru", then install |
| E5 | Garage → "Değiştirilen oyun dosyaları" | `pony2` with two mods; the first one marked "Oyunda kullanılıyor" (you kept it). Press "Oyunda bunu kullan" on the other, start the game | The other Pony2 version is used (colours red/blue swapped or not) |
| E6 | Remove the mod in use ("Oyunda bu kullanılıyor") from the Garage, start the game | The remaining Pony2 version is used; its folder stays, the removed one's folder and `mods.xml` lines are gone |
| E7 | Disable then enable the MPX mod | Disabled: vanilla SMG Mk II. Enabled: MPX again (it becomes the newest, so it is used) |
| E8 | Remove everything (Garage), start once | Vanilla Pony2, SMG Mk II and SWAT; no `gtaforge_rep_*` folder left |

Write down anything else LML logs about the `gtaforge_rep_*` folders.

## Results (owner, 2026-12-05, first round)

E1–E3 PASS (after the install-button fix 318e26a). E4 with the BLUE
archive: the Garage switch worked (LML's log registered the BLUE folder's
`pony2.ytd` as the streaming replacement), but the colour change was not
visible; repeated with the RED archive.

Second round (owner, 2026-12-08): all PASS. RED archive red in game;
"Oyunda bunu kullan" on the original brought the Surfer3 livery back;
removing / disabling everything brought the original Pony, SWAT and SMG
Mk II back. Then the Garage was reworked (replace info on each card,
silhouettes per kind, removal text per kind).
