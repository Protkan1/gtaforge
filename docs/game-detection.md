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
| Steam | `HKCU\Software\Valve\Steam\SteamPath` and `HKLM\SOFTWARE\WOW6432Node\Valve\Steam\InstallPath` → `steamapps\libraryfolders.vdf` (both formats, every library) → `appmanifest_271590.acf` (Legacy) and `appmanifest_3240220.acf` (Enhanced) → `steamapps\common\<installdir>` |
| Epic | `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item` (JSON, one per game) and `%ProgramData%\Epic\UnrealEngineLauncher\LauncherInstalled.dat` (JSON, `InstallationList`). Every `InstallLocation` is tried, whatever the game is called; UTF-8 (with or without BOM) and UTF-16. |
| Rockstar | `HKLM\SOFTWARE\WOW6432Node\Rockstar Games\` → `Grand Theft Auto V`, `GTA V Enhanced`, `GTAV Enhanced`: every value whose name starts with `InstallFolder` |
| Disks | Only when no record names a Legacy game: known folder names (`search.rs`) at the top of every local disk and in its top folders, one level deep. No full scan, no network drives. |
| Manual | A folder picked in the dialog |

How the candidates are handled:
- A folder found by more than one source appears once, and its sources are
  merged.
- Each candidate is verified by `inspect`, which checks the exe and reads its
  version. So a wrong record or folder name can never select anything.
- Every disk is read by a thread of its own, with a limit of 20 seconds per
  stage and a cancel button. A disk that does not answer is named.
- A game named by a launcher on a disk that is not attached is listed as such.
- Launcher files are untrusted input, read up to 4 MB. The VDF parser
  limits nesting depth.
- A Steam `installdir` that contains a path separator, a `:` or `..` is
  rejected.

### Why one install was not found (field report, 2026-12-22, Epic, external disk)

What the code did wrong, up to 0.1.4:
- Only the Rockstar value `InstallFolder` was read. On a real Steam PC the
  value is called `InstallFolderSteam` (seen 2026-12-22), so this source found
  nothing there. The name on an Epic install is not documented and not seen;
  hence every `InstallFolder*` value.
- The Enhanced key is `GTA V Enhanced`, not `GTAV Enhanced`.
- For Epic only the `.item` files were read, only as UTF-8 without BOM, and
  only when the record named the game in an expected way.
- There was no search on the disks. External disks were not skipped on
  purpose.

Which of these hit that PC is **not known** until its records are seen. The
log now says how many records each launcher gave (counts, no paths).

Sources for the Epic files (accessed 2026-12-22): forums.unrealengine.com
topic 1168872 (`LauncherInstalled.dat`); jayd.ml/games/2020/05/16 and the docs
of the crate `game-scanner` (`.item`). `.egstore` inside a game folder is taken
as the Epic launcher's mark (A147); it only chooses the shown store name.

### The game's disk is not attached

`game_now` treats the selected game as absent while its disk is missing, so no
check reports its files as deleted. The selection and all mod records stay.
`system_info` picks the game up again when the disk is back; until then
commands answer `E_GAME_OFFLINE`. At the start the game folder gets 3 seconds,
so a sleeping disk does not hold the window back.

Verified on the owner's machine (2026-11-28): Steam Legacy reports build 3889,
and Steam Enhanced (app 3240220) reports build 1158 and is rejected.

## Build changes

`doctor::track_build` stores the last build it saw. When the build changes, it
sets `build_changed_from`. The UI then shows a persistent banner until the user
acknowledges it (`ack_build_change`).
