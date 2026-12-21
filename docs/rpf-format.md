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

All sources are documentation pages (prose and field tables). No source code
of any RPF tool was opened while writing `gtaforge-rpf`. Code snippets that
appear inside S3/S4 were skipped.

| # | Source | Accessed | Used for |
|---|---|---|---|
| S1 | GTAMods Wiki, "RPF archive", https://gtamods.com/wiki/RPF_archive (CC BY 4.0; last edited 2026-11-21) | 2026-11-28 | RPF7 magic `0x52504637`. The page has no other RPF7 details (only RPF0/RPF2). |
| S2 | Bobrokus, "rpf7-docs" README, https://github.com/Bobrokus/rpf7-docs (Markdown only, CC BY-SA 4.0, marked WIP) | 2026-11-28 | Header fields (magic, entry count, names size, encryption); encryption tags NONE/OPEN/AES/NG; 16-byte directory and file entries; directory marker `0x7FFFFF`; offsets in 512-byte units; compressed size vs. original size fields. |
| S3 | "GTA V RAGE File Formats", Part 1 "RPF archives", https://blancodagoat.dev/gtav-rage-formats/rpf-archives/ (© Blanco; no licence stated) | 2026-11-28 | Names word bit layout (bits 0-27 length, bits 28-30 name-offset shift, bit 31 unused); directory ident `0x7FFFFF00`; binary vs. resource detection by bit 31 of the second dword; field bit positions; 23-bit offsets and the `0x7FFFFF` sentinel; per-file encryption flag 0/1; "compressed when the compressed-size field is non-zero"; raw DEFLATE without zlib header; resource size sentinel `0xFFFFFF` and the size-rebuild formula (see A19). |
| S4 | Same site, Part 2 "Resources", https://blancodagoat.dev/gtav-rage-formats/resources/ | 2026-11-28 | RSC7 header: 16 bytes, magic `"RSC7"`, version, system flags, graphics flags; `.y*` files must be stored as resource entries with the header intact. |
| S6 | GTAMods Wiki, "GXT2", https://gtamods.com/wiki/GXT2 (CC BY 4.0; last edited 2021-11-23) | 2026-11-29 | GXT2 text layout: `2TXG`, entry count, `(hash, offset from file start)` pairs sorted by hash, second `2TXG` block, NUL-terminated texts (used by `presentation::parse_gxt2`). The page does not name the hash; see A28 |
| S5 | ZenHAX forum, "GTA 5 RPF7 File Format" (Aidan729, 2015-07-01), http://zenhax.com/viewtopic.php@t=1113.html | 2026-11-28 | Confirms the RSC7 header field order (magic, type/version, system flag, graphics flag). Its archive structs describe an older layout and were not used. |

Tried but not usable: the GTAForums "RPF 7/8" documentation thread
(https://gtaforums.com/topic/917813-rpf-78/) is behind a bot check, so it was
not read. ragekit.dev/formats/rpf has no technical details.

**Provenance note (A20).** S2 and S3 both say they were written with the help
of CodeWalker's source code. We used only the facts they document, in our own
words and our own code; nothing was copied from them. **Decision (owner,
2026-12-21):** taking facts from public format documentation is acceptable,
even when that documentation was written with the help of another tool's
source code; reading or adapting that tool's code stays forbidden (A20 D).

## Roadmap

| Step | Scope | Status |
|---|---|---|
| (a) | RPF7 OPEN read + write: header, TOC, name table, directory/binary/resource entries, nested RPFs, round-trip tests. Enough to build an add-on `dlc.rpf`. | done (2026-11-28); in-game check pending (A2) |
| (b) | Research how to extend `dlclist.xml` without editing `update.rpf` (ASI loaders that register dlcpacks: licenses, compatibility with the latest Legacy build). Report in `docs/rpf-options.md`, no code. | done; owner decision pending |
| (c) | NG-encrypted read/write, only if (b) finds no way. Keys are extracted at runtime from the user's `GTA5.exe` and cached in AppData, keyed by the exe hash. Nothing key-derived ships. **Needs owner approval before any work starts.** | blocked on (b) + approval |

## Format notes

Each statement cites its source as [Sn] or an assumption as [An]
(`docs/assumptions.md`).

### Byte order and overall layout

- All integers are little-endian. The magic `0x52504637` is stored as the
  bytes `37 46 50 52`, "7FPR" [S1][S3].
- Layout: 16-byte header, then `entry_count` 16-byte TOC entries, then the name
  table, then file data [S2][S3].
- File data offsets are in 512-byte blocks [S2][S3].

### Header (16 bytes) [S2][S3]

| Offset | Type | Field |
|---|---|---|
| 0 | u32 | magic `0x52504637` |
| 4 | u32 | entry count, root included |
| 8 | u32 | names word: bits 0-27 name-table length in bytes; bits 28-30 name-offset shift; bit 31 unused [S3] |
| 12 | u32 | encryption tag: `0` none, `0x4E45504F` "OPEN", `0x0FFFFFF9` AES, `0x0FEFFFFF` NG |

We read NONE and OPEN and write OPEN. AES/NG give `Error::Encrypted`.

### Entries (16 bytes each)

The second dword picks the kind [S3]: `0x7FFFFF00` = directory; otherwise
bit 31 clear = binary file, set = resource file.

| Kind | Bytes 0-7 | Bytes 8-11 | Bytes 12-15 |
|---|---|---|---|
| Directory [S2][S3] | u32 name offset, u32 `0x7FFFFF00` | u32 first child index | u32 child count |
| Binary [S2][S3] | bits 0-15 name offset, 16-39 compressed size (0 = stored), 40-63 offset in blocks | u32 uncompressed size | u32 encrypted (0/1) |
| Resource [S3] | bits 0-15 name offset, 16-39 size, 40-62 offset in blocks, bit 63 = 1 | u32 system flags | u32 graphics flags |

- Only 23 offset bits are usable; `0x7FFFFF` is a sentinel [S3]. Our writer
  keeps offsets below it, so a binary entry can never look like a directory.
  The archive limit is therefore about 4 GB.
- A binary entry is compressed when its compressed-size field is non-zero; the
  data is raw DEFLATE without a zlib header [S3].
- A per-file encryption flag of 1 means the data is encrypted [S3]. We refuse
  to read such entries; any value other than 0/1 is corrupt.
- Resource size `0xFFFFFF` is a sentinel: the real size is rebuilt from the
  first 16 data bytes [S3]. Unverified; our reader implements it, our writer
  refuses such resources (A19).

### Names [S3]

- A name is NUL-terminated; its offset is `name_offset << shift`.
- We decode names as UTF-8 and refuse empty names, `.`/`..`, separators,
  NUL, and names over 1024 bytes [A17]. Paths are matched ASCII
  case-insensitively; a duplicate path (ignoring case) is corrupt [A17].

### Resources [S3][S4][S5]

- A resource entry's data starts with the 16-byte RSC7 header: magic `"RSC7"`,
  version, system flags, graphics flags. The entry repeats both flag words.
- `.y*` files must be stored as resource entries with the header intact [S4].
  Our builder stores any file that starts with an RSC7 header as a resource,
  byte for byte, so reading it back gives the same bytes as the loose file.
  We do not decode resource payloads or flag-encoded page sizes.

### What our writer produces (assumptions A15, A16, A18)

- Entry 0 is the root directory, name offset 0, empty name.
- Entries are laid out breadth-first. Each directory's children are one
  contiguous run, sorted by lower-cased name.
- The name table is padded with zeros to a multiple of 16 bytes; the header
  stores the padded length. If 16-bit offsets do not fit, the smallest shift
  that fits is used and names are aligned to `1 << shift`.
- Data starts at the first 512-byte boundary after the name table. Each file
  starts on a block boundary and is zero-padded to the next one.
- Nested archives are stored as uncompressed binary entries; their offsets
  are relative to their own start.
- Binary files are stored uncompressed by default; `Compression::Deflate`
  compresses a file only when that makes it smaller, and never `.rpf` files.
- `Builder::from_dir` maps a folder tree onto an archive; a folder whose name
  ends in `.rpf` becomes a nested archive.
- Output is deterministic (no timestamps, fixed order).

### Reader bounds (untrusted input)

Checked before use: header length; entry count (default max 2^20); name-table
length (default max 64 MiB); TOC and names inside the file; every child range;
each entry reached at most once (no cycles); directory depth (64); nesting
depth (8); every data range inside the archive and after the name table;
decompressed size exactly as declared, capped at 2 GiB by default (no deflate
bombs). `extract_all` also refuses names that are not valid Windows file
names before it writes anything. `tests/corrupt.rs` runs every truncation and
thousands of random mutations of a fixture archive.
