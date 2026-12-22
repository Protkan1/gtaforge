# Licensing notes

`THIRD_PARTY_NOTICES.md` (repo root) lists what ships in the installer. It is
also the installer's license page and is summarised in the About screen
(`apps/desktop/src/lib/licenses.ts`). This file records decisions and the
dependencies that are coming.

GTAForge itself is under **GPL-3.0-only** since 2026-12-22 (`LICENSE`, the
unchanged text from gnu.org; copyright line "GTAForge contributors").

## Rules

- Never commit secret keys, key-derived data, copyrighted mod files or
  third-party binaries.
- Before adding a dependency that ships with the app, check its license and add
  it to `THIRD_PARTY_NOTICES.md` and `licenses.ts`.
- Do not use code from other RPF tools in `gtaforge-rpf`; it is clean-room (see
  `docs/rpf-format.md`).
- Release builds collect the full license texts of all bundled packages
  (`apps/desktop/scripts/license-texts.mjs`) into `THIRD_PARTY_LICENSES.txt`;
  a package without a text stops the build.

## Decisions

| Topic | Decision | Reason |
|---|---|---|
| RPF library | Own clean-room Rust crate `gtaforge-rpf` | CodeWalker has no license grant ("educational purposes only") and contains GPL code; owner decided not to use it |
| Runtime | Rust only, no .NET sidecar | Owner decision after M0; one toolchain, one process |
| `unsafe` | `forbid` for the whole workspace | Windows APIs only through safe wrapper crates |
| UI kit | shadcn/ui component source copied in (MIT) | It is not a runtime dependency |

## Game prerequisites (Dependencies screen)

GTAForge does **not** bundle any of these and never commits them to the repo.
`data/dependencies.json` stores only metadata: URLs, versions, hashes and file
mappings.

Download policy:
- GTAForge downloads a file itself only when **both** of these hold:
  1. Automated download is allowed (GitHub release assets).
  2. A sha256 is listed for it.
- Otherwise GTAForge opens the official page in the user's browser. The user
  downloads the file and picks it in GTAForge. The file is installed only if its
  sha256 matches a listed hash.
- Nothing without a matching hash is installed or executed.

Terms checked 2026-11-28 (official pages; "not stated" means the page says nothing):

| Dependency | License / terms | Automated download / hotlinking | Checksum source | Our policy |
|---|---|---|---|---|
| Ultimate ASI Loader (ThirteenAG) | MIT ([repo](https://github.com/ThirteenAG/Ultimate-ASI-Loader)) | GitHub release assets are meant for direct download | GitHub asset digest | Direct download v10.0.5 x64 zip, pinned sha256 |
| ScriptHookVDotNet | zlib ([README](https://github.com/scripthookvdotnet/scripthookvdotnet)) | GitHub release assets | GitHub asset digest | Direct download nightly.206 (README: stable 3.6.0 is incompatible with 3258+) |
| Script Hook V (Alexander Blade) | not stated; "(C) Alexander Blade" ([dev-c.com](http://www.dev-c.com/gtav/scripthookv/)) | Direct HTTP file link exists; terms not stated | none published | Page only. **Owner decision 2026-12-21:** the user downloads the official zip and drops it on the Install screen; GTAForge copies the files on the user's own machine and never downloads, keeps or shares them |
| Lenny's Mod Loader (LMS) | `license.txt` in `lml_beta_0414.zip` (read 2026-11-29): "Lenny's Mod Loader User Agreement", G17 Media, all rights reserved. Personal, non-commercial use; copying onto any number of computers allowed; **"You may not copy, modify, rent, sell, distribute or transfer any part of the Software"**; no reverse engineering; LML "may send system data to LCPDFR Online Services for license verification". [LCPDFR terms](https://www.lcpdfr.com/terms/) say nothing about automated downloads | Download goes through a site page | none published; owner's download pinned 2026-11-29 | Owner decision 2026-11-29: GTAForge does not install LML at all. **Replaced by the owner decision of 2026-12-21:** the user downloads the official zip and drops it on the Install screen; GTAForge copies the files into the user's own game folder (personal use on the user's computer), and never downloads, ships, stores (mod store) or shares (`.gfpack`) them. `ModManager` is not installed. The Dependencies tab shows a privacy note: LML may send system data for license verification |
| HeapAdjuster (Dilapidated) | page says "Thanks to the FiveM team for permissions to release this to the public"; no license text ([gta5-mods](https://www.gta5-mods.com/tools/heapadjuster)) | Site page; [gta5-mods terms](https://www.gta5-mods.com/terms) say nothing about hotlinking or automation | VirusTotal link on the page (unverified) | Page only; user-selected file is checked against that hash |
| Menyoo PC 2.0 (ItsJustCurtis et al., original by MAFINS) | GPL-3.0 (`License.txt` in the zip) | gta5-mods page; GitHub `itsjustcurtis/MenyooSP` not checked | none published; owner's download pinned 2026-11-29 | Not needed by GTAForge; page only (test tool) |
| Packfile Limit Adjuster (alloc8or) | not stated ([gta5-mods](https://www.gta5-mods.com/tools/packfile-limit-adjuster)) | Same as above | VirusTotal link on the page (unverified) | Page only; same check. Support listed up to build 2699; 3889 not stated |
| Gameconfig.xml for LML (pnwparksfan/gameconfig) | No LICENSE file in the repo (GitHub reports none). README: "You may redistribute these XMLs in your own mods permitted you give credit and leave all commented lines in the XML intact." | GitHub release assets with digests; LCPDFR 24718 mirror | GitHub digest for the 3889 asset (tag v3899) | **Owner decision 2026-11-29: downloading from GitHub is fine** (README permits redistribution with credit). Credit shown in About and THIRD_PARTY_NOTICES.md (Dilapidated, PNWParksFan, Jax765, RDE Team). Generating the LML `install.xml` comes in M2; until then page only. **Checked again 2026-12-22 (release-blockers 43):** still no licence file; the README permission is for redistribution "in your own mods", which does not clearly cover shipping it inside an app, and the file is an edited game file (rule 6), so it is **not embedded**. Flow: the user downloads the LCPDFR LML package and drops it on the Install screen. **Owner decision 2026-12-22: GTAForge may also download it**, only when the user clicks the button, only from the official `pnwparksfan/gameconfig` GitHub release, one pinned version checked by SHA-256. The file is installed unchanged (credits and comments stay) and is still neither embedded nor redistributed; the added `install.xml` is GTAForge's own and names the authors |
| Vanilla ped and weapon model names (`data/vanilla-peds.json`, `data/vanilla-weapons.json`, M5a) | Same source and terms as the vehicle names: FiveM documentation pages "Ped Models" and "Weapon Models" (`citizenfx/fivem-docs`, no LICENSE file). **Only the model names** were copied (860 peds, 110 weapons), nothing else | One-time extraction 2026-12-05 (blob sha in each JSON file) | — | Used to recognise replace mods (M5a). **Accepted by the owner 2026-12-05**: model names only, technical identifiers; the source stays recorded here |
| Vanilla vehicle model names (`data/vanilla-vehicles.json`) | Source: FiveM documentation page "Vehicle Models" (repo `citizenfx/fivem-docs`, no LICENSE file; GitHub reports none). We copied **only the model names** (916 facts), no display names, hashes, images or text | One-time extraction 2026-11-29 (blob sha in the JSON file) | — | Used for clash warnings (spec §5, M2 2.3b). **Accepted by the owner 2026-12-21**: model names are facts (technical identifiers); kept with the source recorded here and in the JSON file's `source` field |
| Base-game road car classes (`data/vanilla-sounds.json`) | Same FiveM page and repo as above; **only the class headings** with the model names below them (599 facts, 11 classes), no other text | One-time extraction 2026-12-18 (commit sha in the JSON file) | — | The "Oyunun kendi sesleri" list of the sound picker (A118). **Accepted by the owner 2026-12-21**, same terms as the row above; source in the JSON file's `source` field |

Open items:
- Hashes for Script Hook V and LML can only be pinned after someone downloads
  the official file once, with owner approval.

## Upcoming (checked when added)

| Component | Milestone | License note |
|---|---|---|
| `winreg` (registry) | M1 | MIT |
| `wmi` (kind of the game's disk: internal or external) | 0.1.5 | MIT OR Apache-2.0 |
| `keyvalues-parser` (Steam VDF) | M1 | MIT |
| `sysinfo` (process / disk) | M1 | MIT |
| exe version-info reader: a pure-Rust PE parser such as `pelite`, or a safe wrapper | M1 | `pelite`: MIT. Needs checking: no `unsafe` in *our* code, a safe API |
| `rusqlite` (bundled SQLite) | M1 | MIT; SQLite is public domain |
| `sha2` | M1 | MIT OR Apache-2.0 |
| `zip` | M2 | MIT |
| `flate2` with the `zlib-rs` backend (raw DEFLATE for RPF) | RPF-a | MIT OR Apache-2.0 / Zlib; already pulled in by `zip` |
| `sevenz-rust2` (+ `lzma-rust2`) | M2, **in use** (`intake`) | Apache-2.0 (checked 2026-11-29) |
| `rar-reader` =0.1.0 | 2026-12-22 (release-blockers 41), **in use** (`intake::rar`); replaced UnRAR, which is gone | BSD-2-Clause, no dependencies, `unsafe` forbidden. Origin checked, see "RAR reader" below |
| `image` 0.25 (jpeg/png/webp only) + `base64` 0.23 | M2, **in use** (`presentation`, mod thumbnails) | MIT OR Apache-2.0; `zune-jpeg` MIT OR Apache-2.0 OR Zlib (checked 2026-11-29) |
| `motion` 14 (npm) | Redesign, **in use** (UI animations) | MIT (checked 2026-11-29) |
| `@tanstack/react-virtual` 3.14 (npm) | M2-final, **in use** (Garage list virtualisation) | MIT (checked 2026-11-30) |
| Archivo Variable (`@fontsource-variable/archivo` 5.3) | Redesign, **in use** (UI typeface, bundled, never loaded from the internet) | SIL OFL-1.1: may be bundled and shipped with software; the font name stays, the font is not sold on its own (checked 2026-11-29) |
| `quick-xml` | M3 | MIT |
| AES (only if roadmap step (c) is approved) | — | e.g. RustCrypto `aes`: MIT OR Apache-2.0 |
| Heap Adjuster / Packfile Limit Adjuster | M4 | **Not bundled**: users are linked to the official download pages |
| ScriptHookV / SHVDN | M5 | Not bundled; only detected |

## RAR reader (checked 2026-12-22)

- **License:** BSD-2-Clause (`LICENSE`, `NOTICE` in the crate). Compatible
  with GPL-3.0. The notice is reproduced in `THIRD_PARTY_NOTICES.md`. The
  crate has no dependencies and no build script.
- **Origin:** the crate's source is identical to its public repository at the
  commit it names (`8dcf66a`). It says it is a port of libarchive 3.8.11 and
  that no UnRAR code was used or read. We compared it with both sources: 44
  of its 163 messages and 264 of its 537 long identifiers are also in
  libarchive's RAR readers (BSD-2, Tim Kientzle, Andres Mejia, Grzegorz
  Antoniak). What it shares with UnRAR but not with libarchive is 17 common
  words ("dictionaries", "separators", …) and one message. No sign of UnRAR
  code. This is a comparison of names and texts, not a legal opinion.
- **Contents checked before the switch:** 53 local RAR files read by both
  readers; the 782 files both could unpack (2.97 GB) had the same SHA-256.
  After it, 47 of 48 real mod archives were read through GTAForge itself;
  one is a RAR 4 solid archive, which neither this reader nor libarchive
  supports (the user is asked to unpack it).
- **Version:** pinned exactly (`=0.1.0`). It is young: a new version is
  compared with the old one on real archives before it is taken.

## GPL-3.0 audit (2026-12-22)

Every package in `Cargo.lock` that is built for Windows (344, of which 320 end
up in the app) and every npm package in `package-lock.json` (27 in the app,
287 for development only) was listed with its license field. **Nothing
incompatible was found.**

| License | Where | GPL-3.0 |
|---|---|---|
| MIT, ISC, BSD-2/3-Clause, Zlib, 0BSD, Unlicense, CC0, Unicode-3.0 | most packages | compatible (permissive) |
| Apache-2.0 only | `sevenz-rust2`, `lzma-rust2`, `zopfli`, `tao`, `sync_wrapper`, parts of `ring` and `aws-lc-sys`, `class-variance-authority` | compatible with version 3 (not with version 2) |
| MPL-2.0 | `selectors`, `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext` (through Tauri) | compatible: none carries the "Incompatible With Secondary Licenses" notice (searched in their sources) |
| BSD-3-Clause (Microsoft) | WebView2 loader inside `webview2-com-sys` | compatible; read in the WebView2 SDK package. The WebView2 runtime itself is part of the system and not shipped |
| SIL OFL 1.1 | Archivo font | a separate work bundled with the app, which the OFL allows; the font stays under the OFL |
| CC-BY-4.0, BlueOak-1.0.0, MPL-2.0 | `caniuse-lite`, some build tools | development only, not shipped |

The updater in release builds (`docs/updater.md`) adds three packages, all MIT
or Apache-2.0/MIT: `tauri-plugin-updater`, `minisign-verify`,
`windows-registry`.

`aws-lc-sys`: its OpenSSL-derived parts are under Apache-2.0, not the old
OpenSSL license, whose advertising clause would be a problem.

Sources: the packages' own license fields and files, and the FSF's license
list (https://www.gnu.org/licenses/license-list.html, read 2026-12-22). This
is a check of declared licenses, not legal advice.
