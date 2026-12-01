# M4 — owner test list (real mods, short)

Restart the app (`npx tauri dev`). Archives in `<WORK_DIR>\m4\`. Game
closed while installing. Menyoo installed (it is).

Verified automatically by Claude on a game copy with these four archives:
recognition (no unrecognised file), the variant question, one install of
everything (5 map parts + 1 script), packs byte for byte, the Interlagos
pack built from its `.oiv` (113 files), disable / enable, removal with
nothing left. Not verifiable here: that the game loads them.

| # | Do | Expect |
|---|---|---|
| H1 | Drop all four archives | Report: New Families Hood = script + "Harita paketi"; Burgershot = "Harita paketi" (FiveM folder listed as ignored); Chalet = "Harita paketi" asking "ELVEE / ULTRA" + "Menyoo yerleşimi"; Interlagos = "Harita paketi" with "OIV paketi: GTAForge interlagos harita paketini … oluşturur". No red / unrecognised files |
| H2 | Chalet: pick ULTRA (or ELVEE); install | One install; result "… harita parçası … script"; Garage → Tür: "Haritalar" lists the four maps |
| H3 | Story Mode: go to the Burger Shot the mod changes (its readme gives no place; its map files are named `vb_*`, the game's Vespucci Beach area, so start there; the mod page pictures show it) | The new interior is there, you can walk in |
| H4 | New Families Hood: its readme gives no place (the name points to the Families area; check the mod page pictures). Door markers and blips are off in its `Settings.ini` by default; the key is E | The changed street is there; E at a door takes you inside |
| H5 | Menyoo (F8) → Object Spooner → Manage Saved Files → chalet → Load Placements | You are taken to the chalet (north, near Mount Chiliad); house, garage, pool load; the cars / markers from the file appear |
| H6 | Teleport to Interlagos: X -5984.0, Y 1604.8, Z 64.5 (Menyoo teleport) | The circuit with collision (you do not fall through); drive a lap |
| H7 | Garage → Chalet → "Geçici olarak devre dışı bırak"; Story Mode, go there | The chalet is gone and `chalet` is not in Manage Saved Files; "Etkinleştir" → both back |
| H8 | Garage → remove Interlagos | The track is gone from the ocean; the other maps stay |

Write down any map that does not load, flickers or crashes, and keep the
archive.

## Results (owner, 2026-12-01) and re-tests

H1 ✓, H2 ✓ (ULTRA), H3 ✓, H5 ✓, H7 ✓ (disable), H8 ✓.
H4 ? and H6 ✗; fixes: report label for every part, Garage filters by every
kind, FiveM `.lua` ignored, removal text by kind.

Findings (Claude):
- H4: the script loaded (ScriptHookVDotNet log: started, no error); its
  `Settings.ini` turns door markers and blips **off** by default. Its 30
  doors (constants in the script) are at X -256 to -322, Y -1597 to -1675,
  Z about 32 (centre about X -283, Y -1635), west of Forum Drive; the rooms
  are an interior at X 152, Y -1004, Z -99. The map part is small (one
  3.6 KB `.ymap` and one collision file), so changes are easy to miss.
- H6: GTAForge's pack matches the package's recipe byte for byte (A39); the
  missing collision is not explained yet (A40).

| # | Do | Expect |
|---|---|---|
| H4b | Game closed: open `<GAME_DIR>\scripts\NewFamiliesHoodEnterableDoors\Settings.ini`, set `EnableDoorBlips=true` and `EnableDoorMarkers=true`. Story Mode, teleport X -283.0, Y -1635.0, Z 32.5 | Door markers and blips around you (30 doors); E at a door → a motel room; E inside → back out. Undo the two lines after the test if you like |
| H6b | Optional A/B (GTAForge not involved): install `Singleplayer\Interlagos.oiv` the author's way (OpenIV → Package Installer → "mods" folder), Story Mode, teleport X -5984.0, Y 1604.8, Z 64.5 | Collision or not. No collision → the mod itself (A40), we record it; collision → GTAForge's install differs, Claude looks again. Remove it the same way afterwards |

## Last tests before closing M4 (owner's archives in `<WORK_DIR>\m4\`)

Checked automatically by Claude on the game copy (`m4_editor_auto`, with
Burgershot, Map Editor, Highway outpost, Working Burger Shot in one batch):
Working Burger Shot's folder kept (`scripts\WorkingBurgerShot\Audio\...`,
`Settings.ini`), `irrKlang.NET4.dll` / `ikpFlac.dll` into `scripts`,
`ikpMP3.dll` into the game folder (author's page); Map Editor with its
`MapEditor\` folder, `ClearScript.dll` and the three lists in `scripts`;
the map into `scripts\AutoloadMaps\` (Map Editor's own folder, A38);
everything removed with nothing left. Found: Map Editor brings NativeUI
1.0, Working Burger Shot needs NativeUI 1.8 (the report says "çok eski").

Teleport: Burgershot X -1179.3, Y -891.5, Z 13.9; Highway outpost
X -1845.5, Y -585.8, Z 10.5.

| # | Do | Expect |
|---|---|---|
| W0 | Download NativeUI (latest, gta5-mods) into `<WORK_DIR>\m4\` | — |
| W1 | Drop Working Burger Shot, Map Editor, Highway outpost and NativeUI together | Report: Working Burger Shot = script, "Yazarın talimatına göre yerleştirilir: ikpFlac.dll → scripts, ikpMP3.dll → root, irrKlang.NET4.dll → scripts"; Map Editor = script + NativeUI library; Highway outpost = "Map Editor haritası" (AutoloadMaps); NativeUI no longer "çok eski". Left unrecognised: the optional clerk texture `u_m_y_burgerdrug_01.ytd` and Map Editor's optional `Expanded ObjectList.ini` (skip both) |
| W2 | Install; Story Mode; teleport X -1179.3, Y -891.5, Z 13.9 | The Burger Shot job / script works inside the Burgershot interior |
| E1 | Teleport X -1845.5, Y -585.8, Z 10.5 | The highway police outpost is there without opening Map Editor (loaded on start) |
| E2 | Garage: Highway outpost shows "Konum: -1845.5, -585.8, 10.5"; remove it; Story Mode, go there | The outpost is gone; Map Editor stays |
