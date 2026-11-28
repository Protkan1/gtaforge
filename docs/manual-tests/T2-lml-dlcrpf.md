# T2 — Add-on `dlc.rpf` through LML `<DlcRpf>` · PASS (2026-11-29)

Also answers **T5**: no `OpenIV.asi` was installed during this test.

## Setup

- Game: Legacy 1.0.3889.0, Steam, Story Mode. LML from T1. No `mods\`
  folder, no `OpenIV.asi` (confirmed by the owner with OpenIV's ASI Manager:
  ASI Loader installed, OpenIV.ASI not installed).
- Car: "RS 4 Avant Competition Plus" add-on (gta5-mods), **LEGACY** folder
  only, spawn name `avantcps`. Its `dlc.rpf` is OPEN (header tag
  `0x4E45504F`), 53 521 920 bytes, sha256
  `a1b50b595def0f1f4d69be3262362e1b2056f93fdf78c4356da4a9366f5ffd3d`.
  Used only locally; the mod's terms forbid re-uploading. Not in the repo.
- Added to the game folder:
  - `lml\avantcps\dlc.rpf` (unchanged copy)
  - `lml\avantcps\install.xml`:

```xml
<?xml version="1.0" encoding="utf-8"?>
<EasyInstall>
  <Name>avantcps (GTAForge T2)</Name>
  <Author>GTAForge test</Author>
  <Version>1.0</Version>
  <Addons>
    <Addon name="avantcps">
      <DlcRpf>dlc.rpf</DlcRpf>
    </Addon>
  </Addons>
</EasyInstall>
```

## Result

- Owner: spawned with Menyoo by model name `avantcps`; model, textures and
  lights correct; no crash.
- `update\update.rpf` unchanged: sha256
  `913a335314b4c3c616397782e4175d6a3cf217219750cb9b457b4a781a73ddc0`,
  2 014 193 664 bytes, before and after. `dlclist.xml` was never touched.
- **LML finds mods by itself**: on start it parsed
  `lml\avantcps\install.xml` and added the mod to `lml\mods.xml`
  (`<Mod folder="avantcps">`, `Enabled=true`, and a `<LoadOrder>` entry). No
  manual `mods.xml` edit is needed.
- `vfs.log`: LML loaded the pack as an extra DLC from `lml\avantcps\`,
  opened its `dlc.rpf` and mounted its `handling.meta`. Two warnings come
  from the mod itself: its `content.xml` lists `carcols.meta` and
  `x64/data/lang/americandlc.rpf`, which are not in the pack.

**T2 passes. T5 answered: LML loads a user-made OPEN `dlc.rpf` without
OpenIV.asi** (contrary to the author comment quoted in `docs/rpf-options.md`).

## Owner's questions, answered from the pack (read with `rpftool extract`)

| Question | Field in `common/data/levels/gta5/vehicles.meta` | Conclusion |
|---|---|---|
| Display name | `gameName` = `avantcps`, `vehicleMakeName` = `avantcps` | The pack has no text for these labels: `dlctext.meta` says `hasGlobalTextFile=true`, but the referenced `americandlc.rpf` is missing (LML warns). The game cannot show "Audi RS 4". What it shows instead is to be checked in the game (open). |
| Engine sound | `audioNameHash` = `turismor` | The mod reuses the base-game Turismo R sound. From the mod, not an install problem. |
| Class / maker in Menyoo | `vehicleClass` = `VC_SUV`, `vehicleMakeName` = `avantcps` | Both come from the mod. |
| No preview image in Menyoo | — | Expected for add-on cars (Menyoo ships images for base-game cars only). |

Note for GTAForge's report screen: "label without text", "content.xml lists
a file the pack does not contain" and "reused base-game audio" are cheap,
useful warnings to show before install.
