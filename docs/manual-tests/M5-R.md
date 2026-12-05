# M5 R1–R4 — LML replacement tests (owner, before any M5 code)

Why: the LML `<FileReplacement>` details in `docs/milestones/M5.md` section 2
come from wiki excerpts and are **not verified**. These four tests decide how
GTAForge writes replacements (A50, A52, A53, A56). GTAForge is not used here:
the `lml\` folders are made by hand, so nothing depends on our code.

Before: game closed; back up nothing in the game (only new `lml\<folder>`s
are added, and deleting them undoes everything). After each test delete the
test folder(s) from `<GAME_DIR>\lml\`. LML writes its log in the game
folder (as in T1–T4); look there for each replacement line.

## Test mods (download to `<WORK_DIR>\m5\`, all checked online 2026-12-05)

| # | Mod (gta5-mods.com) | Size | Replaces | Used in |
|---|---|---|---|---|
| 1 | Surfer3 "Smoke on the Water" for Pony2 [Replace] 1.0 — https://www.gta5-mods.com/vehicles/replace-poney2-sotw-business-with-surfer3 | 12.8 MB | vehicle `pony2`, 3 files; the page puts them in the **base** `x64e.rpf/levels/gta5/vehicles.rpf` | R1 |
| 2 | The Division MPX [Replace] v1.0.1 — https://www.gta5-mods.com/weapons/the-division-mpx-replace | 6.17 MB | SMG Mk II; the page puts it **only** in `patchday8ng/…/weapons.rpf` | R1 |
| 3 | Generic SWAT Ped [Replace \| LODs] 1.1 — https://www.gta5-mods.com/player/generic-swat-ped | 135 MB (the only ped that tests this case; no small one found) | SWAT ped `s_m_y_swat_01`; the page names **two** places: base `componentpeds_s_m_y.rpf` and a newer copy in `patchday22ng` | R2 |
| 4 | Natural Vehicle Dynamics Realistic Handling 1.04 — https://www.gta5-mods.com/vehicles/natual-vehicle-dynamics-realistic-handling-mod | 54 KB | whole `update.rpf\common\data\handling.meta`, from 2019 (old build: A53) | R3, R4 |

## The install.xml

Same structure as the gameconfig package LML loaded in T4. For each test
make `<GAME_DIR>\lml\<folder>\install.xml` (UTF-8) and put the mod's files
in `<GAME_DIR>\lml\<folder>\files\`. One `<FileReplacement>` per file:

```xml
<?xml version="1.0" encoding="utf-8"?>
<EasyInstall>
  <Name>R1 test</Name>
  <Author>test</Author>
  <Version>1</Version>
  <ResourceGroups>
    <ResourceGroup name="R1 test" scriptName="r1group">
      <Description>test</Description>
      <Resources>
        <Resource>r1</Resource>
      </Resources>
    </ResourceGroup>
  </ResourceGroups>
  <Resources>
    <Resource name="R1" scriptName="r1">
      <FileReplacement>
        <FilePath>files/pony2.yft</FilePath>
      </FileReplacement>
      <!-- one block per file -->
    </Resource>
  </Resources>
</EasyInstall>
```

"Name only" = `<FilePath>` without `<GamePath>`: LML is said to find the game
file by the file's name (not verified). If LML ignores such a block (log), write
down what the log says and stop; Claude finds the correct form.

## Steps

| # | Do | Write down |
|---|---|---|
| R1 | `lml\r1\`: the 3 Pony2 files and the MPX files, name only. Start the game, spawn `pony2` (Menyoo) and take the SMG Mk II | Is the Pony2 the Surfer3 model? Is the SMG Mk II the MPX? What the LML log says for each file |
| R2 | `lml\r2\`: the SWAT files (the main set, not "Optional"), name only. Start, spawn `s_m_y_swat_01` (Menyoo → Spawn Ped) or get a 4-star wanted level | New SWAT model, old one, or a mix (body new, head old…)? Log lines. This tells whether a name-only replace hits the newer patchday copy |
| R4 | `lml\r4\`: the mod's `handling.meta`, with `<GamePath>update:/common/data/handling.meta</GamePath>` above its `<FilePath>`. Start, drive a car the mod changed (e.g. Adder) and one from a newer DLC (e.g. a 2021+ car) | Does the Adder drive differently? Do the newer DLC cars still spawn and drive, or crash / are missing (old-build file)? Log lines |
| R3 | Keep `r4`. Copy it to `lml\r3b\`, in its `handling.meta` find `<handlingName>ADDER</handlingName>` and set its `fInitialDriveMaxFlatVel value` to `20.000000` (very slow). Start, drive the Adder. Then, in `lml\mods.xml`, swap the order of the two entries and start again | Which file wins in each order (normal or very slow Adder)? This documents LML; GTAForge will not rely on it (A52) |

Finally delete `r1`, `r2`, `r3b`, `r4` from `lml\` (and their lines from
`mods.xml` if LML added any), start once: everything vanilla.

## How it was run (2026-12-05)

The owner asked Claude to prepare the folders. Claude made four LML folders
by hand (outside GTAForge): `zz_m5_r1` (Pony2 + MPX, name only), `zz_m5_r2`
(SWAT, name only), `zz_m5_r3a` (the mod's `handling.meta`) and `zz_m5_r3b`
(the same file with the Adder's `fInitialDriveMaxFlatVel` 350 -> 20), all
with `<FilePath>replace/<file></FilePath>` (name only) or, for
`handling.meta`, `<GamePath>update:/common/data/handling.meta</GamePath>`.
They were added to `lml\mods.xml` (`<Mods>` and `<LoadOrder>`) after a
backup of that file. R4 was folded into R3 (both use the whole
`handling.meta`), so two game sessions were enough. Afterwards the folders
were removed and `mods.xml` restored byte for byte.

## Results

| # | Result |
|---|---|
| R1 | PASS. Pony2 (in the base archive) shows the Surfer3 model. MPX (SMG Mk II): hard to see in game (Menyoo's livery), but LML's log registers all five files as the replacement of `w_sb_smgmk2*` right after the game mounts the newest copy's `weapons.rpf` (a later update pack, not `patchday8ng`) |
| R2 | PASS. The SWAT ped (base archive plus a newer patchday copy) is the new model, nothing mixed. **A name-only replacement hits whichever copy the game uses** (LML registers it as the streaming file of that name, whatever archive it is in) |
| R3 | **The mod later in `<LoadOrder>` wins.** Run 1 (r3a, r3b): Adder very slow (r3b); LML logs a warning that the game path is already in the list and that it overwrites it from the later mod. Run 2 (r3b, r3a): Adder normal (r3a). Order changed by editing `mods.xml` while the game was closed; LML kept the order |
| R4 | PASS. The whole 2019 `handling.meta` via `update:/common/data/handling.meta` is used as the base handling file; a 2021 DLC car (Jester Classic) spawns and drives normally, because DLC packs mount their own handling files afterwards |

Not seen: a crash, a missing model, an LML error.
