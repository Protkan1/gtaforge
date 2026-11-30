# Game build ↔ mod compatibility (design note, 2026-11-30)

Owner request (after M2): show before installing whether a mod fits the
user's game build, and re-check installed mods when the game updates.
Status: **done** (M3.5, closed 2026-11-30, `docs/milestones/M3.5.md`); map signals follow in M4. Suggested milestone: **M3.5**, right
after M3 (see the end).

## Goals

- The user sees a clear compatibility label for every mod in the report,
  before installing.
- A known incompatibility is not installed by default; the user can still
  choose to install it.
- After a game update (build change) installed mods are re-checked; risky
  ones are marked in the Garage and can be **disabled temporarily**.
- Older Legacy builds (including downgraded installs) are supported the
  same way as the newest one. Nothing specific to pirated or cracked
  copies is ever added.

## Build-keyed data

- The build is already read from `GTA5.exe` (`docs/game-detection.md`).
- Everything that depends on the build is keyed by build in `data/`:
  `limits.json` (A24, A31) already is; SHV / SHVDN compatibility
  (M3), the game's DLC pack list (below) and the known-issues list follow
  the same shape: `{ "builds": [ { "build": 3889, ... } ] }`.
- An unknown build never gets a guess: the label is "Uyumluluk
  bilinmiyor" and the limit advisor gives no advice (spec §6, A31).

## Signals

| # | Signal | Source | Strength |
|---|---|---|---|
| 1 | **Game DLC packs the mod depends on** are present in the user's game | the mod's `setup2.xml` / `content.xml` (dependencies, `dlc_<name>:/` paths of other packs); later the archetypes its `.ymap` / `.ytyp` use | strong when a named pack is missing |
| 2 | **Script runtime vs build**: SHV / SHVDN version vs the game build; the SHVDN version a script's assembly references | PE / .NET metadata (M3 3.1, 3.3), `data/` per build | strong |
| 3 | **Readme hints**: "build 3095", "requires the Chop Shop update", game version strings | readme / install text, shown only as a hint | weak, never decides alone |
| 4 | **Known issues** per build (later): mods known to break on a build | `data/known-issues.json`, community data, entries reviewed before they are added | strong for listed mods |

The game's DLC pack names are read **without decryption**: they are the
folder names under `update/x64/dlcpacks/` (92 on the test machine,
e.g. `mp2023_01`, `mp2024_01`) plus the base `x64` / `update` content.
Which pack a build introduced can be stored per build in `data/`
(names only, no game files).

Open points (rule 5, to be confirmed before use; assumption numbers
reserved when work starts):
- The meaning of `setup2.xml` fields that name other packs (e.g.
  `dependencyPackHashes`) and how they relate to pack folder names.
- Reading archetype names from `.ytyp` / `.ymap` resources: needs the
  resource layouts from public documentation (clean room); planned with
  M4 (maps, houses, garages), which is where this matters most.

## Labels

| Label (tr) | When |
|---|---|
| ✓ Sürümünle uyumlu | every signal that can be checked passed (packs present, runtime fits) |
| Uyumluluk bilinmiyor | nothing checkable (most car packs), unknown build, only weak hints |
| ⚠ Daha yeni bir oyun sürümü gerektiriyor (build X+) | a required pack or runtime first appears in build X > the user's build |
| ⚠ Bu sürümle sorun çıkardığı biliniyor | the mod is on the known-issues list for this build |

The last two make the mod **unticked by default** in the report (blocker
style, but overridable with "Yine de kur"). The report export carries the
label and the reason.

## After a game update

- `doctor::track_build` already notices a build change. Then every
  installed mod is re-evaluated with the stored analysis plus the new
  build's data.
- Risky mods get a mark on their Garage card and a Doctor line.
- New action per mod: **"Geçici olarak devre dışı bırak"**. Through the
  journal: the mod's files are moved to the backup (like a disabled
  gameconfig mod, A32) and its merged pack is rebuilt without it;
  "Etkinleştir" puts it back. The mod stays in the Garage, greyed out.
  This sits next to "Son kurulumu geri al" and per-mod removal.

## Milestone

Suggested **M3.5 — Compatibility**, after M3 and before M4:
- M3 already builds signal 2 (SHV / SHVDN vs build) as owner answer 2 and
  3 require; M3.5 generalises it into the label, the default-unticked
  rule, the build-change re-check and temporary disable.
- M4 (maps / houses / garages) is where outdated mods break games most
  often, so the framework should exist before M4 adds the archetype
  signal.
- Signal 4 (community known-issues data) starts as an empty, reviewed file
  in M3.5; filling it is ongoing work.
