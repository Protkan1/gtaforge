# M2 — manual test list for the owner (pending)

Everything with the game closed unless a step says otherwise. Paths:
`<GAME_DIR>`, `<DOWNLOADS_DIR>`. Record pass / fail and anything odd in
this file (no paths, no log quotes).

## A. Many cars (spec target: 100 cars in about 10 minutes)

| # | Do | Expect |
|---|---|---|
| A1 | Drop 100 add-on car archives (real ones, or synthetic copies from `examples/stress.rs`) on the Install screen; time it from the drop to "kuruldu" | Analysis strip lights up per archive; report within a few minutes; install as 10 merged packs; well under 10 minutes including your clicks |
| A2 | Doctor | Limit row: if it says "Gameconfig'i yükselt", do T9 first |
| A3 | Story Mode, spawn three of the cars by the name on their plates | They spawn; load time noted |
| A4 | Garage → remove one car (⋯ → Kaldır) | Card slides out; its pack is rebuilt without it; the other cars of that pack still spawn |

## B. Conflicts and questions

| # | Do | Expect |
|---|---|---|
| B1 | Drop two different cars that use the same model name | Row says "1 çakışma"; open it: suggested rename shown; "Bu adı kullan" with your own name works; a name of a base-game car is refused |
| B2 | Install, spawn both | Both spawn under their names |
| B3 | Drop a mod with two equal variant folders (e.g. two add-on copies) | "Seçim gerekiyor"; pick one; the car becomes installable; dropping the same archive again does not ask again |
| B4 | Drop a mod with LEGACY and ENHANCED folders | The LEGACY copy is chosen, the other is listed as unused |

## C. Unknown files

| # | Do | Expect |
|---|---|---|
| C1 | Drop a folder with a car plus a junk file (e.g. `notes.bin`) and a `.asi` | The junk is "tanınmayan", nothing of it is installed by default |
| C2 | "Elle eşle…" → `.asi` to "Oyun klasörü", the junk stays "Kurma" | Warning about code that runs with the game; "1 dosya elle eşlendi"; install puts the `.asi` in the game folder only |
| C3 | Remove the mod in the Garage | The `.asi` is gone too |

## D. Report, undo, clean state

| # | Do | Expect |
|---|---|---|
| D1 | Report → ⋯ "Raporu dışa aktar" → HTML, then JSON | Files saved where you chose; HTML opens in a browser, readable, no pictures; saving into the game folder is refused |
| D2 | Settings → Geri Al → "Son kurulumu geri al" | Lists the mods of the newest install; after confirming only those are gone |
| D3 | Settings → "Her şeyi temiz duruma döndür" (only if you want to start over) | Lists mods, GTAForge gameconfig, dependencies (tick box), folders; afterwards `lml\` holds no `gtaforge_*` folder and the community gameconfig is back |

## E. Gameconfig

T9 (`T9-gameconfig.md`).
