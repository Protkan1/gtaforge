# Detection engine and handlers

How GTAForge recognises what is inside a mod (M2). Code:
`crates/gtaforge-core/src/engine.rs`, `handlers/`.

## Flow

```
archive / folder ─► intake (unpack, limits) ─► ModTree (files + sniffed kinds)
   ─► every Handler::detect(tree) ─► claims ─► resolver ─► Analysis (report)
```

- **Handlers prove, they do not guess.** A handler claims only files it
  can explain. Everything else is `unclaimed` and is never installed unless
  the user maps it by hand (mapping screen, A30).
- A **claim** carries: the files it installs, `ignored` files (with a
  reason), a `score` (0–100; below 70 the user must check, `CONFIDENT`),
  `evidence`, `warnings` (real problems), `infos` (neutral facts, A29), an
  optional `question` (e.g. which variant), an optional `blocker` (cannot
  be installed, e.g. an encrypted pack) and handler `detail`.
- Notes are **codes with arguments**; the UI translates them
  (`report.<kind>.<code>` in `i18n/locales`).
- The **resolver** reports files claimed twice (`overlaps`), files nobody
  claimed, author notes (`readme`, `install.txt`, shown, never acted on) and
  extras (pictures).

## Answers

The user's answers are stored per mod id (`answers.rs`, table
`mod_answer`) and applied on every analysis, so a re-install does not ask
again:

| Key | Value | Used by |
|---|---|---|
| `variant:<group>` | chosen variant folder | `handlers::with_answers` → `VehicleHandler::choices` |
| `conflict:<kind>:<value>` | `skip` or `rename:<name>` | conflicts in the report and the install |
| `map:<file>` | `root` or `scripts` | manual mappings (`mod_install::MapTarget`) |

## Vehicle handler (`handlers/vehicle.rs`)

- Add-on packs (`dlc.rpf`, OPEN only; NG/AES packs are blocked with an
  explanation) and loose cars (`.yft`/`.ytd` with `vehicles.meta`).
- Reads `setup2.xml`, `content.xml`, `vehicles.meta`, `handling.meta`,
  `carvariations.meta`, `carcols.meta`; counts handling items for the limit
  advisor; flags resources of 16 MiB or more (A19 rule: installed as
  shipped, in a folder of their own).
- Variants: FiveM (`fxmanifest.lua`), `Replace` and Enhanced copies are
  ignored; the shallowest add-on copy wins; equal copies raise a
  `choose_variant` question.
- Warnings: missing model / `_hi` LOD / content files, broken XML
  (tolerated), no name text, no vehicle models, an engine sound that is
  neither in the mod nor a base-game car. Information: a base-game engine
  sound, a large resource installed separately.

## Adding a handler (M3+)

1. Implement `Handler` (`id`, `detect`); return claims only for files you
   can prove.
2. Add a `PartDetail` variant if the install needs handler facts.
3. Register it in `handlers::with_answers`.
4. Tests on fixtures built in code (no real mods in the repo).
5. Map the claim to a `journal::Plan` in the install step; never write the
   game folder any other way.
