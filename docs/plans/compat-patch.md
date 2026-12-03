# Plan — "Uyumluluk yaması" for legacy SHVDN v2 scripts

**Status (2026-12-03):** step 0 passed in game (A42); the owner approved
the feature. Steps 1–3 are implemented (`crates/gtaforge-core/src/
dotnet_patch.rs`, `compat_patch.rs`, `script_check.rs`, `mod_install.rs`;
UI in `Manifest.tsx` and the Garage). Differences from the plan below: the
choice is not a blocking question but a Yes / No box under the script part
("Hayır" is the default and needs no click; the part installs either way);
refused and forbidden files get an info note. Known-issue entries fixed by
the patch carry `patchFixes` (label `patched`).

## Sources (clean room, public specifications only)

| Source | URL | Accessed | Used for |
|---|---|---|---|
| ECMA-335, 6th edition (June 2012), Partition II §24.2.1–24.2.6, §22.5, §25.3.3 | https://www.ecma-international.org/publications-and-standards/standards/ecma-335/ | 2026-12-02 | metadata root and stream headers, `#~` header and heap-size flags, `#Strings`, `AssemblyRef` row layout, CLI header flags and strong-name signature directory |
| Microsoft, "PE Format" | https://learn.microsoft.com/en-us/windows/win32/debug/pe-format | 2026-12-02 | optional header fields (`SizeOfImage`, `SizeOfHeaders`, `SizeOfInitializedData`, alignments, checksum), section table, data directories 4 / 6 / 14, debug directory entries |

SHVDN's `ScriptDomain.cs` (zlib licence) was read to understand how it
resolves references; no code was taken from it or from any .NET metadata
library.

Owner request (2026-12-02): offer to rewrite, in the user's installed copy
only, the assembly reference `ScriptHookVDotNet` of old v2 script DLLs to
`ScriptHookVDotNet2`, so they load on the SHVDN 3.7 nightly (A42). Plan
only; no code yet.

## Why it should help (and what is still unproven)

- Proven offline (reflection-only, no mod code run): with the legacy name
  resolved to `ScriptHookVDotNet2.dll` 2.11.6, Map Editor (102 types) and
  Working Burger Shot (13 types) load; resolved to the nightly's core
  `ScriptHookVDotNet.dll`, they fail with the same error class as in game.
- SHVDN's own resolver maps any reference whose name starts with
  `ScriptHookVDotNet` (except the exact legacy name at version 2.10+) to the
  v2 API by major version (`ScriptDomain.HandleResolve`, read 2026-12-01).
- Unproven: that the in-game failure is only this. So step 0 is an owner
  A/B with two patched copies before any app feature.

## How it works

1. **Detect** (report time, from our own .NET metadata reader, `pe_facts`):
   an SHVDN script or library DLL whose `AssemblyRef` table has the exact
   name `ScriptHookVDotNet` with major version ≤ 2 (0.0.0.0 counts), **and**
   the game has the 3.7 nightly layout (`ScriptHookVDotNet.dll` core next to
   `ScriptHookVDotNet2.dll`).
2. **Ask**: the script part gets a question "Uyumluluk yaması uygulansın
   mı?" (default **Hayır**), with a short text: what changes (one reference
   name), that only the copy in the game folder changes, the original stays
   in GTAForge's store, and that it can be undone. Stored like other answers
   (`compat_patch:<file>`).
3. **Patch** (install time, only when answered yes): read the stored copy,
   write a patched copy to GTAForge's work folder, install that through the
   journal (backup / temp file / rename / sha256, as every write). The
   store keeps the original; known-issue matching keeps using it.
4. **Rewrite, minimal and checked** (safe Rust, bytes in memory, no
   `unsafe`, no third-party code; layout from ECMA-335 and the PE/COFF
   specification, both public standards):
   - copy the metadata block; append `ScriptHookVDotNet2\0` to the
     `#Strings` heap (re-pad to 4); point the `AssemblyRef` row's Name index
     at it; if that reference's version is below 2.9.0.0 (Map Editor:
     0.0.0.0), write 2.8.0.0, as SHVDN does for the legacy name (step 0:
     under the v2 name SHVDN takes the version as is and fails on major 0,
     A42); nothing else in the tables changes;
   - place the new metadata in a **new read-only section** at the end of the
     image and point the CLI header's MetaData directory at it; IL bodies,
     resources and every other RVA stay where they are;
   - if the section table has no room (Working Burger Shot), grow the
     headers by one `FileAlignment` (512 bytes) and move every section's
     file offset (and the debug directory's file offset) by the same amount;
     RVAs do not change;
   - update `NumberOfSections` and `SizeOfImage`; the PE checksum is 0 in
     both samples (kept 0; recomputed if a DLL has one).
5. **Verify before installing**: our reader re-reads the patched file
   (same number of types / methods / tables, the one reference renamed,
   every other byte range of the original image identical); and an
   automatic test loads it reflection-only where available.
6. **Undo**: disable, remove, "son kurulumu geri al" and "her şeyi temiz
   duruma döndür" work as for any file; answering **Hayır** later and
   re-installing puts the original back. The Garage shows "uyumluluk yaması
   uygulandı" on the part.

## Refused (never patched)

- **Strong-name signed** DLLs (CLI flag or strong-name signature): any
  change breaks the signature and the identity other assemblies expect.
- **Authenticode-signed** DLLs (certificate table present).
- **Not IL-only** (mixed C++/CLI, e.g. `irrKlang.NET4.dll`): native code and
  fixups.
- `#Strings` heap within 19 bytes of 65 536 (its index width would change,
  so every table would have to be rewritten).
- Anything our reader cannot fully parse, or where the re-read check finds
  any other difference.
- DLLs that do not reference the legacy name, or when SHVDN is not the 3.7
  nightly layout (nothing to fix).

## When it will not help

- Scripts that also use v2 APIs that the nightly's v2 layer changed or
  dropped: they then load but may fail later (exceptions in the SHVDN log).
- Scripts that load assemblies by name at run time or check their own
  file hash / references.
- Scripts that need things outside SHVDN (missing interiors, other mods,
  game data): Working Burger Shot also needs the Burger Shot interior.
- A newer SHVDN may fix the resolution itself; then the patch is not needed
  (the check in 1. then offers nothing).

## Licence and ethics

- The patch changes one reference name in the user's own installed copy,
  for interoperability with the user's own SHVDN; the mod is never
  redistributed, the downloaded archive and GTAForge's stored copy are not
  changed, and it is undoable. Similar to a binding redirect, done in the
  file because SHVDN does not read redirects for scripts.
- Many mod pages forbid modifying or re-uploading their files. A private
  change for the user's own use is a different thing from re-uploading, but
  GTAForge is not a lawyer: the question text says the file is changed, the
  default is "no", and the user decides per mod. Owner decision needed on
  whether to offer it at all (and in which wording).
- Clean room: no code from SHVDN, dnlib, Mono.Cecil, CodeWalker or other
  tools; only the public ECMA-335 / PE-COFF specifications (listed with
  access dates when implemented). SHVDN's resolver was read to understand
  the behaviour, not copied.

## Steps and tests

0. **Owner A/B first** (before any feature): a one-off command in the
   `stress` example builds patched copies of the two DLLs into
   `<WORK_DIR>`; Claude checks them reflection-only (all types load,
   reference renamed) and installs them through the journal (as in A36);
   the owner tests in game (Burger Shot cashier, Highway outpost). If they
   still fail, stop here and record it in A42.
1. Core `dotnet_patch` module: parser for the tables needed (`AssemblyRef`
   row size from the heap-size flags and table row counts), the rewrite,
   the re-read check. Unit tests on synthetic DLLs (`pe_facts::test_files`):
   PE32 and PE32+, with and without header room, a debug directory, the
   refusals (strong name, Authenticode, mixed-mode, heap near 64 KiB), a
   DLL without the legacy reference (unchanged).
2. Handler / report: detection, the question, the Garage label. UI tests.
3. Install path: patched copy through the journal; fault-injection test
   (fails after write / after rename leave the game unchanged); disable /
   enable / remove / reset; the store keeps the original (hash test).
4. Rehearsal on the game copy with the owner's two DLLs: patched, all
   types load reflection-only, removed with no difference.
5. Owner in-game test list (short).
