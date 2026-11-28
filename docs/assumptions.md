# Assumptions and decisions

Rule (spec §14): anything about GTA V formats/behaviour we are not sure of is
written down here and confirmed by the project owner before code depends on it.

Status: **D** = decided by owner · **V** = needs verification in the real game ·
**O** = open question for the owner · **X** = obsolete.

---

## A1 — Shipping CodeWalker's `magic.dat` · X

Superseded by A9. GTAForge does not use CodeWalker, so no `magic.dat` ships.
If NG support is ever approved (roadmap step (c) in `docs/rpf-format.md`), all
key material is extracted at runtime from the user's `GTA5.exe` and cached
in AppData, keyed by the exe hash. No key or key-derived table goes into the
repo or the installer.

## A2 — OPEN-encrypted add-on `dlc.rpf` loads via OpenIV.asi · V

We assume a `dlc.rpf` that GTAForge builds with **OPEN** encryption (no AES/NG)
and puts under `mods/update/x64/dlcpacks/<name>/` is loaded by the game through
OpenIV.asi. **This is the first item on the M2 manual test list.**

## A3 — gameconfig.xml is produced by patching the user's own file · D

We read the original `gameconfig.xml` from the user's own `update.rpf` and raise
pool sizes using a build-aware table in `data/`. The patch must be
**idempotent**, and a test in M4 checks this.

Note: reading `update.rpf` needs NG decryption unless the research in A10 finds
another way. M4 depends on how A10 turns out.

## A4 — `update.rpf` editing strategy · V (measure in M2)

The default is: copy → edit the copy → verify → swap atomically, after taking one
clean backup. M2 measures how long this takes for a 100-car batch. If it is too
slow, the alternative is in-place editing protected by the journal and the
clean backup. The disk check requires about 2× the size of `update.rpf` free.

Depends on A10: if dlcpacks can be registered without editing `update.rpf`,
this whole step goes away for add-on installs.

## A6 — App data folder is `%APPDATA%\app.gtaforge.desktop` · D

This is Tauri's `app_data_dir` for the bundle identifier `app.gtaforge.desktop`.

## A7 — Orphaned sidecar process · X

Obsolete: there is no sidecar any more.

## A8 — Checkout path with an apostrophe · D (dev only)

`tauri-winres` writes `'` as `\'` in `resource.rc`, which RC.EXE cannot read.
The owner is moving the repo to `<REPO_DIR>`. Keeping it in place and
setting `CARGO_TARGET_DIR` outside the checkout also works
(`docs/dev-setup.md`).

## A9 — CodeWalker · D

The owner decided (2026-11-27) that GTAForge does not use CodeWalker and will
not ask for permission. The RPF7 library is written from scratch in Rust,
clean-room, from public documentation only. The rules and the disclosure are in
`docs/rpf-format.md`. The submodule and every reference to it have been removed.

## A11 — Enhanced Steam app id and Rockstar registry key · V (partly)

- Steam app id **3240220** for Enhanced was confirmed on the owner's machine
  (2026-11-28). Discovery found and rejected the Enhanced install.
- The Rockstar Launcher key `SOFTWARE\WOW6432Node\Rockstar Games\GTAV Enhanced`
  is still an assumption. The Legacy key `...\Grand Theft Auto V` is the
  well-known one.
- The Epic manifest match uses `DisplayName` / `LaunchExecutable` and is not
  yet verified on a real Epic install.

## A12 — Exe version numbers · D (verified 2026-11-28)

- `GTA5.exe` FileVersion is `1.0.<build>.0`, and the build is the third
  number: 3889 on the owner's machine.
- `ScriptHookV.dll` FileVersion is
  `<legacy build>.<rev>.<enhanced build>.<rev>`: `3889.0.1158.13` for release
  "v3889.0 / 1158.13". For Legacy, the first number must equal the game build.
- pelite word order: see `docs/game-detection.md`.

## A13 — Dependencies without a known hash are never installed · D (proposed)

LML and Script Hook V publish no checksum. GTAForge therefore cannot install
them until a hash is pinned. The owner downloads the official file once, and
we add its sha256 to `data/dependencies.json`. Until then GTAForge only links
to the official page. LML's install file layout is also unknown (test T1 in
`docs/rpf-options.md`).

## A14 — HeapAdjuster / Packfile Limit Adjuster hashes come from VirusTotal links · V

The only hash shown on these pages is inside the VirusTotal link. We assume it
is the hash of the uploaded archive. If the file the owner downloads does not
match, the install is refused, and the hash will be corrected from that
download.

## A10 — Registering dlcpacks without editing `update.rpf` · O (report done, decision pending)

**Result (2026-11-27), see `docs/rpf-options.md`.** Lenny's Mod Loader says it
can do three things without editing `update.rpf`:

- load `dlc.rpf` packs;
- load loose add-on vehicles;
- replace `gameconfig.xml`.

None of this has been tested yet, and LML's license is not stated. Next steps:
the owner runs tests T1–T8, then decides whether to adopt LML as a backend. NG
work (step (c)) stays on hold.

Original question:

Question: can extra dlcpacks be loaded without changing
`update.rpf/common/data/dlclist.xml`? For example, an ASI loader that registers
dlcpacks itself. If so, add-on installs need neither NG decryption nor any
`update.rpf` edits. The findings go into `docs/rpf-options.md`, covering
licenses and compatibility with the latest Legacy build. No code is written
until the owner has seen the report.
