# RPF-b: Installing add-on dlcpacks and raising limits without touching `update.rpf`

Status: research only, no code. Researched 2026-11-27. Decision pending with the owner.

**Question.** Can GTAForge install add-on dlcpacks and raise the gameconfig pool
limits without opening or editing the original NG-encrypted `update.rpf`? A yes
would mean NG decryption (RPF roadmap step (c)) is never needed.

**Labels used below:**
- **[src n]**: stated by source *n* in the Sources table at the end.
- **inference**: our own reasoning, not stated by any source.
- **not verified**: claimed somewhere but not confirmed, or not tested in the
  real game.

---

## 1. Background: what the standard method needs

- The usual manual install has two steps [src 1, 2]:
  - Put the add-on in `mods\update\x64\dlcpacks\<name>\dlc.rpf`.
  - Add a line `<Item>dlcpacks:/<name>/</Item>` to
    `mods\update\update.rpf\common\data\dlclist.xml`.
- Pool limits are raised by replacing
  `mods\update\update.rpf\common\data\gameconfig.xml` with a file made for the
  exact game build [src 3, 4, 5].
- OpenIV redirects files through the `mods\` folder. A modified archive has to
  sit at the same relative path as the original, so `update\update.rpf` becomes
  `mods\update\update.rpf` [src 6].
- Both edits live inside `update.rpf`. The original is NG-encrypted, so
  editing it requires NG support (inference, based on the format notes we plan
  for step (c)). **This is the dependency we are trying to remove.**
- The current Legacy build is **1.0.3889.0**, released July 2026. ScriptHookV
  v3889.0 supports it [src 7, 8]. Rockstar has published no official patch note
  for it (not verified).

## 2. Candidates

### A. Lenny's Mod Loader (LML): the strongest candidate

| Aspect | Finding |
|---|---|
| Mechanism | It changes the game file system "on a per-file basis", so content can be changed "without touching any RPFs". The page says "Goodbye to patchday17 and dlclist.xml" [src 9]. Whether this happens in memory or through a virtual file system: not stated. |
| Ready `dlc.rpf` | Supported with `<DlcRpf>dlc.rpf</DlcRpf>` in `install.xml`. The FAQ says "no need to modify the dlclist anymore" [src 10, 11]. |
| Loose add-on vehicles | Supported without building a `dlc.rpf`. `lml/<mod>/stream/` holds `.yft`/`.ytd`, `lml/<mod>/data/` holds the `.meta` files, and `install.xml` uses `<StreamingFiles>` and `<DataFiles>` [src 12]. |
| gameconfig / pool limits | `<FileReplacement><GamePath>update:/common/data/gameconfig.xml</GamePath>…` [src 11]. An RDE-team gameconfig package for LML says "You do not need to change the file in update.rpf" [src 5]. |
| Other `install.xml` features | Replacements (`FileReplacement(s)`, `FileEntryReplacement`), resource groups, DataFile types such as `VEHICLE_METADATA_FILE` and `DLC_ITYP_REQUEST` [src 11]. There is no formal schema; the full list of DataFile types is not stated. |
| Version and build | 0.4 Build 9692. The changelog says "Improved compatibility with build 3889" [src 9]. Enhanced support: not stated. |
| OpenIV.asi | **Verified not needed (T2/T5, 2026-11-29):** LML loaded a user-made OPEN `dlc.rpf` with no OpenIV.asi installed, contrary to the author comment that user-made RPFs need OpenIV.asi unless re-encrypted [src 9]. |
| How it is launched | **Verified (T1):** through `version.dll` (a proxy DLL in the game root), automatically with the game. Not an ASI, no launcher, no RAGE Plugin Hook. Removing `version.dll` disables it. Files: `ModLoader\*` into the game root; LML creates `lml\mods.xml` and its own logs. |
| License and terms | `license.txt` in the zip: personal non-commercial use, no copying/distribution/transfer, no reverse engineering, may send system data for license verification. **Owner decision:** GTAForge never downloads or ships LML; since 2026-12-22 it installs the official zip the user drops (`docs/licenses.md`). |
| Known problems | All are reported by users and still unresolved in the captured text: crashes with multi-car DLCs, an incompatibility with ScriptHookVDotNet (a `TypeInitializationException`), and antivirus false positives on `ModManagerUI.exe` [src 9]. Replacements cannot be loaded while the game runs [src 11]. The software is labelled early access [src 13]. |

**Implication for GTAForge** (inference):

- GTAForge would not bundle LML. It would generate `lml/<mod>/install.xml`
  folders, which is a documented, plain-text format.
- That removes `update.rpf` and `dlclist.xml` edits for add-on vehicles, and
  NG would not be needed for this path.
- It also removes the "copy → edit → swap `update.rpf`" step (assumptions A4)
  and the patch for each build (A3).
- The costs:
  - a dependency on a closed-source tool with unknown terms, which the user
    installs themselves;
  - only one maintainer;
  - the open crash reports;
  - Enhanced support is unclear.

### B. OIV Package Installer, DLCForge, DLC List Auto Installer, Onigiri Loader: not a solution

- These tools automate writing `dlclist.xml`; they do not avoid it [src 1, 14, 15, 16].
- Onigiri Loader is for Enhanced [src 16].
- They are standalone GUI programs with no API. Each one modifies
  `mods\update\update.rpf` using its own RPF code.
- For GTAForge they show only that the problem is common. Driving their GUIs is
  ruled out (spec §2 spirit; inference).

### C. Heap Adjuster and Packfile Limit Adjuster: needed, but they do not replace gameconfig

- Both are ASIs dropped into the game folder [src 17, 18].
- Packfile Limit Adjuster raises the RPF count limit and only fixes
  `ERR_FIL_PACK_1`. Sources disagree on the default value (2048 vs 65536)
  [src 17, 19].
- Heap Adjuster raises the game heap; the values are set in its `.ini` [src 18, 20].
- Neither one changes the **pool** sizes. Guides still require a gameconfig
  next to them [src 3, 5, 20].
- Mod 2696 on Nexus, "Gameconfig Heap Adjuster (NO CRASH) … 1.0.3889", might be
  an in-memory pool patcher. Its page could not be read: **not verified.**
- Licenses are not stated on any page we read. Per the spec, GTAForge links to
  the official pages and does not bundle these.

### D. A freshly built OPEN `update.rpf` in `mods\`: rejected (inference, not tested)

- OpenIV redirects whole archives by path [src 6]. A new `mods\update\update.rpf`
  that contains only `dlclist.xml` (and `gameconfig.xml`) would therefore
  *replace* the whole title-update archive.
- Every other file in the original `update.rpf` would be missing: patched data,
  scripts and so on. A community comment says the entire archive has to be
  copied [src 6]. Expected result: a crash or reverted patches.
- Copying the original contents into a new OPEN archive would mean reading the
  NG-encrypted original, which is the very thing we want to avoid.
- Leaving the original data encrypted and rewriting only an OPEN TOC also needs
  the decrypted TOC first. That again means NG (inference).
- Not tested. Test T7 below can confirm it once RPF-a can write OPEN archives.

### E. Our own ASI that hooks dlclist loading: rejected

- It would need native code hooks and patterns specific to each build.
- That conflicts with `unsafe_code = "forbid"`, adds maintenance on every game
  update, and is outside the product scope (inference).

## 3. Summary

| Need | Without touching update.rpf? | How |
|---|---|---|
| Add-on `dlc.rpf` | **Yes, via LML** (verified T2, A2) | `install.xml` `<DlcRpf>` |
| Loose add-on vehicle | **Yes, via LML** (verified T3) | `<StreamingFiles>` + `<DataFiles>` |
| gameconfig pool limits | **Yes, via LML** (verified T4: replacement logged; raising `chandlingobject` lifted the car limit) | `<FileReplacement>` of `update:/common/data/gameconfig.xml` |
| Heap / packfile limits | Yes | Heap Adjuster + Packfile Limit Adjuster ASIs (user installs them) |
| Pure OpenIV `mods\` method | No | Needs NG (step (c)) |

## 4. Recommendation

1. **Do not start NG work yet.**
2. Run tests T1–T6 below on the real game.
3. If they pass, add an **"LML backend"** to the install planner:
   - Each mod becomes an `lml/<mod>/` folder: `install.xml` plus files.
   - The gameconfig goes in as an LML `FileReplacement` package. The file
     itself still has to match build 3889. We would generate it from a
     build-aware table and not redistribute the RDE file, whose license is
     unknown.
   - Journal and rollback become simple folder add/remove operations.
4. Keep the **OpenIV `mods\` backend + NG** as an option for later.
   - It is for users who refuse LML, and for Enhanced, if LML turns out not
     to support it.
   - The decision can wait until the LML tests are done.
5. Pending decisions for the owner:
   - Do we accept a closed-source runtime dependency whose terms are unknown?
     The user installs it; we do not bundle it.
   - If yes, does GTAForge **require** LML, or offer it as one of two backends?

RPF-a (OPEN read/write) is useful on either path:
- It can inspect a mod's `dlc.rpf` (vehicles.meta, names, conflicts) for the
  report.
- It can build a `dlc.rpf` from loose files when the user prefers DlcRpf.

## 5. Owner test plan (real game, Legacy 1.0.3889)

Before starting: back up the game folder (or at least `mods\` and the
root-level `.asi`/`.dll` files). Test with Story Mode only.

| # | Test | Pass criterion |
|---|---|---|
Results (2026-11-29, `docs/manual-tests/`): **T1, T2, T3, T4, T5 and T8 pass**
(T8: 500 add-on cars with LML, the community gameconfig with
`chandlingobject` raised, Heap Adjuster and Packfile Limit Adjuster; see
`T4-T8-limits.md`). T6 and T7 not run.
LML starts through `version.dll` with the game; it finds `lml\<mod>\install.xml`
by itself; an OPEN `dlc.rpf` loads without OpenIV.asi.

| T1 | Install LML 0.4 Build 9692 from LCPDFR [src 9]. Note **how it launches**: an ASI in the game folder, its own launcher, or RAGE Plugin Hook. Note what it adds to the game folder. | The game reaches Story Mode with LML active. Write down the launch method and files for us. |
| T2 | Take one known-good add-on car that ships as a `dlc.rpf`. Remove its line from `dlclist.xml`, or use a clean `mods\`. Put it in `lml\testcar\dlc.rpf` with an `install.xml` that contains `<DlcRpf>dlc.rpf</DlcRpf>`. | The car spawns (trainer or RPH console `spawn <model>`). `dlclist.xml` is unchanged. |
| T3 | Same car as loose files: `lml\testcar2\stream\*.yft/*.ytd`, `data\*.meta`, `<StreamingFiles>stream</StreamingFiles><DataFiles>data</DataFiles>` [src 12]. | The car spawns with correct handling and its name. |
| T4 | Install the RDE "gameconfig for LML" package for 3889 [src 5]. Do **not** touch `mods\update\update.rpf`. Add Heap Adjuster and Packfile Limit Adjuster. | The game starts. The LML log shows the gameconfig replacement. Optional: with 30+ add-on cars loaded, there are no pool crashes. |
| T5 | Run T2 again with OpenIV.asi **removed**. | We learn whether LML loads user-made `dlc.rpf` files without OpenIV.asi. The author's comment suggests it does not [src 9]. |
| T6 | Coexistence: LML + ScriptHookV + ScriptHookVDotNet + an existing OpenIV `mods\` setup. | No crash at startup. Report any SHVDN error [src 9]. |
| T7 | *(after RPF-a)* Back up `mods\`. Put a GTAForge-built OPEN `mods\update\update.rpf` that contains only `common\data\dlclist.xml`. | Expected to FAIL (crash or missing content). This confirms candidate D is rejected. Restore the backup afterwards. |
| T8 | *(after T2/T3 pass)* Scale test: 20–50 add-on cars through LML. | Stable start, plus the startup time. This tells us whether LML meets spec §10. |

## Sources

All accessed 2026-11-27. Community pages are secondary sources.

| # | Source | Used for |
|---|---|---|
| 1 | [OIV Package Installer — gta5-mods.com](https://www.gta5-mods.com/tools/oiv-package-installer) | Installs dlc.rpf and edits dlclist; Legacy + Enhanced |
| 2 | [How to create own DLC — GTAForums](https://gtaforums.com/topic/870069-v-how-to-create-a-own-dlc-for/), [aebian — Create Your Own DLC](https://aebian.org/story/create-your-own-dlc-gta-v) | Standard dlcpacks + dlclist method |
| 3 | [Gameconfig for 1.0.3889 — Nexus 2614](https://www.nexusmods.com/gta5/mods/2614), [Gameconfig for GTA V — gta5-mods](https://www.gta5-mods.com/misc/gameconfig-for-v3179-april-2024) | gameconfig goes in mods update.rpf; build-specific |
| 4 | [gameconfig_2802 — GitHub](https://github.com/ADamnedStranger/gameconfig_2802) | Add-ons need a modified gameconfig for pool limits |
| 5 | [gameconfig.xml for LML — LCPDFR 24718](https://www.lcpdfr.com/files/file/24718-gameconfigxml-for-lml/) | Gameconfig through LML without editing update.rpf; 3889 version; adjusters required |
| 6 | [OpenIV — mods folder post](https://openiv.com/?p=1132) | The mods folder mirrors relative paths; comment about copying the entire archive |
| 7 | [Epic build 1.0.3889.0_v1 — egdata](https://egdata.app/builds/6a5ca573b9c77e0d17cd5d2c/files?view=changes%7E&page=1) | Build first seen on 2026-07-19 |
| 8 | [Script Hook V download — gamedecide](https://gamedecide.com/script-hook-v/) | SHV v3889.0 supports Legacy 1.0.3889.0 |
| 9 | [Lenny's Mod Loader — LCPDFR 25437](https://www.lcpdfr.com/files/file/25437-lennys-mod-loader/) | Mechanism, version 0.4 b9692, 3889, author comments, user-reported issues |
| 10 | [LML FAQ](https://www.lcpdfr.com/lml/faq/) | Loads RPFs with "no need to modify the dlclist" |
| 11 | [LML wiki — install.xml](https://www.lcpdfr.com/wiki/lml/installxml-r68/) | `install.xml` tags: DlcRpf, FileReplacement, DataFile types |
| 12 | [LML wiki — install an add-on vehicle](https://www.lcpdfr.com/wiki/lml/install-an-addon-vehicle-using-lml-r72/) | Loose add-on vehicle layout |
| 13 | [LML landing page](https://lcpdfr.com/lml) | Labelled early access |
| 14 | [DLCForge — gta5-mods](https://www.gta5-mods.com/tools/dlcforge) | Generates dlclist |
| 15 | [DLC List Auto Installer — gta5mod.net](https://gta5mod.net/gta-5-mods/tools/dlc-list-auto-installer-v1-0/) | Generates dlclist |
| 16 | [Onigiri Loader — Nexus (Enhanced)](https://www.nexusmods.com/gta5enhanced/mods/2109) | Registers packs in dlclist; Enhanced |
| 17 | [Packfile Limit Adjuster — libertycity](https://libertycity.net/files/gta-5/192966-packfile-limit-adjuster.html) | ASI; fixes ERR_FIL_PACK_1 only |
| 18 | [HeapAdjuster — gta5-mods](https://www.gta5-mods.com/tools/heapadjuster/) | ASI + ini; Legacy and Enhanced build |
| 19 | [Packfile Limit Adjuster — GTAVillage](https://gtavillage.com/gta-5/mods/scripts-tools/9155-packfile-limit-adjuster-for-gta-5-2026) | Conflicting limit values |
| 20 | [Heap adjuster — Nexus Enhanced 65](https://nexusmods.com/gta5enhanced/mods/65) | Heap adjuster is separate from gameconfig |
| 21 | [Gameconfig Heap Adjuster — Nexus 2696](https://www.nexusmods.com/gta5/mods/2696) | Title only; page not read (not verified) |
