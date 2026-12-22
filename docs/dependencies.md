# Dependencies screen

The Doctor screen has a **Gerekli Bağımlılıklar** (Required Dependencies) tab.
It is driven by `data/dependencies.json`, which is embedded at compile time.
The sources and terms behind that file are in `docs/licenses.md`.

## Rules

1. **No third-party file ships with GTAForge or lives in the repo.** The JSON
   holds only URLs, versions, sha256 hashes and file mappings.
2. **Download** happens only when the source allows it (`directDownload: true`,
   which today means GitHub release assets), the URL is https, and a sha256 is
   pinned. Otherwise the official page opens in the default browser.
3. **The user can pick a file** they downloaded from the official page. It is
   accepted only if its sha256 matches a listed hash. A dependency without a
   listed hash cannot be installed by GTAForge at all.
4. **Every download and archive is untrusted.** Archives are extracted only
   *after* the hash check, into a staging folder, with these protections:
   - zip-slip and path validation;
   - symlinks rejected;
   - limits on entry count, file size, total size and compression ratio;
   - sizes checked on the bytes actually written.
5. **Installing** (`copyFiles`) goes through the journal:
   - every file is backed up, written and verified;
   - the user sees the exact list of files ("will be added" / "will be
     replaced") and confirms first;
   - writes are refused while the game is running.
6. **Uninstalling** reverts that transaction. Replaced files, for example a
   user's earlier `dinput8.dll`, are restored. If a file was changed since
   the install, it is not removed.
7. **Packages with their own installer** (`ownInstaller`) are started in
   normal, interactive mode, and only after their hash matches. The user runs
   the setup.
8. **First run:** if a required dependency is missing or incompatible, the app
   opens the first-run guide (`/setup`) once. The user can skip it and open
   it again from the Doctor.

9. **Dropping the official zip on the Install screen** (`dropInstall`, owner
   2026-12-21 / 2026-12-22): Script Hook V, LML and the gameconfig package
   for LML. The user downloads the zip from the official page and drops it
   unopened, alone or together with mods. It is recognised by its content,
   installed before the mods, each as its own transaction, and never enters
   the mod store or a `.gfpack` (packs name dependencies by name, version
   and official link only). An unknown version is installed with a note.
   On Legacy the Enhanced loader `xinput1_4.dll` is left out; `args.txt`
   (turns BattlEye off) is a box that starts on, `NativeTrainer.asi` one
   that starts off.

### Which way for which dependency

| Way | Dependencies | Why |
|---|---|---|
| Downloaded by GTAForge ("İndir") | Ultimate ASI Loader, ScriptHookVDotNet, NativeUI, gameconfig for LML (see "Gameconfig download") | GitHub release assets with a pinned hash |
| "İndirdiğim dosyayı seç…" | HeapAdjuster, Packfile Limit Adjuster | On gta5-mods pages, whose terms do not mention automated downloads; `directDownload` is false. The user downloads, picks the file, GTAForge checks the pinned hash and installs it. There is no automatic download for these two |
| Drop on the Install screen | Script Hook V, LML; gameconfig for LML also works this way | See rule 9 |

## States

| State | Meaning |
|---|---|
| Kurulu (Installed) | Present, no known problem |
| Eksik (Missing) | None of the detect files exist |
| Güncel değil (Outdated) | GTAForge installed an older release than the newest listed one |
| Bu build ile uyumsuz (Incompatible) | A rule matches. ScriptHookVDotNet ≤ 3.6.0 on build ≥ 3258 (SHVDN README). Script Hook V whose FileVersion major ≠ game build |
| Doğrulanamadı (Unverified) | Present, but its version is not a listed one (LML, gameconfig), or the release does not list the current build (HeapAdjuster, Packfile Limit Adjuster on 3889) |

Versions of files the user installed are shown but not compared for
"outdated". Third-party PE versions do not reliably match release names: the
ASI loader shipped with Script Hook V reports `1.0.0.1`, for example.

## Current entries (2026-11-28)

| Dependency | Required | Install | Auto download | Hash |
|---|---|---|---|---|
| Lenny's Mod Loader | yes (LML backend) | drop (2026-12-22) | no (LCPDFR page) | owner's download pinned; other versions by layout |
| Gameconfig for LML | yes (2026-12-22: cars crash without it) | download button or drop | yes (GitHub release, on a click only) | `gameconfig.xml` pinned per version |
| Ultimate ASI Loader | yes | copyFiles | **yes** (GitHub v10.0.5 x64) | GitHub digest |
| HeapAdjuster | yes | copyFiles | no (gta5-mods page) | VirusTotal link on the page (unverified) |
| Packfile Limit Adjuster | yes | copyFiles | no (gta5-mods page) | VirusTotal link on the page (unverified) |
| Script Hook V | optional | drop (2026-12-22) | no | none published; recognised by the DLL's version data |
| ScriptHookVDotNet | optional | copyFiles | **yes** (GitHub nightly.206) | GitHub digest |
| RAGE Plugin Hook | optional | pageOnly (2026-12-19, A120) | no; ships inside the LSPDFR download | none; the dropped archive installs as a mod |
| LSPDFR | optional | pageOnly (A120, A121) | no (lcpdfr.com page) | none; the dropped archive installs as a mod |
| ELS | optional | pageOnly (A123) | no (lcpdfr.com page) | none; the dropped archive installs as a mod |
| NativeUI | optional | copyFiles (`scripts/NativeUI.dll`) | **yes** (GitHub 1.9.1 `Release.zip`) | owner's download of the official asset (size matches the API; GitHub gives no digest), MIT |

## Updating the data

- To add a release, put the newest one **first** in `releases`.
- Only pin a sha256 from the source itself (a GitHub digest), or from a file
  downloaded from the official page. Record where it came from in
  `sha256Source`.
- `cargo test -p gtaforge-core deps::manifest` validates the file. It checks for
  duplicate ids, malformed hashes and unsafe destination paths, and that a
  direct download has both https and a hash.

## Releases per game build (M3 3.3, A33)

- A release's `builds` may name `listed` builds, a `minBuild`, a
  `maxBuild` (new) or `any`. `Dependency::for_build` picks the first
  release meant for the game's build, else the newest; the status, the
  download and the install use that release.
- ScriptHookVDotNet: `3.7.0-nightly.206` for builds 3258 and later (digest
  pinned), `3.6.0` for older builds (no published digest: official page
  only).
- `displayName` (new, optional) is the name shown to the user; versions
  are shown without the word "nightly" (`3.7.0-nightly.206` → `3.7.0.206`,
  the nightly number is the assembly revision).
- Script Hook V is `pageOnly` (owner answer 2): the build check stays, the
  user is sent to the official page; since 2026-12-22 the downloaded zip is
  dropped on the Install screen (rule 9).
- Nothing without a matching hash is downloaded, picked or executed; a
  dropped zip (rule 9) may be an unknown version and is then marked so.

## Windows runtimes (Doctor, 2026-12-22)

Doctor only checks these and opens Microsoft's page; nothing is downloaded.
Sources read 2026-12-22 on learn.microsoft.com / dotnet.microsoft.com.

| Runtime | Registry (HKLM) | Page opened |
|---|---|---|
| Visual C++ 2015-2022 x64 | `SOFTWARE\Wow6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\x64`, `Version` ("Redistributing Visual C++ Files"); the same key without `Wow6432Node` is also accepted (seen on the test machine) | `learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist` |
| .NET Framework 4.8 | `SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full`, `Release` >= 528040 ("Determine which .NET Framework versions are installed") | `dotnet.microsoft.com/en-us/download/dotnet-framework/net48` |

## Gameconfig download (owner decision, 2026-12-22)

- Starts only when the user clicks the button (Install page warning or
  Dependencies screen), and only from the official
  `pnwparksfan/gameconfig` GitHub release.
- One pinned release per game build, checked by SHA-256; a mismatch is
  deleted and not installed. A game build without a listed release is
  refused (`E_GAMECONFIG_NO_RELEASE`); the newest one is never taken
  instead.
- The release asset is a lone `gameconfig.xml`. GTAForge writes
  `lml/gameconfig/versions/<build>/gameconfig.xml` and an `install.xml`
  with the structure of the official LML package's entry for that build:
  one `ResourceGroup` naming one `Resource` with a `FileReplacement` of
  `update:/common/data/gameconfig.xml`. GTAForge's own gameconfig (A32) has
  used the same structure since M2.
- Refused while any gameconfig works in the game: GTAForge's own, or any
  LML mod that replaces the file, whatever its folder is called.
- When the download fails, the drag and drop way and the official page are
  shown.

## Several or broken gameconfigs (Doctor, 2026-12-22)

`gameconfig_check` looks at every folder in `lml/`:
- **extra**: more than one works. GTAForge's own stays; else the known
  community file for this build; of unknown files none stays, unless there is
  only one.
- **no install.xml**: a `gameconfig.xml` in a folder (or loose in `lml/`)
  without an `install.xml` at the top of the folder.
- **broken**: `install.xml` cannot be read, or no gameconfig it names exists,
  is readable XML and has the `chandlingobject` pool.

"Kenara al ve doğrusunu kur" first gets the right file (cache, a package in
the game, or the pinned download), then takes the others out in one journal
transaction and installs the right one in a second. If the second fails, the
first is reverted. Files are never deleted: they are in the backups, and the
record of the transaction keeps the backup clean-up away from them. "Geri koy"
puts back the last ones. Folders GTAForge installed for a mod are not touched.
