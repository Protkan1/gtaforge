# RPF7 format notes (clean-room)

`crates/gtaforge-rpf` is written **only** from publicly available format
documentation. This file lists every source used and what was taken from it.
Facts that are inferred rather than documented are marked as such and also
recorded in `docs/assumptions.md`.

## Clean-room rules

1. **Do not read, copy or adapt source code of other RPF tools.** This covers
   CodeWalker, OpenIV, RageLib, gtautil, SparkIV, ArchiveFix, and any fork or
   port of them. Format *documentation* (wikis, written specs) is allowed.
2. **Cite every source** below, with its URL, the date accessed and what was
   used from it.
3. **Write tests from the documentation as well.** Round-trip tests use only
   archives that our own writer produces, or synthetic byte layouts built from
   the documented structures.
4. **Never put real game archives, keys or key-derived tables in the repo or
   the installer** (see roadmap step (c)).
5. **Disclosure.** During the M0 licence review, the lead development session
   read a few CodeWalker files:
   - `CodeWalker.Core.csproj`
   - `Notice.txt` and `Readme_Src.txt`
   - in `GTAKeys.cs`, the functions that generate and use `magic.dat`: the
     layout of the key-table blob, how it is AES-encrypted and masked with a
     PRNG, and the table sizes

   It did not read CodeWalker's RPF reading or writing code. To keep the
   boundary clean:
   - **`gtaforge-rpf` is implemented in sessions that have not seen any
     CodeWalker code.**
   - Roadmap step (c), NG encryption and key extraction, must likewise be
     written without anything taken from `GTAKeys.cs`.

## Sources

| # | Source | Accessed | Used for |
|---|---|---|---|
| — | *(filled in by the 3a/3b work)* | | |

## Roadmap

| Step | Scope | Status |
|---|---|---|
| (a) | RPF7 OPEN read + write: header, TOC, name table, directory/binary/resource entries, nested RPFs, round-trip tests. Enough to build an add-on `dlc.rpf`. | pending |
| (b) | Research how to extend `dlclist.xml` without editing `update.rpf` (ASI loaders that register dlcpacks: licenses, compatibility with the latest Legacy build). Report in `docs/rpf-options.md`, no code. | pending |
| (c) | NG-encrypted read/write, only if (b) finds no way. Keys are extracted at runtime from the user's `GTA5.exe` and cached in AppData, keyed by the exe hash. Nothing key-derived ships. **Needs owner approval before any work starts.** | blocked on (b) + approval |

## Format notes

*(Written as the work goes along. Each statement cites its source by number.)*
