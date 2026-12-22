# Roadmap — every kind of GTA V mod (owner request, 2026-12-01)

Goal: GTAForge installs **every kind** of GTA V Legacy story-mode mod by
drag and drop. This list follows the main categories of gta5-mods.com
(Vehicles, Paint Jobs, Weapons, Scripts, Player, Maps, Misc, Tools) and
says for each type: (a) supported now?, (b) milestone, (c) how it is
detected and where it goes (short). "LML" = an `lml/<name>/` folder with
`install.xml`, through the journal. Nothing for GTA Online or FiveM servers.

Status: ✅ done · 🧪 built, owner game test pending · ⏳ planned · ❓ needs an owner decision first. Today an
unknown type is shown as "Bilinmiyor" with its file tree and is never
installed without a manual mapping (A30).

## Vehicles

| Type | (a) | (b) | (c) Detection → target |
|---|---|---|---|
| Add-on car, ready `dlc.rpf` | ✅ | M2 | `setup2.xml` + `content.xml` + `vehicles.meta` → merged LML pack `gfvehNNN` |
| Add-on car, loose files (`stream/` + `data/`, also FiveM-style folders) | ✅ | M2 | `.yft`/`.ytd` + metas → merged pack (built with RPF-a) |
| Add-on car with 16 MiB+ resources | ✅ | M2 (A19) | own LML pack, unchanged |
| Add-on car another mod reads from (A35 exception) | ✅ | M4 | not merged, own LML pack with its own name |
| Replace car (`.yft`/`.ytd` with a game model's name) | ✅ | M5a | name equals a base model → LML `FileReplacement` |
| Vehicle tuning parts / mod kits for a game car | ⏳ | M5 | replace of the car's `_mods` archive / carcols → LML |
| Wheels / rims packs | ⏳ | M5 | `vehshare` / wheel `.ytd`/`.ydr` replace → LML |
| Handling-only mods (`handling.meta` edits) | ⏳ | M5 | a lone `handling.meta` for game cars → LML data replace |
| Vehicle megapacks (many add-ons in one archive) | ✅ | M2 | one claim per car, variant questions |
| Emergency lighting (ELS) cars | ✅ (lights: known issue) | M6.5 | car into our pack as usual + `<vcfroot>` `.xml` VCFs → `ELS/pack_default/<model>.xml` (journal, A127); needs ELS. Game test pending |
| Vehicle sounds (engine sound add-on packs, `.awc`/`.rel`) | ✅ (game test pending, A115) | M6 | audio-only dlc pack (or the `.oiv` holding it) → own LML pack; sound name read and checked (A115); Garage → Car sounds sets `audioNameHash` in GTAForge's merged packs, one transaction, undo in one step |
| Vehicle sound replace | ⏳ | M5 | game audio file names → LML `FileReplacement` |

## Paint Jobs

| Type | (a) | (b) | (c) |
|---|---|---|---|
| Livery for an add-on car | ⏳ | M5 | `.ytd` / `_sign_*` textures of an installed add-on → rebuild its pack |
| Livery / paint for a game car (texture replace) | ✅ | M5a | `.ytd` with a game model's name → LML `FileReplacement` |
| Livery that adds new paint colours (`carcols.meta`) | ⏳ | M5 | carcols data → LML data file |

## Weapons

| Type | (a) | (b) | (c) |
|---|---|---|---|
| Add-on weapon (`weapons.meta`, `weaponarchetypes.meta`, `.ydr`) | ⏳ | M6 | weapon metas in a dlc pack or loose → own LML pack |
| Weapon replace (model / texture) | ✅ | M5a | game weapon file names (`w_*.ydr`/`.ytd`) → LML `FileReplacement` |
| Weapon components / attachments | ⏳ | M6 | `weaponcomponents.meta` → with the add-on weapon |
| Weapon sounds | ⏳ | M5 | game audio names → LML `FileReplacement` |
| Weapon behaviour (`weapons.meta` edits for game weapons) | ⏳ | M5 | data replace → LML |

## Scripts

| Type | (a) | (b) | (c) |
|---|---|---|---|
| `.asi` plugins (Script Hook V) | ✅ | M3 | PE imports `ScriptHookV.dll` → game root, data folder (A34) |
| ScriptHookVDotNet scripts (`.dll`, `.cs`, `.vb`) | ✅ | M3 | .NET metadata → `scripts/`, SHVDN per build (A33) |
| Script libraries (LemonUI, NativeUI, iFruitAddon…) | ✅ | M3 | shared, ref-counted |
| Trainers (Menyoo, Simple Trainer, Enhanced Native Trainer) | ✅ | M3 | as `.asi` / SHVDN scripts + their folders |
| Gameplay scripts (heists, farms, jobs, police, fire, ambulance, businesses, properties) | ✅ | M3 | as above; script + map mods: M4 type C |
| RAGE Plugin Hook plugins (`Plugins/*.dll`) | ✅ | M6.5 | a `.dll` below `plugins/` → `plugins/` (journal, A120/A122); RPH recognised on Dependencies, never downloaded; the user's official archive installs unchanged. Game test passed (2026-12-20) |
| LSPDFR and its plugins / callouts (`Plugins/LSPDFR/`) | ✅ | M6.5 | `plugins/LSPD First Response.dll` + `lspdfr/`, callouts below `plugins/lspdfr/` (A120–A122); never downloaded or bundled; `XInput1_4.dll` only on the user's word. Game test passed (2026-12-20): on duty, both callout packs loaded; not with JulioNIB mods (A126) |
| LUA scripts (old LUA plugin) | ✅ explained | never (owner, 2026-12-01) | not installed; the report says "LUA desteklenmiyor" |
| Script data (`.ini`, `.xml` config next to scripts) | ✅ | M3 | with the script |
| Menyoo `.xml` placements | ✅ | M4 | `SpoonerPlacements` root → `menyooStuff/Spooner/` (A38); loaded once from Menyoo's menu |
| Map Editor `.xml` maps | ✅ | M4 | root `Map` → `scripts/AutoloadMaps/` (A38, folder from `MapEditor.dll`); needs Map Editor |
| Menyoo outfits | ⏳ | M5 | | detected, "Menyoo içinden yüklenir, şimdilik kurulmaz" |
| ASI loaders / Script Hook V itself, ScriptHookVDotNet itself | ✅ | M1 | Dependencies screen, sha256-checked, never from a mod archive |

## Player (peds, clothes, animations)

| Type | (a) | (b) | (c) |
|---|---|---|---|
| Add-on ped (`peds.meta`, `.ydd`/`.ytd`/`.yft`) | ✅ | M6 | loose models → own LML ped pack (A105 female, A106 male); streamed peds (`<model>/` component folder, A114, female entry awaiting game test) with alternative parts and Menyoo outfits |
| Ped replace (game ped name, e.g. `player_zero`) | ✅ | M5a | game ped file names → LML `FileReplacement` |
| Clothes for freemode / story characters (add-on clothing packs) | ⏳ | M6 | `.ymt` + component files in a dlc pack → own LML pack |
| Clothes replace (texture / model) | ⏳ | M5 | game component names → LML `FileReplacement` |
| EUP-style uniform packs | ⏳ | M6 | add-on clothing + its menu script; menu through M3 |
| Faces, hair, tattoos, overlays | ⏳ | M5 / M6 | replace → M5, add-on (`.ymt` overlays) → M6 |
| Animations (`.ycd` replace, add-on clip dictionaries) | ⏳ | M5 / M6 | replace → M5; add-on dicts used by scripts → M6 |

## Maps

| Type | (a) | (b) | (c) |
|---|---|---|---|
| Add-on map / props pack (`dlc.rpf`) | ✅ | M4 | map content in `content.xml` → own LML pack, never merged |
| MLO interior add-on | ✅ | M4 | as above (interior files) |
| House / garage mod (script + map) | ✅ | M4 | M3 handler + map handler, one mod |
| Loose `.ymap` / `.ytyp` | ✅ | M5d | a pack GTAForge builds (`dlc.rpf`, one overlay `RPF_FILE`, `<DlcRpf>`); new `.ymap` verified (M5d M2b); new `.ytyp` archetypes verified (M5d loose Pink Cage test, A79) |
| Map replacement (game map files, `x64*.rpf`) | ✅ | M5d | ready `dlc.rpf` that overlays game blocks: as shipped (verified, M1'); loose game-named `.ybn`: LML by name (verified, A77); loose game-named `.ymap`: into the built pack with overlay (verified, A79); a whole base archive such as `paths.rpf`: file by file (A80); block names: `crate::map_names` (A79); `hei_*` files warned (A78) |
| Map pack inside an `.oiv` (built from loose files) | ✅ | M4 | `assembly.xml` subset (A39) → pack built by GTAForge, own LML folder |
| Large map port (e.g. GTA IV city) | ✅ | M4.5 | M4.5a and M4.5b done (size, multi-part, store, links, encrypted packs by layout, layouts, Garage file groups); converter never run by GTAForge |
| Placements turned into our own `.ymap` | ⏳ | later | Menyoo / Map Editor `.xml` → a generated map pack, so no trainer is needed to load them (needs binary `.ymap` writing, clean-room) |
| Spatial overlap of two maps | ⏳ | later | needs binary `.ymap` reading |

## Misc

| Type | (a) | (b) | (c) |
|---|---|---|---|
| Graphics presets: ReShade (`dxgi.dll`/`d3d11.dll` + `.ini` + shaders) | ✅ | M5c | preset `.ini` → root, becomes the start preset; ReShade's own DLL → `ReShade.asi` with the End key (A72, A75); missing shaders and heavy effects in the report; never shaders |
| ENB (`d3d11.dll` + `enbseries/`) | ❌ | Backlog | does not work on Legacy 3889: the game loads `d3d11.dll` only from System32 (A73) |
| Visual overhauls (timecycle, visualsettings, weather; e.g. large packs) | ✅ | M6a | NaturalVision Evolved installs whole, with its optional add-ons (A96) and its own ReShade build (A92); verified T1–T5 |
| Texture packs (roads, HD textures, vegetation) | ⏳ | M5 | game texture names → LML `FileReplacement` |
| Sound replacements (gunshots, ambient, radio replace) | ⏳ | M5 | game audio names → LML `FileReplacement` |
| Add-on radio stations | ⏳ | M6 | audio dlc pack → own LML pack (+ script if it ships one) |
| Minimap / pause map textures | ✅ | M5d | the 13 `minimap*.ytd` names LML matched in round 1, one replace part `minimap`, by name (owner test passed) |
| Loading screens, HUD / fonts | ⏳ | M5 | frontend file names → LML `FileReplacement` |
| Traffic / population / spawn edits (`popgroups`, `vehiclemodelsets`) | ⏳ | M5 | data replace → LML |
| Limit adjusters (Heap Adjuster, Packfile Limit Adjuster), gameconfig | ✅ | M1 / M2 | Dependencies screen; gameconfig managed (A32) |
| `.oiv` packages (any type inside) | ⏳ | M6a ✅ (NVE) / M6 | `assembly.xml` read (public docs only) → mapped to our own plans; never run |
| Save games | explained only | never (owner, 2026-12-01) | not installed (target outside the game folder); the report explains it |
| GTAForge mod packs (`.gfpack`) | ✅ | M7a | manifest + sha256 (+ final model names for co-op) → one-click install |
| Story-mode co-op (RAGECOOP-V) | ⏳ | M7 | script mod, installed without running its installer; mod list comparison between two players; sync by model hash (A86–A88) |

## Tools

| Type | (a) | (b) | (c) |
|---|---|---|---|
| Modding tools (OpenIV, CodeWalker, editors, converters) | — | never | not mods: detected, "Bu bir araç, GTAForge kurmaz" |
| Mod loaders GTAForge relies on (LML) | ✅ | M1 | detected and guided, never installed (licence) |
| Runtimes (Script Hook V, SHVDN, RPH) | ✅ | M1 / M6.5 | Dependencies screen |

## Milestones (updated)

| | Scope |
|---|---|
| M4 | Maps, houses, garages, interiors (types A–C; D after the owner's test); A35 exception for cars other mods read from; F and Menyoo XML detected only |
| M4.5 | Large map port (GTA IV city) |
| M5 | ✅ **Done 2026-12-12.** Replace mods through LML `FileReplacement`: vehicles, liveries, weapons, peds, clothes, textures, sounds, visuals, HUD, map replacements; ReShade (ENB to backlog, A73). Types still marked ⏳ M5 in the tables above move to the rest of M6. **M5 final:** NaturalVision Evolved inspected (M5d §21–23); GTAForge refuses it correctly today and the report says why, by kind of step |
| M6a | ✅ **Done 2026-12-14.** NaturalVision Evolved install with its add-ons, own ReShade build, MSAA and settings handling (`docs/milestones/M6a.md`, A81–A96); owner tests T1–T5 passed |
| M4.5b | ✅ Closed 2026-12-14: engine works; Liberty City V Remix does not work with 3889 (known issue, heads-up before install) (`docs/milestones/M4.5b.md`) |
| M6 (rest) | ✅ **Closed 2026-12-18** (owner): add-on peds, weapons, engine sounds with "put this sound on that car" and the game's own sounds, Redux, `.oiv` Legacy/Enhanced, shaders (A117); `.oiv` data-file edits, streamed male peds, `.ycd` to the backlog |
| Stability | **Closed 2026-12-19**: cause of the failed starts found (Superman V2; unticked with a plain warning); doubtful results re-checked (A116 closed, Lara note); release blocker 1 closed |
| M6.5 | ✅ **Closed 2026-12-20** (`docs/milestones/M6.5.md`): RAGE Plugin Hook, LSPDFR and callout packs, ELS and ELS cars. Known issues explained to the user: LSPDFR + JulioNIB (A126), ELS lights on 3889 and RPH hangs (A127, A128). Note: a callout played to the end is checked in the owner's next LSPDFR game |
| Gap round | ✅ **Closed 2026-12-21 (owner)**, without GGX. Verified in the game: WebWheelV (with its cover), Redux preset (fixes the long-standing look), Garage "partly installed" summary, F7 key box, Offline Mod 1.0 → 3.0 update, Jailbreak / iFruitAddon2 update and "already installed" lines, Spawn Colors (patch mount left out, A141), streamed male add-on ped (kustomped2), LA Traffic (without its gameconfig). Closed by rule 10: GTAO Diamond Casino in SP (A132 / A133), ELS V2 lights (A133), Faster Movement / `.ycd` animations (A138), MEZKUI's own web site (A142), Simmy Motels Redux 2.1 (A143), story-character looks (A144). Waiting: GGX (ReShade add-on; looked at once the full add-on build is confirmed, in game Home → Add-ons tab), iFruitAddon2 4.0 with Enable All Interiors (when Offline Mod is on again). Lua script mods: not installed, the report says why (A131; the Lua loader is not on the test machine). Set aside: ParkourV (needs SHVDN Enhanced 3.9). Earlier plan: after M6.5, before M7 (owner, 2026-12-19): no common mod type left that GTAForge cannot install. Each closed with one game test once a sample mod comes: `.oiv` data-file edits, loose `default.fxc`, ped replace game test, streamed male add-on ped, `.ycd` animations outside a car folder, **ELS V2 (Beta), lcpdfr file 56001** (owner, 2026-12-20: written from scratch, may not need the old AdvancedHookV and may fix the 3889 light problem; tested 2026-12-20: siren and menu work, SFPD lights still off, closed by rule 10 as a known issue, A133; whether it really runs older ELS cars is to be checked from its own page and archive; links A123 / A127; sample read 2026-12-20: no AdvancedHookV, reads legacy VCFs from `ELSV2/vehicles/<model>.xml`, needs SHVDN 3.6+, cannot run with `ELS.asi`), **Lua script mods** (closed 2026-12-20 by local check, A131: old Lua loader, not recommended on 3889, not installed), **GTAO Diamond Casino in SP 3.x** (owner, 2026-12-20: kept the game from starting; local check found its dependencies present and versions fitting; closed 2026-12-20, A132 / A133: GTAForge now installs all its files; it still hangs the start on 3889, known issue, unticked by default), **traffic / density mods** (LA Traffic sample: whole-file `popcycle.dat`, `popgroups.ymt` and a full `gameconfig.xml` in `update.rpf`, plus a `.asi`; built 2026-12-20: the mod's gameconfig is left out, its manual / backup copies are lines under the package; game test later), `.ycd` candidate ParkourV 1 Alpha set aside (needs ScriptHookVDotNet 3.9 from the SHVDN Enhanced fork) |
| M7 | **`.gfpack` + Co-op** (owner, 2026-12-13; plan only, `docs/milestones/M7.md`): install RAGECOOP-V with GTAForge (does it run on 3889? A87); co-op mod set as `.gfpack` with the same model names on both PCs; compare two players' mod lists and complete them in one click; sync research done (by model hash, both PCs need the same add-on, A86). Test with two PCs |
| Community beta test | **With M7** (owner, 2026-12-21): the co-op feature ships labelled "experimental" until enough players have tested it |
| Mod profiles | **After M7, its own small stop** (owner, 2026-12-20; plan only): a profile = a saved on/off list of the installed mods (e.g. "Polis", "Süper kahraman", "Hepsi"). Profile picker above the Garage; before switching, show what changes ("3 mod kapanacak, 4 mod açılacak") and ask; the switch is the existing journal disable / enable in one batch, undoable; refused while the game runs. A newly installed mod joins the current profile and starts off in the others. Profiles are made by the user ("Şu anki durumu profil olarak kaydet"); no fixed ready-made profiles, but when GTAForge sees a known incompatibility (A126) it offers to make them from the user's own mods ("Senin için 'Polis' ve 'Süper kahraman' profillerini oluşturayım mı?"). A profile reminds how to start the game (Polis → RAGEPluginHook.exe). M7 link: a `.gfpack` can carry a profile so the friend gets the same on/off layout in one click; A121 holds (files whose licence forbids distribution never go in, only their link) |
| M8 | Polish and release |
| M9 | **Enhanced support** (owner, 2026-12-12; asked as "M8", numbered M9 because M8 is polish and release; starts only when Legacy is fully done; note only, no code). First step is research with sources current at that time: which mod types work on Enhanced unchanged (vehicles, maps, textures, sounds, handling), which need another install path or format, and which do not work (ASI / script mods built for Legacy). Goal: install file mods on Enhanced too; for script mods, suggest the Enhanced build when one exists, otherwise say plainly "Enhanced'de çalışmaz" |
| Backlog | **when a mod needs it** (owner, 2026-12-18): streamed male add-on peds (A111) and `.ycd` animations outside a car folder (A108); `.oiv` steps that edit inside a game data file (release blocker 25); loose `.fxc` shader files (A117); character replace: an add-on ped model as the player (A109, owner 2026-12-17); crash / problem mark in the Garage; Launcher 7002.1 hint; spatial map overlap; a "save game" note in the report (detect `SGTA5*` files); data files whose newest copy is in a patchday pack (A62); merge two mods' `handling.meta` (and similar) per entry, for users with hundreds of car mods (A64); entry-level data changes via LML `FileEntryReplacement` once the type names are confirmed (B4, A67); ENB presets, blocked on Legacy because the game loads `d3d11.dll` only from System32 (A73); NVE's `v_clouds.rpf` (NG-encrypted inside; no decryption, rule 4, owner 2026-12-13): only if another way is found (A91); **M5 final test done**: NaturalVision Evolved inspected and refused with a clear reason (2026-12-12); its install is M6a; **GTA 5 Redux moved to the M6 test** (owner, 2026-12-12): its `.oiv` has XML edit steps, which GTAForge refuses today, and no trustworthy source is confirmed (gta5redux.com claims v1.21 for 3889, but its authorship is unclear; ModDB has 1.3 from 2018). Test it with M6 `.oiv` XML support once a reliable source is clear |

## Next (owner, 2026-12-01)

| Priority | Item |
|---|---|
| ✅ M4 close | **Mod settings**: read a mod's settings files (`Settings.ini`, …); show settings the user should know about in the report and the Garage (e.g. New Families Hood ships door markers and blips off); change them with one button through the journal (undoable); the user's own edits are not drift and survive a mod update |
| ✅ M4 close (A41: owner data, Menyoo, readme; `.ymap` open) | **Location of map mods**: take the place from the `.ymap` or the script and show "Konum: X, Y, Z" in the Garage, so the user knows where to go |
| After M4 | **Dependency test with "Working Burger Shot"** (already in `docs/milestones/M2.md` backlog) |
| ✅ M4 close | **Known issues for map mods**: `compat::hashed_file` hashes only `.rpf` / `.asi` / `.dll`; the Interlagos entry in `data/known-issues.json` is keyed by its `.ymap` and matches only once map files (`.ymap`) are hashed too |
| After M5, research | **Collision auto-fix**: GTAForge repairs add-on tracks / maps that lost collision on b2545+ itself; first test mod: Interlagos (A39, A40) |

## Ideas after M8 (no code)

- **Legacy ↔ Enhanced co-op** (owner, 2026-12-21): players of both editions
  join the same co-op session with the same mod list. Online's split comes
  from Rockstar's servers; a co-op mod makes its own connection, so it may
  be possible in theory. Needs a co-op mod that runs on both editions
  (whether RAGECOOP supports Enhanced is checked during M7c and M8).
  GTAForge's part: the same mod list and model names on both sides. Can be
  tested with the same VM setup as M7c.
- **"Topluluk paketleri" (community packs)** (owner, 2026-12-22; after
  0.9.0-beta, idea only, no code): users share their pack lists inside the
  app, others find and open them.
  - Path: GTAForge → an API → Turso. The database key never goes into the
    app or the repo; only the API has it.
  - Only the `.gfpack` list is stored, never mod files. GTAForge does not
    download from the links in a pack (A121 stays valid).
  - Needed first: sign-in, deleting one's own pack, approval and reporting,
    a list of allowed sites for links, rate limits, a privacy policy.
