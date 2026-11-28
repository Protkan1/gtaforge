# T1 — Install LML on Legacy · PASS (2026-11-28)

Test plan: `docs/rpf-options.md` T1. Run by the owner in the game; the file
work and log checks were done by the Claude session.

## Setup

- Game: GTA V **Legacy**, Steam (appid 271590), build 3889, Story Mode.
- Before the test the root already had: `dinput8.dll` (Alexander Blade ASI
  loader, 2015 build), `ScriptHookV.dll`, `Menyoo.asi`, `NativeTrainer.asi`.
  No `mods\` folder, no `OpenIV.asi`.
- Backup of every root `.asi`/`.dll` before any change:
  `<BACKUP_DIR>\legacy-2026-11-28\root\` (+ `root-sha256.txt`).
- Download: `lml_beta_0414.zip`, sha256
  `dcfd796079b202f0cd12362244c8af6e8f2d8a90e50095fdbdd8060ebc815dfb`,
  5 308 533 bytes, from the LCPDFR page (pinned in `data/dependencies.json`).
  The zip holds `ModLoader\` (goes into the game root), `ModManager\` (an
  optional WPF UI, `ModManager.UI.exe`, "can be anywhere"), `license.txt`,
  `readme.txt`.

## Files added to the game root (from `ModLoader\`)

| File | sha256 |
|---|---|
| `version.dll` | `bc5e691f41729df02e3d777f7dd1937dfa1c62e763fa58c8084a944e3cdc47a7` |
| `vfs.dll` | `64e6ff24bcd56e398957b54a994b95b9fc9464e18f43321f57dca15c7419641a` |
| `EasyHookPatch.dll` | `4a4cbce1efc158739da9d310362fe0365a3c8cec6d57f264a0dbe4722f1fec38` |
| `ModManager.Core.dll` | `a7c76ef0cbf49f0ac9ba657d7314c5945817573f7249c717cbaa6f0cf643f996` |
| `ModManager.NativeInterop.dll` | `9ba96b8d9df870e94ff6acb5c9a18403f4d09fd014d5d5e54d0674c2738efd0f` |
| `NLog.dll` | `a1e0d80c512ce3bff6295b886c14b5ce72c21a7aa87168a49f7ed8324a309591` |
| `Microsoft.Extensions.FileSystemGlobbing.dll` | `fc4c05b3c4fee5346fd1826b29ebba8518c665f49b228085d2a70e143e68bf8b` |
| `lml\` (empty folder) | — |

No existing file was overwritten. The ModManager UI was not copied or run.

## How LML launches

- **Automatically with the game**, through `version.dll` (a proxy DLL the
  game loads from its own folder). No launcher, no RAGE Plugin Hook, not an
  ASI. The readme: removing or renaming `version.dll` disables LML.
- It does not depend on the ASI loader: `asiloader.log` lists only
  Menyoo/NativeTrainer.

## Files LML created at runtime

`vfs.log` (~600 KB, trace level), `ModManager.log`, `EasyHook.log`,
`lml\mods.xml` (`<ModsManager/>`, empty mod list).

## Result

- Owner: game started from Steam, Story Mode (Franklin) reached, walked
  around, no crash. Load time about 30–40 s. No LML text on screen.
- `vfs.log`: LML 0.4.9692 reported its version, installed its hooks and
  started its mod manager, then the game's normal packfile mounts followed.
  Two warnings, both about a missing base-game file
  (`dlc_patchday27NG` `weaponArchetypes.meta`); no errors.
- `ModManager.log`: parsed `lml\mods.xml`, no mods, no errors.

**T1 passes.** Answers the open "how is it launched" row in
`docs/rpf-options.md` and the file-layout part of A13.
