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
