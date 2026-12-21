# Release blockers (Yayın öncesi kapatılacaklar)

Permanent list (owner, 2026-12-18). Before the **first public release**
every item here is either **fixed**, or its **exact cause is found and
explained plainly to the user** (in the app, known-issues entry or docs).
"Not known" is not an acceptable end state for a release.

Add new items as they come up; do not delete a closed item, mark it
closed with the date and how.

Status: **open** / **closed (date, how)**.

## Stability (closed 2026-12-19)

| # | Item | Ref | Status | What closes it |
|---|---|---|---|---|
| 1 | **The game does not start every time with the owner's full mod set** (owner, 2026-12-18): with the same mods, one start closed silently after story mode loaded, the next gave ERR_GEN_ZLIB_2, the third worked. Likely related: the ZLIB_2 of items 2–4 (Lara, Superman props, Spider-Man Unmasked) and the black-screen hangs of A116 (S1). Local findings so far: the silent closes (3 today) are a .NET stack overflow inside the game process (Windows: `clr.dll`, 0xc00000fd, same offset each time), i.e. a script host, not the game's streaming; archive count (about 225) is far below the packfile limit (7344); heap 750 MB. Cause not found yet. **Cause found (owner test, 2026-12-19): Superman V2.** With Superman V2 switched off in the Garage (NIBSHDotNet and the NIBMods menu stay on) the game started 3 times in 3, a little faster; with it on, 1 start in 3. Safe rule: the known-issues entry for `Superman V2.ndll` is now `broken` (installs unticked, plain warning, the user may still tick it). Tests done with Superman V2 installed are re-checked: A116 (re-test, block off), Lara ZLIB_2 note (seen with Superman V2). | `docs/milestones/M6.md` (Stability), A116 | closed (2026-12-19: cause Superman V2; safe rule: unticked with a plain warning) | Cause found and fixed, or a safe rule plus a plain explanation to the user. **Must be solved before the first public release.** |

## Crashes and broken mods

| # | Item | Ref | Status | What closes it |
|---|---|---|---|---|
| 2 | Lara Style II works (A114 closed), but **occasionally ERR_GEN_ZLIB_2 on the first start**; the second start loaded fine. Superman V2 was installed at the time (release blocker 1), so it is most likely from Superman; the note says so (2026-12-19). Today: installed ticked, note in the report. | A114 | open | Find why the first start sometimes fails (Lara only, or any big ped pack / any mod set), or state it plainly to the user. |
| 3 | Superman V2 props crash 3889 while story mode loads (ERR_GEN_ZLIB_2). Today: the props package installs switched off. Why they crash is not researched. **Re-test: starting the game once more may change the result** (Lara's ZLIB_2 was gone on the second start). | A113 | open | Cause found (e.g. the props differ from 3889's own) and explained, or fixed. |
| 4 | Improved Spider-Man: the two Unmasked outfits hang the game (their model adds parts that the shipped yft / ymt do not list; likely, not proven). Today: per-outfit known issue, unticked. **Re-test: starting the game once more may change the result** (as with Lara). | A110 | open | Cause proven and explained in the warning, or a safe fix (owner's yes). |
| 5 | Superman V2 (`Superman V2.ndll`) may crash at random after 10–15 minutes of play. Since 2026-12-19 the warning states it plainly: breaks game starts at random and crashes in play; not recommended on 3889; installs unticked (release blocker 1). The same .NET stack overflow (Windows log, same offset) closed the game once on the first start with Thor by JulioNIB alone (2026-12-19), so it is likely in the NIBSHDotNet layer the JulioNIB mods share, not Superman alone (not proven). | A112, M6 | open | Cause shown or the warning states plainly what is known. |
| 6 | Liberty City V Remix does not work on 3889 (scripts built for 3095). Today: warning. | M4.5b | open | Warning text checked as the final explanation, or a working version. |
| 27 | **LSPDFR and JulioNIB's mods (NIBSHDotNet: Thor, Superman, …) do not work together** (owner tests 1–4, 2026-12-20): going on duty freezes the game. Bilinen uyumsuzluk, kullanıcıya açıkça anlatılıyor: warning in the report, in the Garage and in the known-issues notes; nothing blocked. | A126, M6.5 | open (known incompatibility, explained to the user) | Cause found and fixed, or the warning accepted as the final explanation. |
| 28 | **RAGE Plugin Hook / ELS on 3889** (owner test, 2026-12-20): ELS 1.05 loads the cars' settings but lights no lamp (likely AdvancedHookV and build 3889, maybe SSLA; A123, A127). With RPH running, Menyoo's model text box and LSPDFR's police computer (Q) hang the game (A128). Not from GTAForge. ELS V2 0.8.1 (owner test 2026-12-20): siren works, the SFPD cars still light no lamp (VCFs keep extras 1-10 out of ELS control, SSLA asked for, not installed); closed by rule 10 as a known issue "ışıklar 3889'da çalışmıyor, siren çalışıyor" (A133). Bilinen sorun, kullanıcıya açıkça anlatılıyor: known-issues entry on ELS, Dependencies card, report and Garage tips. | A123, A127, A128, A133 | open (known issue, explained to the user) | An ELS / AdvancedHookV build for 3889, or the cause shown; or the warnings accepted as the final explanation. |

## Mod types not supported yet

| # | Item | Ref | Status | What closes it |
|---|---|---|---|---|
| 25 | Veri dosyası düzenleyen .oiv'ler henüz kurulmuyor; örnek bulununca yapılacak. `.oiv` packages with `<xml>` / `<text>` steps that edit a game data file (other than `dlclist.xml`, skipped, A39, and `gameconfig.xml`, skipped, A32) are refused with a plain sentence (`oiv_data_edit`). Neither Redux v1.21 nor Improved Seminole 2.2 has such a step (2026-12-18). | A39, M6 | open | A real archive with such steps arrives; the edits are applied to the game's current copy and installed as an LML replace (journal, undo), or the limit is explained to the user. |

## Licences

| # | Item | Ref | Status | What closes it |
|---|---|---|---|---|
| 26 | **`.gfpack` and non-redistributable mods** (owner, 2026-12-19): a `.gfpack` must never contain LSPDFR, RAGE Plugin Hook or any other file whose licence forbids distribution; only name, version and official download link. Permanent rule for M7. Yayın öncesi yazarlara sorulabilir (G17, RPH authors) whether installing the user's own download is fine with them. | A121, M7 | open | M7 enforces the rule (with a test), and the authors are asked or the reading of A121 is stated plainly. |

## User interface

| # | Item | Ref | Status | What closes it |
|---|---|---|---|---|
| 7 | Roadmap page turns vertical in a narrow window; it must stay horizontal. | M6 | closed (2026-12-18: the road is always drawn horizontally; a narrow window scrolls it sideways, opened at the current stop; checked in the narrow artifact pane) | Fixed and checked at small window widths. |

## Open assumptions (status O in `docs/assumptions.md`)

Each must be settled (V / D / X) or its limit explained to the user.

| # | Item | Ref | Status |
|---|---|---|---|
| 8 | Sources derived from CodeWalker: owner to confirm clean-room use is acceptable. | A20 | closed 2026-12-21 (owner accepted facts from public format docs) |
| 9 | OpenIV terms not read yet. | `docs/licenses.md` | open |
| 10 | How map mods are recognised (heuristic for loose map replacements). | A37 | open |
| 11 | OIV packages: only a subset of `assembly.xml` is read. | A39 | open |
| 12 | Map collision and `_manifest.ymf` (Interlagos without collision). | A40 | open |
| 13 | Sound archives through LML do not work yet (sound replacements not installed). | A66 | open |
| 14 | LML entry-level data changes: type names for `handling.meta` / `weapons.meta` unknown. | A67 | open |
| 15 | ReShade 6.8.0 `dxgi.dll` not loaded on 3889 (GTAForge uses ReShade as ASI). | A71 | open |
| 16 | Redux v1.21 data files assumed to match 3889 (game test passed; files not compared). | A103 | open |
| 17 | Ped replace by game model name not tested in the game. | A107 | open |
| 18 | `.ycd` animation files outside a car folder are not installed. Backlog: when a mod needs it (owner, 2026-12-18). | A108 | open |
| 19 | Add-on ped model used as a replace: not built. | A109 | open |
| 20 | Streamed add-on peds: female verified (Lara, A114); male not yet tested in the game (same method, very likely works). Backlog: when a mod needs it (owner, 2026-12-18). | A111 | open |
| 21 | NIBSHDotNet: builds supported, relation to the managed SHVDN. | A112 | open |
| 22 | Co-op (RAGECOOP-V): client 1.5.4.7 runs on 3889 with the compatibility patch (A145, owner C1 2026-12-21: local and public server); model-hash sync and the two-player test still open (planned 2026-12-21 evening). Only if co-op ships in the first release. | A86–A88, A145 | open (C1 passed) |
| 23 | Add-on engine sounds: the RB26 sound name is checked by hash only (the `.rel` format is not documented to us); "put this sound on that car" not yet confirmed in the game. | A115 | open |
| 24 | Engine sound on a car closed the game while loading (S1); the sound pack now loads first (`order` 8, car packs unchanged). Cars with `FLAG_SPAWN_ON_TRAILER` still hang story mode with an add-on sound (S1c–S1e; cause not proven, strong sign). Today: those cars cannot get an add-on sound (greyed, explained). Possible fix (not tried, owner's yes first): drop the flag in GTAForge's copy when an add-on sound is put on the car, or find the real cause. Cars installed with their mod's own pack cannot get another sound yet. **Doubt (owner, 2026-12-18):** the game also fails to start at random without any add-on sound (item 1), so the trailer-flag and "xk cars" results may be chance; the block stays until item 1 is understood. **2026-12-19:** those hangs were seen with Superman V2 installed (release blocker 1); the block is switched off (`TRAILER_SOUND_BLOCK`) for one owner re-test (V10 on xk599xx, xkf40competizione, r820; two starts). Both load → block removed, A116 closed; a hang → block back on. | A115, A116 | closed (2026-12-19: owner re-test without Superman V2 passed, block removed, A116 V) |
| 29 | **GTAO Diamond Casino in SP 3.2 hangs the start on 3889** (owner test, 2026-12-20): black "Entering Online" screen; with Casino alone off the game loads. Not from GTAForge (all files installed as in the archive, A132). Known issue, unticked by default, "3889'da önerilmez". | A133 | open (known issue, explained to the user) | A Casino build that loads on 3889, or the cause shown in its code. |
| 30 | **Animation (`.ycd`) replacements stall the game on 3889** (owner test, 2026-12-20; rule 10): Faster Player Movement swaps `move_action@generic@core.ycd` (307 KB in the game, 22 KB in the mod) by name through LML. Far textures, the pause map, car spawns, entering cars and car collisions all stopped; with only this mod off everything came back. Closed: `.ycd` replacements are never installed (`replace_animation_refused`), the mod is a known issue (the Garage marks it even when disabled). Possible fix later: compare a replacement with the original the mod ships (its `BACKUP/`) and warn when it is far smaller (here 307 KB → 22 KB); find out which clips the game still needs from that dictionary. | A138 | closed (safe rule) |
| 31 | **A mod's new in-game web site stays blank** (owner test, 2026-12-20; rule 10): MEZKUI Surf's `www_mezkui_com` page is a name the game does not have; LML registers it but the game never loads it (the replaced Eyefind list works). Closed: such pages are left out, the report says the site will not open and the mod works in part (buying boards on the site). Possible fix later: find a documented way to add a scaleform web page (for example through a DLC pack's content), proven in a game test. | A142 | closed (safe rule) |
| 32 | **A script "compatible" by its API version still fails with "Method not found"** (owner test, 2026-12-20; rule 10): Simmy Motels Redux 2.1 targets API 3.6, which SHVDN 3.7.0 accepts, but it calls `Notification.PostTicker` returning `FeedPost`, an overload only newer (Enhanced) SHVDN builds have; the script dies in its constructor. Closed: a known issue, unticked by default. Possible fix later: read the assembly's member references (method name plus signature) and check each against the installed SHVDN's public API, warning on any that is missing. Version 2.0 of the mod was not available to test. | A143 | closed (safe rule) |
| 33 | **A story character's look cannot be changed by name** (owner tests 1 and 2, 2026-12-21; rule 10): Franklin's New Face V2 face texture was installed through LML under its own name and then as `player_one^<file>`; LML registered both, the game showed none of them on any texture variation, and no other ped changed. Closed: mods that change Michael's, Franklin's or Trevor's look are recognised and not installed, with a plain reason. Possible fix later: the same files may also live in later packs (`mppatchesng` / patchday DLCs with `player_one` folders) that override the base `x64v` copy, as other character mods' readmes say; that needs proof (the archives are encrypted, rule 4) and a pack-level replacement, tested in the game. | A144 | closed (safe rule) |
