# M2 first end-to-end version — owner test (pending)

Goal: install the HD car (BMW M3 G80, multi-variant RAR) and avantcps with
the GTAForge app itself, play-test them, then remove one car and check that
the other still works. Limit advisor, variant questions and conflict editing
are not in this version.

## Before

- Game closed. LML, Heap Adjuster, PLA and the community gameconfig are
  installed from T4 (they stay).
- `lml\` should hold only `gameconfig` and `mods.xml`.
- Start the app from `<REPO_DIR>`: `cd apps/desktop; npx tauri dev`; the
  Legacy game is selected in Doctor.

## Steps

| # | Do | Expect |
|---|---|---|
| 1 | Install screen → "Arşiv seç…" → pick the BMW RAR and the avantcps RAR from `<DOWNLOADS_DIR>` (or drag both onto the window) | Report with two mods. BMW: `m3g80`, variant `Add-On/m3g80` chosen, ~109 unused files (FiveM / Replace / debadged), engine-sound warning. avantcps: `avantcps` from `Legacy`, warnings for missing carcols, missing name text, reused sound. No conflicts. "Kurulabilecek araç parçası: 2" |
| 2 | "Onayla ve kur" | "Kurulum tamamlandı. Paketler: gfveh001" |
| 3 | Look in `<GAME_DIR>\lml\` | New folder `gtaforge_gfveh001\` with `dlc.rpf` (~70 MB) and `install.xml` |
| 4 | Start the game, Story Mode; Menyoo → spawn `m3g80`, then `avantcps` | Both spawn, look and handling normal. Note the name shown at the bottom right for each, and whether BMW tuning parts appear in a mod shop / Menyoo vehicle mods |
| 5 | Close the game fully. App → "Kurulu Modlar" | Two mods, both "paket gfveh001" |
| 6 | Remove the avantcps mod (confirm) | "… kaldırıldı."; BMW stays |
| 7 | Start the game; spawn `m3g80`; try `avantcps` | BMW spawns; avantcps no longer exists |
| 8 | Close the game; remove BMW in the app | `gtaforge_gfveh001\dlc.rpf` is gone; `lml\mods.xml` has no `gtaforge_gfveh001` entry |

## Record

For each step: pass / fail, load time, names shown, any crash. Results go
into this file (placeholders for paths, no log quotes).
