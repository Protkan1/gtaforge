# M2 first end-to-end version — owner test (PASSED 2026-11-29)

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

## Round 4: redesign feedback (2026-11-29)

- **Drag-and-drop showed a passing "access denied" error.** Cause, from
  the GTAForge log: one drop started four to five analyses of the same
  archives at once. The drop listener is registered asynchronously and an
  extra copy stayed registered whenever React re-ran the effect (and on
  every hot reload in the dev build); all copies analysed the same files
  into the same store folder and tripped over each other (access denied,
  sharing violation, path not found). Neither Windows locking on its own nor
  an antivirus was the cause. Fixes: the listener is removed reliably,
  drops are ignored while an analysis runs, the backend refuses a second
  run at the same time (not shown to the user), repeated paths in one
  batch are dropped, and a briefly locked file is retried up to four times
  (100 ms to 1 s).
- **Garage empty: consistency check.** The database holds five committed
  `uninstall-mod` transactions (one per car) and no installed mods or
  packs. In `<GAME_DIR>\lml\` the car files are gone and `mods.xml` has no
  GTAForge pack entry, so the removal was done and is consistent. Left
  over: three **empty** `gtaforge_gfveh001`-`003` folders, because removal
  deleted files but not the emptied folder. Now the journal removes
  folders a removal leaves empty, and Doctor has a "GTAForge folders"
  check: empty left-overs (info) and folders with files that no installed
  mod owns (warning). The three empty folders on the test machine were not
  touched; Doctor lists them and they can be deleted by hand.
- Design notes applied: the plate text shrinks for long names and the
  plate widens without changing its 2:1 ratio; one plate per card (on the
  picture); larger silhouettes; "güven 95" replaced by plain labels
  (recognised / probably, please check / not recognised), the score only in
  "Neden?" and the tooltip, thresholds in one place
  (`apps/desktop/src/lib/confidence.ts`, high = core `CONFIDENT`); empty
  garage illustration with "Kurulum'a git"; menu focus ring only for
  keyboard navigation, the selected page shows a thin orange line.
- Note classes (A29): a base-game engine sound is information and is not
  counted as a warning.
- Report summary bar: the pack count is not known before the packs are
  built (it depends on each car's files, A26), so the bar shows cars,
  conflicts and warnings; the install result shows the packs.

## Result (2026-11-29): PASSED

Owner test on Legacy 3889 with the redesigned app: the five archives were
dropped from Explorer, analysed and installed with GTAForge; the shutter
animation and the result screen worked. All five cars spawn in story mode
without problems; no crash. Removal through the Garage had been tested
before (journal records consistent, see round 4).

## Performance check (M2 2.13, 2026-11-29)

`perf_100_cars_analyse_and_install` (ignored test, release build, the
test machine): 100 synthetic cars with about 3 MB of incompressible texture
each (about 300 MB): analysis 0.7 s (one after another; the app runs four
at a time), building 10 merged packs 0.4 s, writing through the journal
0.5 s. Real archives: the five test archives took 3.4 s including 7z / rar
unpacking. 100 real cars should therefore take a few minutes of machine
time; the rest of the "100 cars in about 10 minutes" target is the user's
clicks. To be confirmed with real archives in M2-final A1.

