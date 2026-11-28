# A2 — A GTAForge-built OPEN `dlc.rpf` loads in the game · PASS (2026-11-29)

Assumption A2 (`docs/assumptions.md`), run through LML (T2 setup) instead of
OpenIV.asi, which is not installed.

## How the archives were made

1. The LEGACY `dlc.rpf` of the avantcps add-on (see T2) was unpacked with
   GTAForge's own reader: `rpftool extract` (nested `vehicles.rpf` and
   `avantcps_mods.rpf` become folders named `*.rpf`).
2. The folder was packed again with GTAForge's writer (`Builder::from_dir`):
   - **A2a** `rpftool pack` (no compression): 33 199 616 bytes, sha256
     `e747707cd0f8bb868568a69de73e621ef9f56d35145fbed2c251e1d40d52268a`
   - **A2b** `rpftool pack --deflate` (raw DEFLATE for `.meta`/`.xml`):
     31 327 744 bytes, sha256
     `632cbfbe2964bfefd1e5d0d5a8bceaf4542d3882bdbc68eab680ced69259b83e`
3. Each replaced `lml\avantcps\dlc.rpf` with the T2 `install.xml`
   (`<DlcRpf>dlc.rpf</DlcRpf>`). The T3 loose-file mod was moved out first.

## Result

| Run | Spawn (Menyoo) | Look / lights / handling / ", SUVs" label | Crash | `vfs.log` |
|---|---|---|---|---|
| A2a, stored | yes | same as T2 | no | `addonDLC:/avantcps/dlc.rpf`, nested `vehicles.rpf` and `avantcps_mods.rpf` opened, `handling.meta` mounted; only the mod's own two WARNs (as in T2) |
| A2b, deflate | yes | same as T2 | no | same as A2a |

`update\update.rpf` sha256 `913a3353…ddc0` unchanged throughout.

**A2 passes**: the game (through LML, without OpenIV.asi) loads OPEN
archives written by `gtaforge-rpf`, both stored and deflated, including
nested archives and resource entries.

## Layout facts this confirms

Compared with `rpftool inspect` on the original pack (made by another tool):

| Item | Original pack | GTAForge pack | Game accepts ours |
|---|---|---|---|
| Root entry 0, name offset 0, empty name | yes | yes | yes (A15) |
| Name table padded to 16 | yes (208) | yes (224) | yes (A15) |
| Children of a directory contiguous and sorted | yes | yes | yes (A16) |
| Entry order | children runs, not breadth-first | breadth-first | yes: order between runs does not matter (A16) |
| Name strings shared between entries | yes (`levels`, `gta5`) | no | yes |
| Data order / free space | not in TOC order; ~20 MB unused space in nested `vehicles.rpf` | TOC order, packed | yes (A15) |
| Nested archives | stored (csize 0) | stored | yes (A16) |
| Binary compression | raw DEFLATE, compressed sizes within a few bytes of ours | same | yes (A18) |
| Resource data | starts with RSC7 header; header flags equal the entry flags | byte-identical copies | yes |

No resource of 16 MiB or more exists in this car (largest 11 099 575 bytes in
LEGACY, 10 930 266 in ENHANCED), so **A19 stays open**.
