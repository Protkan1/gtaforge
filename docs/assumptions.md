# Assumptions and decisions

Rule (spec §14): anything about GTA V formats/behaviour we are not sure of is
written down here and confirmed by the project owner before code depends on it.

Status: **D** = decided by owner · **V** = needs verification in the real game ·
**O** = open question for the owner.

---

## A1 — CodeWalker `magic.dat` is distributed with the engine · D (blocked, see A9)

**Decision (owner, 2026-11-27):** option (a) — ship `magic.dat` the same way
CodeWalker does.

**Rationale:** `magic.dat` (in `CodeWalker.Core/Resources/`) contains the NG
decryption tables (27,472 + 278,528 + 256 + 16 bytes before compression). In
`GTAKeys.cs`, `GenerateMagicData` / `UseMagicData` show how the file is built:

1. The tables are compressed with Deflate.
2. They are AES-encrypted with `PC_AES_KEY`.
3. They are masked with bytes from a PRNG seeded from a hash of `PC_AES_KEY`.

`PC_AES_KEY` itself is not in the file. It is found by scanning the user's own
`GTA5.exe` (`GenerateV2`). Without that executable the file cannot be decrypted
or unmasked, so shipping it does not distribute usable game keys. At runtime the
keys come from the user's `GTA5.exe` and are cached in
`%APPDATA%\app.gtaforge.desktop\cache\keys`.

**Blocked by A9:** CodeWalker's own license status has to be settled before
we can ship any CodeWalker file, `magic.dat` included.

## A2 — OPEN-encrypted add-on `dlc.rpf` loads via OpenIV.asi · V

We assume a `dlc.rpf` that GTAForge builds with **OPEN** encryption (no AES/NG)
and puts under `mods/update/x64/dlcpacks/<name>/` is loaded by the game through
OpenIV.asi. If this holds, `dlc.build` needs no keys and can be tested in CI.
**This is the first item on the M2 manual test list.**

## A3 — gameconfig.xml is produced by patching the user's own file · D

We read the original `gameconfig.xml` from the user's own `update.rpf` and raise
pool sizes using a build-aware table in `data/`. No third-party gameconfig is
redistributed, and the result always matches the installed build.
**Requirement:** the patch must be idempotent (applying it twice gives the same
result as once). This is covered by a test in M4.

## A4 — `update.rpf` editing strategy · V (measure in M2)

The default is to **copy → edit the copy → verify → swap atomically**, with one
"clean" backup taken first. In M2 we measure how long this takes for a 100-car
batch. If it is too slow, we evaluate **in-place editing** protected by the
journal and the clean backup. Disk check: about 2× the size of `update.rpf` must
be free while a transaction runs.

## A5 — Engine runs requests sequentially · D (M0)

See `docs/protocol.md`. Cancellation (`cancel { id }`) will be added along with
the first long-running RPF command (M2).

## A6 — App data folder is `%APPDATA%\app.gtaforge.desktop` · D (M0)

This is Tauri's `app_data_dir` for the bundle identifier `app.gtaforge.desktop`.
It holds logs, the key cache, backups and the SQLite DB.

## A7 — Engine can be orphaned if the app process is killed · O (M1)

`kill_on_drop` and `shutdown()` on `RunEvent::Exit` cover a normal exit. If the
app itself is killed (Task Manager or a crash), Windows does not kill child
processes. Plan for M1: attach the engine to a Win32 Job Object with
`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. This needs a small `unsafe` FFI block,
which means lifting `unsafe_code = "deny"` for that one module. Owner OK needed.

## A8 — Checkout path with an apostrophe · D (dev only)

`tauri-winres` escapes `'` as `\'` in `resource.rc`, and RC.EXE cannot read
that. `build.rs` works around it when `CARGO_TARGET_DIR` points outside the
checkout. See `docs/dev-setup.md`.

## A9 — CodeWalker license · O (blocks M1 `init` / all RPF work)

Found while doing M0 task 0.8, at the pinned submodule commit `485d56b`:

- The repository has **no LICENSE file**, and the GitHub API reports no license.
- `Readme_Src.txt` says: "This source code is released for educational purposes only."
- `Notice.txt` lists `Copyright (c) 2017-2019 dexyfex` with no grant of rights.
  It also lists MIT-licensed third-party parts and a **GPL**-licensed FBX library.
- `CodeWalker.Core/Utils/Fbx.cs` and `FbxConverter.cs` contain that GPL FBX code.

Consequences: we have no written permission to redistribute CodeWalker code in
GTAForge. Linking `CodeWalker.Core` as-is would also pull GPL code into the
shipped engine.

Status in M0: CodeWalker is only a submodule reference. It is **not**
referenced by `RpfEngine`, not built in CI, and not shipped. It does build
cleanly with the .NET 10 SDK (`netstandard2.0`). The options are in
`docs/licenses.md`. The owner decides before M1 `init` starts.
