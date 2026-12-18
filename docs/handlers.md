# Detection engine and handlers

How GTAForge recognises what is inside a mod (M2). Code:
`crates/gtaforge-core/src/engine.rs`, `handlers/`.

## Flow

```
archive / folder ─► intake (unpack, limits) ─► ModTree (files + sniffed kinds)
   ─► every Handler::detect(tree) ─► claims ─► resolver ─► Analysis (report)
```

- **Handlers prove, they do not guess.** A handler claims only files it
  can explain. Everything else is `unclaimed` and is never installed unless
  the user maps it by hand (mapping screen, A30).
- A **claim** carries: the files it installs, `ignored` files (with a
  reason), a `score` (0–100; below 70 the user must check, `CONFIDENT`),
  `evidence`, `warnings` (real problems), `infos` (neutral facts, A29), an
  optional `question` (e.g. which variant), an optional `blocker` (cannot
  be installed, e.g. an encrypted pack) and handler `detail`.
- Notes are **codes with arguments**; the UI translates them
  (`report.<kind>.<code>` in `i18n/locales`).
- The **resolver** reports files claimed twice (`overlaps`), files nobody
  claimed, author notes (`readme`, `install.txt`, shown, never acted on) and
  extras (pictures).

## Answers

The user's answers are stored per mod id (`answers.rs`, table
`mod_answer`) and applied on every analysis, so a re-install does not ask
again:

| Key | Value | Used by |
|---|---|---|
| `variant:<group>` | chosen variant folder | `handlers::with_answers` → `VehicleHandler::choices` |
| `conflict:<kind>:<value>` | `skip` or `rename:<name>` | conflicts in the report and the install |
| `map:<file>` | `root` or `scripts` | manual mappings (`mod_install::MapTarget`) |

## Vehicle handler (`handlers/vehicle.rs`)

- Add-on packs (`dlc.rpf`, OPEN only; NG/AES packs are blocked with an
  explanation) and loose cars (`.yft`/`.ytd` with `vehicles.meta`).
- Reads `setup2.xml`, `content.xml`, `vehicles.meta`, `handling.meta`,
  `carvariations.meta`, `carcols.meta`; counts handling items for the limit
  advisor; flags resources of 16 MiB or more (A19 rule: installed as
  shipped, in a folder of their own).
- Variants: FiveM (`fxmanifest.lua`), `Replace` and Enhanced copies are
  ignored; the shallowest add-on copy wins; equal copies raise a
  `choose_variant` question.
- Warnings: missing model / `_hi` LOD / content files, broken XML
  (tolerated), no name text, no vehicle models, an engine sound that is
  neither in the mod nor a base-game car. Information: a base-game engine
  sound, a large resource installed separately.

## Script handler (`handlers/script.rs`, M3 3.2)

Proof from the files (`pe_facts`), never from names alone:

| Found | Kind | Runtime | Target |
|---|---|---|---|
| `.asi` importing `ScriptHookV.dll` | `scriptAsi` | Script Hook V (needs `scripthookv`) | game folder |
| other `.asi` | `scriptAsi` | ASI loader (needs `asi-loader`) | game folder |
| .NET DLL referencing `ScriptHookVDotNet3` / `…2` | `scriptDotNet` | SHVDN 3 / 2 (needs `scripthookv`, `shvdn`) | `scripts\`, path below the mod's `scripts` folder kept |
| such a DLL that is LemonUI / NativeUI, or referenced by another script of the mod | `scriptLibrary` | as above | `scripts\` |
| `.cs` / `.vb` with `using GTA` | `scriptDotNet` (score 60) | SHVDN source | `scripts\` |

- Config of a script: same file name with `.ini`/`.xml`/`.json`/`.cfg`,
  or any config file in a folder that holds only that script
  (`MPMenu.ini` next to `MPMenu_Legacy.dll`); a data folder named like the
  script (`scripts/MyMod/…`) goes with it.
- Left out with a reason: folders for GTA V Enhanced; assemblies without
  an SHVDN reference (RAGE Plugin Hook, FiveM, alt:V, RageMP, …) and the
  files of their folders; `.pdb`; a library's `.xml` API docs; NuGet
  packages and "for developers" folders.
- Two copies that install the same main file (e.g. "SHVDN v2" / "v3"
  folders) are a `choose_variant` question, answer key
  `variant:script:<target>`.
- Notes: `library_needed` (a referenced UI library that the mod does not
  bring), `shvdn2_api`, `source_api_unknown`; LUA files give the mod-level
  note `lua_unsupported` (`Handler::notes`) and stay unrecognised, so they
  can still be mapped by hand (owner answer 5).
- Checks against the game (3.4, `script_check`): a target of an installed
  GTAForge mod → blocker `taken_by_installed`; the same target twice in a
  batch → `same_target`; files that exist and that GTAForge did not write
  → question `foreign:<target>` (keep, default / replace: backed up, put
  back on removal); a foreign copy of a library → `library_present`, used
  as it is.
- Install (3.5): script parts are file parts (`installed_part.kind`);
  shared library files are written once and every mod that ships or needs
  them is recorded in `shared_file`; the file goes with its last user.

## Map handler (`handlers/map.rs`, M4)

- A ready `dlc.rpf` with `.ymap` or `.ytyp` files (also in nested archives)
  is a **map pack** (`PartKind::MapAddon`, `PartDetail::Map`). The vehicle
  handler leaves such packs alone, even when they also register cars
  (info `map_with_vehicles`).
- Facts: `nameHash`, `deviceName`, counts of placements, archetypes,
  collisions, models, textures, archives, packs it reads from (A35).
- Install: the pack unchanged as `lml/gtaforge_<name>/` with `<DlcRpf>`,
  never merged (`mod_install::own_pack`). Its name must be unique: the
  `packName` conflict covers map packs, packs installed under their own
  name and the game's own `dlcpacks` folder names (owner "GTA V").
- Variants: two packs with one name in different folders are one group;
  the shallower one wins, equal depth asks (`variant:map:<name>`). FiveM
  copies (`variant_roots`) are ignored with a reason.
- Menyoo placements (`SpoonerPlacements`) are a `MenyooPlacement` part:
  `menyooStuff/Spooner/<file>` (A38), needs Menyoo, never replaces a file
  GTAForge did not write (`script_check::annotate`).
- OIV packages whose only steps build `update\x64\dlcpacks\<name>\dlc.rpf`
  (and list it in `dlclist.xml`) become a map pack GTAForge builds
  (`MapDetail::build`, `build_oiv_pack`, A39); other steps block.
- **`oiv` (M6a)** takes a whole OIV install package (`oiv.rs` reads
  `assembly.xml`) when the replace and map handlers do not: one claim of
  kind `OivPackage`, all its files, detail `PartDetail::Oiv`. New packs →
  own LML folders with `<DlcRpf>` (A81); `dlclist.xml` inserts → only
  counted; `update.rpf` files → LML replace with game path; files of other
  archives → by name, only when the name is unique (A85); whole `*.rpf`
  replacements → file by file (A80); root files → game root, existing ones
  kept, subfolders as A34 data folders, `.bin` next to its `.asi` (A85);
  deletes → set aside; audio archives → skipped (A84). XML edit steps,
  text edits other than `dlclist.xml` and nested game archives block the
  package (`oiv_skip_*`). Folders named `Uninstall…` are never used;
  folders under `Optional…` are listed for a later step. Other files of
  the mod next to the package get `oiv_companion_later`.
- Not installed, explained as mod notes: loose map files under a folder
  named like a game archive, or with a readme naming `x64?.rpf`
  (`map_replacement`, M5); other loose map files (`loose_map_wait`, after
  the owner's test); Map Editor maps (`map_editor_map`, A38).
- A35 exception: a car pack whose name another mod reads from
  (`dlc_<name>:/`) is installed unchanged under its own name, not merged.

### Loose map files (M5d, A79)

`crate::map_names` holds the area prefixes of the base map blocks
(`hw1`, `id2`, …, from LML's log of the archives the game opens). Loose
files outside packs, `.oiv` folders and server builds (FiveM, alt:V,
RageMP: `variant_fivem` / `variant_server`):

- `.ybn` named after a block (after an optional `hei_` / `hi@`): a replace
  part, category `map`, LML `<FileReplacement>` by name (A77);
- `.ymap`, `.ytyp`, other `.ybn`, and `.ydr`/`.ydd`/`.yft`/`.ytd` next to a
  placement (not base vehicle / weapon / ped names): one pack GTAForge
  builds (`MapDetail.generated`, `gfmap_<first placement>_<6 hex>`), files
  in `x64/levels/gta5/<name>.rpf`, generated `content.xml` (one overlay
  `RPF_FILE`, enabled in `GROUP_STARTUP`) and `setup2.xml`; checked with
  `verify_built_pack` before install. Note: `map_loose_built`; blocker
  `map_loose_duplicate`. Game-named `.ymap` and new `.ytyp` this way are
  verified (A79);
- collision files alone, not named after a block: `loose_map_wait`.

`hei_*` map files get the warning `map_online_variant` (loose) or
`map_online_variant_count` (inside a pack), never a lower score (A78).
`water.xml` (root `WaterData`) is a data file at
`update:/common/data/levels/gta5/water.xml` (M5d M3).

## Replace handler (`handlers/replace.rs`, M5a)

Claims loose resources (RSC7 header) whose **file name** is the name of a
base-game model on the name lists (`data/vanilla-*.json`, `crate::vanilla`),
or that name with a known suffix: vehicles `<m>.yft/.ytd`, `<m>_hi.yft`,
`<m>+hi.ytd`; weapons `<m>.ydr/.ytd`, `<m>_hi.ydr`, attachments
`<m>_<part>.ydr/.ytd`; peds `<m>.yft/.ydd/.ytd/.ymt`, props `<m>_p.ydd/.ytd`.
One claim per (category, model), score 90, evidence `replace_name`, needs
LML. Vehicle files are left to the vehicle handler when the mod also has an
add-on car (its `[Replace]` folder is the other variant). When the same game
file is in several folders, the folder with most of the model's files wins;
a tie asks `choose_replace_copy` (answer `variant:replace:<model>`), the
other copies are ignored (`variant_other_copy`). Ped component files
(`jbib_000_u.ydd` in a folder named like a ped) are not claimed: the mod
note `ped_components_unsupported` says so.

Install (`replace_install.rs`, `mod_install`): one LML folder per part,
`lml/gtaforge_rep_<model>`, files in `replace/<game file>`, a name-only
`<FileReplacement>` per file (verified A58). Each part gets a priority
(`replace_part`, DB v11); GTAForge's replace folders are kept at the end of
`<LoadOrder>` in `lml/mods.xml` in ascending priority, so the highest wins
(A58: the later mod wins). A new part gets the next priority (it wins) unless
the user answers "keep the installed one" (`variant:replace:<model>:winner`
= `keep`): then it goes below the lowest installed part it conflicts with.
Within one batch the later mod wins. In the Garage each replace mod's card
shows a badge ("Oyun dosyasını değiştiriyor: <model> (<kind>)"); when
another mod replaces the same model it turns into a conflict line:
"Oyunda bu kullanılıyor", or "Devre dışı — bunun yerine <mod> kullanılıyor"
with "Bunu kullan" (also "Oyunda bunu kullan" in the card's menu; wording
A76),
which gives that part the top priority and rewrites `mods.xml` through the
journal. Removing a mod
prunes its entries; the next one in the order is used again.

## Sound handler (`handlers/sound.rs`, M6, A115)

A ready `dlc.rpf` whose `content.xml` lists only `AUDIO_…` data files (one
of them `AUDIO_GAMEDATA`) is an add-on sound pack (`soundAddon`). It is
installed unchanged in its own LML folder, like a weapon pack; the vehicle
handler leaves it. Its sound names come from `sound_facts` in `map.rs`:
the pack's `nameHash` and the stem of each `<stem>_game.dat`, each kept
only when its joaat hash is in the bytes of that game data file. A sound
pack inside an `.oiv` package stays the OIV handler's; it reports the
same names (`sound_name`). The mod's other copies of the sound files
(FiveM resource, documentation) are ignored with `sound_copy_unused`.
Installed parts record each sound as a `sound` change; cars get theirs
as an `audio` change (`crate::vehicle_sound`, `mod_install::car_sounds`).

## Adding a handler (M3+)

1. Implement `Handler` (`id`, `detect`); return claims only for files you
   can prove.
2. Add a `PartDetail` variant if the install needs handler facts.
3. Register it in `handlers::with_answers`.
4. Tests on fixtures built in code (no real mods in the repo).
5. Map the claim to a `journal::Plan` in the install step; never write the
   game folder any other way.
