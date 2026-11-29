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

## Round 1 findings (2026-11-29) and fixes

- Game detection and a single archive worked (Ferrari F40 zip: score 95,
  engine-sound warning, author's note shown).
- **Five archives at once looked stuck** ("Çalışıyor…", no progress, only
  one result). Cause, measured on the test machine with the same five
  archives: the app was not hung; 7z extraction read the archive through an
  unbuffered file and took ~45 s per 7z even in a release build (the dev
  build is slower still). The UI showed nothing in the meantime.
  Fix: buffered reading — the same 7z now unpacks in 0.7 s (release) /
  3 s (dev build); all five archives take ~3.4 s (release).
- Analysis now runs up to 4 archives in parallel; every archive has its own
  stage (queued / unpacking / analysing / done / failed / cancelled),
  finished archives show their report at once, a failing archive shows its
  error in its own row and the others continue, and an "İptal" button stops
  the analysis (checked per file and per MiB). Analysis, install and
  removal are written to the GTAForge log.
- Found while re-testing: two packs carry a language `.rpf` that is not an
  OPEN RPF7 archive; it is now copied byte for byte (A27). An empty `.txt`
  counts as an author's note.
- Doctor no longer shows the OpenIV mods-folder row (LML is the default).

## Round 2 (same five archives)

Expected: report for all five within seconds; packs `gfveh001` (F40,
Bugatti, avantcps) plus `gfveh002` / `gfveh003` (BMW and 599XX each in a pack
of their own, because each ships its own language pack, A26).

## Round 3: pictures and readable names (UI)

- Each mod card (report and "Kurulu Modlar") shows a picture: the mod's own
  best image (names like preview/screenshot/cover first, else the largest
  jpg/png/webp), made into a 480x270 JPEG thumbnail in the GTAForge data
  folder (`thumbs\`), never in the game folder. No pictures are fetched from
  the internet. Images are untrusted: files over 24 MiB or sides over
  8192 px are refused, decoding is memory-capped.
- No picture → a placeholder by mod type (car icon on a blue gradient).
  None of the five test archives ships a picture, so all five show it.
- "Resmi değiştir" lets the user pick their own jpg/png/webp; it overrides
  the automatic one and is removed with the mod.
- Title: the car's name from the mod's own text (GXT2, A28) if present,
  else the archive name without the gta5-mods prefix (`46759b-`) and the
  extension; the raw file name is shown in small print.
  Expected now: BMW → "BMW M3 G80"; the others show their cleaned file name.
- Kurulu Modlar: picture, title, model names, pack, size, install date;
  "Izgara" / "Liste" toggle (remembered). Mods installed before this
  version get their name, size and picture filled in on first open.

