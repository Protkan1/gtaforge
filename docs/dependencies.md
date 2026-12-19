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
   opens Doctor → Dependencies once. The user can dismiss the prompt.

## States

| State | Meaning |
|---|---|
| Kurulu (Installed) | Present, no known problem |
| Eksik (Missing) | None of the detect files exist |
| Güncel değil (Outdated) | GTAForge installed an older release than the newest listed one |
| Bu build ile uyumsuz (Incompatible) | A rule matches. ScriptHookVDotNet ≤ 3.6.0 on build ≥ 3258 (SHVDN README). Script Hook V whose FileVersion major ≠ game build |
| Doğrulanamadı (Unverified) | Present, but the detection is an assumption (LML), or the release does not list the current build (HeapAdjuster, Packfile Limit Adjuster on 3889) |

Versions of files the user installed are shown but not compared for
"outdated". Third-party PE versions do not reliably match release names: the
ASI loader shipped with Script Hook V reports `1.0.0.1`, for example.

## Current entries (2026-11-28)

| Dependency | Required | Install | Auto download | Hash |
|---|---|---|---|---|
| Lenny's Mod Loader | yes (LML backend) | copyFiles | no (LCPDFR page) | not known; file layout not known (owner test T1) |
| Ultimate ASI Loader | yes | copyFiles | **yes** (GitHub v10.0.5 x64) | GitHub digest |
| HeapAdjuster | yes | copyFiles | no (gta5-mods page) | VirusTotal link on the page (unverified) |
| Packfile Limit Adjuster | yes | copyFiles | no (gta5-mods page) | VirusTotal link on the page (unverified) |
| Script Hook V | optional | copyFiles | no | not known |
| ScriptHookVDotNet | optional | copyFiles | **yes** (GitHub nightly.206) | GitHub digest |
| RAGE Plugin Hook | optional | pageOnly (2026-12-19, A120) | no; ships inside the LSPDFR download | none; the dropped archive installs as a mod |
| LSPDFR | optional | pageOnly (A120, A121) | no (lcpdfr.com page) | none; the dropped archive installs as a mod |
| ELS | optional | pageOnly (A123) | no (lcpdfr.com page) | none; the dropped archive installs as a mod |
| NativeUI | optional | copyFiles (`scripts/NativeUI.dll`) | **yes** (GitHub 1.9.1 `Release.zip`) | owner's download of the official asset (size matches the API; GitHub gives no digest), MIT |
| OpenIV | optional | ownInstaller | no | not known (site unreachable when checked) |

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
- Script Hook V is `pageOnly` (owner answer 2): detected, the build check
  stays, the user is sent to the official page.
