# M2 — manual test list for the owner (pending)

Everything with the game closed unless a step says otherwise. Paths:
`<GAME_DIR>`, `<DOWNLOADS_DIR>`. Record pass / fail and anything odd in
this file (no paths, no log quotes).

## A. Many cars (spec target: 100 cars in about 10 minutes)

| # | Do | Expect |
|---|---|---|
| A1 | Drop 100 add-on car archives (real ones, or synthetic copies from `examples/stress.rs`) on the Install screen; time it from the drop to "kuruldu" | Analysis strip lights up per archive; report within a few minutes; install as 10 merged packs; well under 10 minutes including your clicks |
| A2 | Doctor | One line "Oyun limitleri: GTAForge tarafından yönetiliyor"; its tooltip shows chandlingobject and "Devre dışı bırakılan: Gameconfig 3889 …"; no button |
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

## E. Game limits (A32, after T9 passed)

| # | Do | Expect |
|---|---|---|
| E1 | Before A1: `lml\` has the community `gameconfig\` | After the first car install (no question about it): `lml\gtaforge_gameconfig\` exists, `lml\gameconfig\` is gone; the report showed no "Araç sınırı" note |
| E2 | Story Mode after A1 | Cars spawn; copy `ModManager.log` right away: it lists `gtaforge_gameconfig` |
| E3 | Settings → Gelişmiş → untick "Oyun limitlerini GTAForge yönetsin" | "önceki hâl geri geldi"; `gtaforge_gameconfig\` gone, `gameconfig\` back; Doctor shows the limit as a warning or info with a hint to Settings |
| E4 | Tick it again | `gtaforge_gameconfig\` back (cars are installed), `gameconfig\` gone again |
| E5 | D3 ("Her şeyi temiz duruma döndür") | Also removes GTAForge's gameconfig and brings `gameconfig\` back |
