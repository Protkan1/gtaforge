# T3 — Same car as loose files through LML · PASS (2026-11-29)

## Setup

- Same game state as T2. The T2 folder `lml\avantcps\` was moved out of the
  game folder first, so the model is not loaded twice.
- Files were taken from the LEGACY `dlc.rpf` with GTAForge's own reader
  (`rpftool extract`), not with OpenIV.
- Added to the game folder, `lml\avantcps_loose\`:
  - `stream\avantcps.yft`, `stream\avantcps_hi.yft`, `stream\avantcps.ytd`
    (resources, byte-identical to the ones inside the pack's `vehicles.rpf`)
  - `data\vehicles.meta`, `data\handling.meta`, `data\carvariations.meta`,
    `data\vehiclelayouts.meta`
  - `install.xml`:

```xml
<?xml version="1.0" encoding="utf-8"?>
<EasyInstall>
  <Name>avantcps loose (GTAForge T3)</Name>
  <Author>GTAForge test</Author>
  <Version>1.0</Version>
  <Addons>
    <Addon name="avantcps_loose">
      <StreamingFiles>stream</StreamingFiles>
      <DataFiles>data</DataFiles>
    </Addon>
  </Addons>
</EasyInstall>
```

  `shop_vehicle.meta` and `dlctext.meta` were left out on purpose (not
  needed to spawn; the text file they point to does not exist).

## Result

- Owner: spawned with Menyoo (`avantcps`); look, textures and brake lights
  correct; no crash. Driving feel: the same as in T2.
- Name shown at the bottom right: **", SUVs"**. Make and model are empty,
  only the class text appears, because the pack has no text for its
  `gameName`/`vehicleMakeName` labels (see T2).
- `ModManager.log`: LML found the 3 streaming and 4 data files and added
  each of them; no warnings.
- `vfs.log`: LML took every data-file type from the file name (handling,
  vehicle layouts, vehicle metadata, vehicle variations) and queued the
  three resources as streaming files. No warnings or errors from the mod.
- `lml\mods.xml` still lists the T2 mod (`avantcps`) after its folder was
  removed. LML does not prune entries for missing folders; the stale entry
  caused no error. GTAForge must clean up `mods.xml` itself on uninstall.

**T3 passes.** Loose add-on cars work through LML with `<StreamingFiles>`
and `<DataFiles>`, with no `dlc.rpf` at all.

Process note: after the owner reported the game closed, `GTA5.exe` and
`PlayGTAV.exe` were still running (game window still open). Nothing was
written to the game folder until both were gone. GTAForge's
`ensure_game_closed` check is needed for exactly this case.
