# M3 — test archives (recorded 2026-11-30, not installed yet)

Downloaded by the owner to `<DOWNLOADS_DIR>`; they stay outside the repo.
Analysed by Claude with GTAForge's own intake and detection (`stress
analyse`, unpacked into a scratch folder) and .NET metadata read without
loading or running any code (reflection-only). Nothing was installed.

| File | Size (bytes) | sha256 | Source page |
|---|---|---|---|
| `0cf657-TrainerV.rar` | 4 532 683 | `a9c5c829e15008da059c9d5971f238eb14fcf24355e3c2430dc61b4b31165bf1` | https://www.gta5-mods.com/scripts/simple-trainer-for-gtav |
| `b5c98a-SimplePoliceMenu [v2.0].rar` | 1 837 729 | `9ab27595cd6c332b93544cff351b9323cb542527513f3879c12d033326372ac4` | https://www.gta5-mods.com/scripts/simplepolicemenu-singleplayer-lspdfr |
| `65ad47-MPMenu 3.1.1.zip` | 22 820 | `79981dddb49e9a9f4719008e57fe6a67afcbfa9970bc6b9a0b506e86fcc00fb5` | https://www.gta5-mods.com/scripts/enable-mp-maps |
| `937e7f-LemonUI.zip` | 1 403 792 | `ef95724eaa3389f02d44a4c87bd9b21e4626ebf34201167b0abeba84ef810ed6` | https://www.gta5-mods.com/tools/lemonui (project: https://github.com/LemonUIbyLemon/LemonUI) |

## What is inside

**Simple Trainer for GTA V 18.4** (sjaak327)
- `TrainerV.asi` (native, 27 MB, file version 18.4.0.0; its text names
  `ScriptHookV.dll`), `trainerv.ini`, `changes.txt`, `reference.txt`,
  `readme.docx`.
- Needs Script Hook V. Targets: `.asi` and `.ini` → game folder.
- Compatibility hint: the changelog of 18.x adds content of game updates
  up to 2026 and fixes for "the latest patch". Whether 18.4 still works on
  Legacy 3889 is not known; a good first case for the compatibility
  design (`docs/compatibility.md`).

**Simple Police Menu 2.0 [BETA]**
- `scripts/SimplePoliceMenu.dll` (+ `.ini`, `.pdb`), readmes, screenshots.
- .NET Framework 4.8 assembly; references **ScriptHookVDotNet3 3.6.0.0**
  and **LemonUI.SHVDN3 2.2.0.0**. LemonUI is not included.
- The mod page lists the SHVDN nightly; the assembly itself only asks for
  SHVDN 3.6, so the stable release may be enough. M3 reads the reference
  (owner answer 3) and tells which is the case.
- Layout: the archive already has a `scripts\` folder (install text says
  "drag the scripts folder into the GTA folder").

**MP Map Menu (Enable MP Maps) 3.1.1** (readme says v3.0)
- `Legacy/MPMenu_Legacy.dll` + `MPMenu.ini`, `Enhanced/MPMenu_Enhanced.dll`
  + `MPMenu.ini`, `Read Me.txt`. The DLLs sit at the variant root; the
  readme says they belong in `scripts\`.
- Legacy build references **ScriptHookVDotNet3 3.7.0.166** and
  LemonUI.SHVDN3 2.2.0.0. 3.7.x is newer than the last stable SHVDN
  (3.6.0), so this one needs the **nightly** (owner answer 3 path).
- Enhanced build references ScriptHookVDotNet3 3.9.0.0 (SHVDN Enhanced);
  must be ignored on Legacy, like Enhanced car folders.

**LemonUI 2.2.0**
- One folder per platform: `SHVDN3/LemonUI.SHVDN3.dll` is the one for
  story-mode SHVDN 3 (references ScriptHookVDotNet3 3.6.0.0);
  `SHVDNC/`, `RPH/`, `FiveM/`, `AltV/`, `RageMP/` and `FOR DEVELOPERS/`
  (NuGet packages) are not for us and must be ignored.

## Test machine state (Legacy 3889)

- Script Hook V present, file version 3889.0.1158.13 (matches the build).
- `Menyoo.asi` and `menyooStuff\` installed by hand; `NativeTrainer.asi`
  (the sample trainer that comes with Script Hook V) present.
- No ScriptHookVDotNet, no `scripts\` folder yet.

## SHVDN versions (checked 2026-11-30)

- Stable: v3.6.0 (also the NuGet `ScriptHookVDotNet3` version); v3.7.0
  exists only as nightly builds (`v3.7.0-nightly.N`, N around 160+; the
  nightly's number names the stable version it would become).
- The project README warns that game version 1.0.3258.0 or later needs
  **nightly v3.6.0-nightly.89 or later** (or a game downgrade). The test
  machine runs 3889, so the plain stable 3.6.0 would not fit the game
  build. This touches owner answer 3 ("stable by default"): question for
  the owner before M3 (see the M3 plan).
- Sources: https://github.com/scripthookvdotnet/scripthookvdotnet (README),
  https://www.nuget.org/packages/ScriptHookVDotNet3,
  https://github.com/scripthookvdotnet/scripthookvdotnet-nightly/releases
  (seen through a release index).

## Findings for M3

- Intake currently unpacks `.docx` and `.nupkg` as nested zip archives
  (they are zip files). M3: treat them as plain files (readme / developer
  package), not as mod content.
- None of the four is recognised today (no script handler yet): every
  file is "unclaimed", as expected before M3.
