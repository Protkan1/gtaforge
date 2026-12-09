# M5c — graphics: ReShade and ENB presets

Status: **closed 2026-12-10** (owner app tests passed, §8–§9). ReShade only;
ENB is in the backlog (A73). Sections 1–4 are the original draft, kept as
written; the results are in §5–§9.
Builds on M5 §4 (facts and sources [13]–[18], [22]), A54 (presets only, no
binaries, proxy-DLL clash = blocker) and A55 ("Online için tüm modları
kapat"). Labels as in `M5.md`: **(verified)**, **(not verified)**,
**(inference)**, **(test)**.

## 1. What the mods ship

| Shape | Typical files | Where they go | State of knowledge |
|---|---|---|---|
| ReShade preset | one `.ini` (preset), sometimes `reshade-shaders/Textures/*.png`, sometimes a `ReShade.ini` | game root next to `GTA5.exe` | the preset `.ini` lists `Techniques=` and per-effect sections **(inference, from the format, no sample read yet)** |
| ReShade + binaries bundled | `dxgi.dll` / `d3d11.dll`, `reshade-shaders/` | game root | we never copy ReShade binaries (A54); the shaders' licences differ per repo **(not verified)** |
| ENB preset | `enbseries.ini`, `enblocal.ini`, `enbseries/` (shaders, textures) | game root | ENB binaries (`d3d11.dll`, `d3dcompiler_46e.dll`) come from enbdev.com, never from us (A54); GTA V ENB said to be outdated **(not verified)** |
| Visual overhaul | `visualsettings.dat`, `timecycle_mods_*.xml`, textures in `update.rpf` | game archives → LML replacements | the replace part reuses M5a/M5b (name or confirmed path); `visualsettings.dat` path **(not verified)** |

## 2. Scope proposal

| Part | What GTAForge does |
|---|---|
| C1 Detection | "Grafik" kind with three shapes (ReShade preset, ENB preset, visual overhaul). ReShade preset = an `.ini` with a `Techniques=` line; ENB preset = `enbseries.ini` and/or `enbseries/`. |
| C2 Needs | ReShade / ENB detected in the root (ReShade by its DLL's version resource, ENB by `enblocal.ini` + its `d3d11.dll`); missing → Dependencies screen opens the official page only (A54). |
| C3 Install | Presets and their folders go to the root through the journal. New in the policy: root folders `reshade-shaders/` and `enbseries/`, and root `.ini` files of a preset. Existing files (the user's own `ReShade.ini`, `enblocal.ini`) are never overwritten without the user's choice; backup as always. |
| C4 Proxy-DLL rules | A mod shipping `d3d11.dll`, `dxgi.dll`, `dinput8.dll`, `version.dll`, `d3dcompiler_46e.dll` → those files are not installed; if the user already has one of another tool, the report says which (blocker only when the mod cannot work without it). The ENB + ReShade chain stays a known case. |
| C5 One active preset | Several ReShade presets can sit side by side (ReShade picks one in its menu); ENB has one `enbseries.ini` → two ENB presets conflict, one winner (like M5a). |
| C6 Online | the "Online için tüm modları kapat" action (A55) also covers presets and their folders. |

Not in M5c: installing or updating ReShade / ENB themselves, editing a
preset's values, `visualsettings.dat` until its path is confirmed.

## 3. Owner tests before code

| Test | What | Pass |
|---|---|---|
| R6 | ReShade (installed by the owner with its setup, `dxgi.dll`) + LML + ScriptHookV | game starts, ReShade menu opens, LML mods still load |
| R11 | a ReShade preset (Chromatix 2.0) copied by Claude into the root | the preset appears in ReShade's list and changes the picture |
| R12 | an ENB preset with ENB binaries the owner downloads from enbdev.com | game starts, ENB visible; or the owner confirms GTA V ENB is broken on 3889 |
| R13 | ENB + ReShade together (proxy lines in `enblocal.ini`) | both work, or we drop the chain |

Claude prepares the files by hand with a backup and removes them
afterwards, as in R1–R10.

## 4. Open questions for the owner

1. **Scope:** C1–C6 as above? Proposal: yes; the visual-overhaul replace
   part only for files whose path is confirmed (like A62).
2. **ENB:** reports say GTA V ENB is outdated. Test it (R12) or support
   only ReShade in M5c and put ENB in the backlog? Proposal: R12 first; if
   it fails, ReShade only.
3. **Bundled binaries:** a preset archive that also ships `dxgi.dll` /
   shaders: install only the preset and say "ReShade'i resmi siteden kur"?
   Proposal: yes (A54); shaders only if their licence allows (checked per
   repo, `docs/licenses.md`).
4. **The user's own files:** an existing `ReShade.ini` / `enblocal.ini` /
   `enbseries.ini` not installed by GTAForge: ask per file (keep / replace
   with backup), like the M3 foreign-files question? Proposal: yes.
5. **Two ENB presets:** one winner, the other kept in the store and
   switchable from the Garage ("Bunu kullan")? Proposal: yes.
6. **Test mods:** Chromatix ReShade Preset 2.0 for R11, Natural and
   Vibrant QuantV ENB Preset 1.1 for R12/R13; the owner installs ReShade
   (6.8.0, official setup) and, for R12, the ENB binaries. OK?
7. **Order:** R6 and R11–R13 first, then code? Proposal: yes.

## 5. Design update after R6 / R6a / R6b (2026-12-08, A71, A72)

- **ReShade placement (C2/C3).** On 3889 the game ignores a `dxgi.dll` in
  its root (R6a), but loads `ReShade.asi` through the ASI loader (R6b).
  - When ReShade is installed by its official setup, GTAForge offers to
    move it: a journaled rename of `dxgi.dll` to `ReShade.asi`, with a
    backup.
  - GTAForge never downloads or ships ReShade itself (A54).
- **Doctor.**
  - A ReShade `dxgi.dll` (its version resource says ReShade) in the root on
    Legacy gets the warning "ReShade yüklenmiyor; ASI olarak taşı", with a
    one-click fix.
  - A ReShade `ReShade.asi` without an ASI loader gets a warning.
  - The Enhanced ASI loader in a Legacy folder gets a warning (done).
- **Overlay key.** When it installs or moves ReShade, GTAForge sets
  `[INPUT] KeyOverlay=35,0,0,0` (End) if it is still the default Home (36),
  so Home is left to the Rockstar menu. A key the user changed is kept.
- **Shaders.** A preset's `Techniques=` line names each effect and its
  `.fx` file. The report lists the `.fx` files that are missing from the
  root's shader folders ("ReShade kurulumunda şu shader paketlerini seç").
  GTAForge never installs shaders unless their licence allows it (A70).
- **ENB (R12).** Very likely impossible on 3889 (A72). One short test,
  then the backlog.

## 6. R11 result and R12 (2026-12-09)

- **R11 passed (owner test).** With `ReShade.asi`, End as the overlay key
  and Chromatix 2.0 as the start preset, ReShade compiled the shaders, End
  opened its menu, Home no longer clashed, and the three effects present
  (PD80 Filmic Adaptation, Zenteon LocalContrast, Zenteon TurboGI) were on.
  `ReShade.log` reported the other four techniques of the preset as
  unknown (`Colourfulness`, `HDRSaturation`, `lumenite_QuantMotion`,
  `lumenite_RTAO`): their `.fx` files are in none of the installed shader
  packages. ReShade skips them and runs the rest **(verified)**. This
  confirms the missing-shader list of §5. Reverted afterwards.
- **R12** is prepared as one short test: the owner downloads ENB for GTA V
  from enbdev.com; a helper outside the repo copies the vanilla ENB preset
  (without its `enbhelper.dll`), puts ENB's `d3d11.dll` in as an `.asi`
  and moves `ReShade.asi` aside. Pass: Shift+Enter opens the ENB menu. If
  it fails, ENB goes to the backlog and M5c is ReShade only.
- **R12 failed (owner test, A73).** ENB 0.492 as `ENBSeries.asi` is
  loaded and rewrites its `.ini` files, but Shift+Enter does nothing:
  its renderer is never reached. ENB is in the backlog; M5c is ReShade
  only.

## 7. Code (2026-12-09)

- `reshade.rs`: ReShade found by its version resource; journaled move of
  `dxgi.dll` / `d3d11.dll` to `ReShade.asi` with the End key (Doctor fix
  "ASI olarak taşı"); preset techniques; missing shaders.
- Doctor: `reshade.proxyIgnored` (with the fix), `reshade.noAsiLoader`.
- `handlers/reshade_preset.rs`: preset detection, install to the root,
  bundled DLLs left out, heavy-effect warning, missing-shader and
  "ReShade not installed" warnings, existing preset blocks (A74).

Owner tests: "ASI olarak taşı" in the app (the game folder was set back
to `dxgi.dll` for it); install and remove Chromatix 2.0 from the app.

## 8. Owner test 2026-12-10 and fixes

- "ASI olarak taşı" passed: the warning went away, ReShade started with
  End as its key.
- Preset install passed with these fixes:
  - install sets `[GENERAL] PresetPath` in `ReShade.ini` to the new preset
    (journaled; the value before is kept with the part); removal sets it
    back when ReShade still starts with the removed preset (also when the
    user picked it by hand, as an absolute path), or to ReShade's default
    `.\ReShadePreset.ini` when the old preset is gone too; a preset the
    user picked since stays;
  - the heavy-effect warning leaves out effects that are missing;
  - finish screen, report bar and Garage removal text name presets, not
    cars.

Owner app test 2026-12-10: 5/5 passed (report "1 görsel preset", heavy
effect only TurboGI, finish text, Chromatix 2.0 selected in the game,
"diğer modlar kalır", removal set the default preset back).

## 9. Automatic ReShade fix (A75) and close

Owner decision 2026-12-10: moving ReShade to an ASI is the default.

- **Install.** An archive's own ReShade DLL (`dxgi.dll` / `d3d11.dll`
  whose version resource says ReShade) goes in as `ReShade.asi` with the
  part, with End as the menu key if it is Home; the report shows "ReShade
  bu oyun sürümünde çalışsın diye otomatik ayarlanacak". Not installed
  when the game already has ReShade, or when the ASI loader
  (`dinput8.dll`) is missing (warning instead).
- **Existing install.** At start-up and on every Doctor run GTAForge moves
  a ReShade proxy DLL in the root to `ReShade.asi` (journal, undoable) and
  shows "ReShade düzeltildi: artık oyunda çalışıyor (menü: End)". Not while
  the game runs (next start or Doctor run), never another tool's DLL,
  never without the ASI loader (the Doctor warning stays).
- **Setting.** Settings → Gelişmiş → "ReShade'i otomatik düzelt", on by
  default. Off: the Doctor shows the "ASI olarak taşı" button instead.

Acceptance (all met):

| # | Criterion | Evidence |
|---|---|---|
| 1 | ReShade runs on Legacy 3889 | R6b, A72; app test "ASI olarak taşı" |
| 2 | Menu key does not clash with the Rockstar menu | R11, End (35) |
| 3 | Preset install / removal through the journal, start preset set and restored | app test 2026-12-10, `tests/replace_install.rs` |
| 4 | Missing shaders and heavy effects in the report | app test, unit tests |
| 5 | ReShade binaries never shipped; the user's own only moved or taken from their archive | A54, A75 |
| 6 | ENB decided | R12 failed, A73, backlog |

Owner test left for the automatic fix: open GTAForge with ReShade as
`dxgi.dll` in the root (prepared outside the repo) and check the notice.
