# Game detection

Code lives in `crates/gtaforge-core/src/game/`. Every outside input goes through
a trait, so tests can use fakes:

| Trait | Real implementation | Test implementation |
|---|---|---|
| `GameFs` | `RealGameFs` | `MemGameFs` |
| `Registry` | `SystemRegistry` (`winreg`) | `FakeRegistry` |
| `VersionReader` | `PeVersionReader` (`pelite`) | `FakeVersionReader` |

## Edition

- If `GTA5_Enhanced.exe` exists, the folder is **Enhanced**. It is detected so
  the user gets a clear error, but it is not supported.
- Otherwise, if `GTA5.exe` exists, the folder is **Legacy**.
- With neither exe, the folder is not a game.

The edition layout (`EditionLayout`) holds the exe name, the `update.rpf` path,
the `mods` path and the Steam app id. Adding Enhanced later means adding a
layout, not changing the callers.

## Build number

The build comes from the VERSIONINFO fixed `FileVersion` of the exe: it is the
**third** number. For example, `1.0.3889.0` means build 3889, and Enhanced
`1.0.1158.16` means build 1158.

Note on `pelite`: its `VS_VERSION` field names are `Major, Minor, Build, Patch`,
in memory order. In this naming, `Patch` is the high word of the low dword, so
it is the third number, and `Build` is the fourth. `PeVersionReader` maps them
accordingly. A regression test checks that `notepad.exe` reports the Windows
build in the third position.

## Discovery sources

| Source | How |
|---|---|
| Steam | `HKCU\Software\Valve\Steam\SteamPath` and `HKLM\SOFTWARE\WOW6432Node\Valve\Steam\InstallPath` → `steamapps\libraryfolders.vdf` (both formats) → `appmanifest_271590.acf` (Legacy) and `appmanifest_3240220.acf` (Enhanced) → `steamapps\common\<installdir>` |
| Epic | `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item` (JSON). Accepted when `DisplayName` contains "Grand Theft Auto V" or `LaunchExecutable` is GTA5.exe / PlayGTAV.exe / GTA5_Enhanced.exe. Uses `InstallLocation`. |
| Rockstar | `HKLM\SOFTWARE\WOW6432Node\Rockstar Games\Grand Theft Auto V` → `InstallFolder`; also `...\GTAV Enhanced` (assumption A11) |
| Manual | A folder picked in the dialog |

How the candidates are handled:
- A folder found by more than one source appears once, and its sources are
  merged.
- Each candidate is verified by `inspect`, which checks the exe and reads its
  version.
- Launcher files are untrusted input, read up to 4 MB. The VDF parser
  limits nesting depth.
- A Steam `installdir` that contains a path separator, a `:` or `..` is
  rejected.

Verified on the owner's machine (2026-11-28): Steam Legacy reports build 3889,
and Steam Enhanced (app 3240220) reports build 1158 and is rejected.

## Build changes

`doctor::track_build` stores the last build it saw. When the build changes, it
sets `build_changed_from`. The UI then shows a persistent banner until the user
acknowledges it (`ack_build_change`).
