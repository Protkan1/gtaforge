# Licensing notes

`THIRD_PARTY_NOTICES.md` (repo root) lists what ships in the installer. It is
also the installer's license page and is summarised in the app's About screen
(`apps/desktop/src/lib/licenses.ts`). This document records why components were
chosen and which questions are still open.

## Rules

- Never commit secret keys, copyrighted mod files or third-party binaries.
- Before adding a dependency that ships with the app, check its license and add
  it to `THIRD_PARTY_NOTICES.md` and `licenses.ts`.
- For a release, generate the full transitive list (`cargo about generate` for
  Rust, `npx license-checker --production` for npm). This step is planned for
  the M7 installer work.

## Decisions

| Topic | Decision | Reason |
|---|---|---|
| .NET version | .NET 10 LTS (SDK pinned to 10.0.404 in `global.json`) | .NET 8 support ended on 2026-11-10 |
| Test assertions | xUnit's own `Assert` | FluentAssertions 8+ has a commercial license |
| Test runner | xUnit v3 on Microsoft.Testing.Platform | VSTest is unsupported with the .NET 10 SDK and xUnit v3 4.x |
| UI kit | shadcn/ui component source copied in (MIT) | it is not a runtime dependency |

## Open: CodeWalker (blocks RPF work, see assumptions A9)

What we found: the repository has no license file, the source readme says
"educational purposes only", and `CodeWalker.Core` contains GPL-licensed FBX
code. Options:

1. **Ask dexyfex for written permission.** This could be a license file added
   upstream or a permission email kept in `docs/legal/`. With permission, we
   keep the plan unchanged and use `CodeWalker.Core`. The GPL FBX files would
   still have to be excluded from our build (we don't need them) or GPL
   accepted.
2. **Write our own RPF7 library.** It would be clean-room code written from the
   public format documentation and kept in `engine/` (or in Rust). It must
   handle OPEN/AES/NG encryption, the TOC, resource flags and nested RPFs. NG
   decryption needs key tables from the user's exe, so the key extraction would
   also be our own work. That is the biggest effort and risk, but there are no
   licensing questions.
3. **Use CodeWalker anyway, for private/personal use only.** This is acceptable
   only if GTAForge is never distributed. It conflicts with spec §7 (shareable
   packs) and with publishing installers.

Recommendation: start (1) now, because it costs nothing. If no answer arrives
before M2, fall back to (2). M1 game detection and Doctor do not depend on RPF
code and can go ahead; only `init` and `rpf.*` wait.

## Upcoming (checked when the dependency is added)

| Component | Milestone | License note |
|---|---|---|
| `zip` crate | M2 | MIT |
| `sevenz-rust2` | M2 | Apache-2.0 / MIT |
| `unrar` crate (UnRAR library) | M2 | **UnRAR license**: extraction only, may not be used to build a RAR compressor; not OSI. Allowed to ship, must be listed. |
| `rusqlite` (bundled SQLite) | M1 | MIT; SQLite is public domain |
| `quick-xml` | M3 | MIT |
| `sha2` | M1 | MIT OR Apache-2.0 |
| Heap Adjuster / Packfile Limit Adjuster | M4 | **Not bundled**: we link users to the official download pages and install the file they download |
| ScriptHookV / SHVDN | M5 | Not bundled; detected only |
