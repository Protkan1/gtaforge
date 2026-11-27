# Licensing notes

`THIRD_PARTY_NOTICES.md` (repo root) lists what ships in the installer. It is
also the installer's license page and is summarised in the About screen
(`apps/desktop/src/lib/licenses.ts`). This file records decisions and the
dependencies that are coming.

GTAForge itself has no LICENSE file yet. The repo is private, and the owner
will decide on a license later.

## Rules

- Never commit secret keys, key-derived data, copyrighted mod files or
  third-party binaries.
- Before adding a dependency that ships with the app, check its license and add
  it to `THIRD_PARTY_NOTICES.md` and `licenses.ts`.
- Do not use code from other RPF tools in `gtaforge-rpf`; it is clean-room (see
  `docs/rpf-format.md`).
- For a release, generate the full transitive dependency list
  (`cargo about generate`, `npx license-checker --production`). This is planned
  for M7.

## Decisions

| Topic | Decision | Reason |
|---|---|---|
| RPF library | Own clean-room Rust crate `gtaforge-rpf` | CodeWalker has no license grant ("educational purposes only") and contains GPL code; owner decided not to use it |
| Runtime | Rust only, no .NET sidecar | Owner decision after M0; one toolchain, one process |
| `unsafe` | `forbid` for the whole workspace | Windows APIs only through safe wrapper crates |
| UI kit | shadcn/ui component source copied in (MIT) | It is not a runtime dependency |

## Upcoming (checked when added)

| Component | Milestone | License note |
|---|---|---|
| `winreg` (registry) | M1 | MIT |
| `keyvalues-parser` (Steam VDF) | M1 | MIT |
| `sysinfo` (process / disk) | M1 | MIT |
| exe version-info reader: a pure-Rust PE parser such as `pelite`, or a safe wrapper | M1 | `pelite`: MIT. Needs checking: no `unsafe` in *our* code, a safe API |
| `rusqlite` (bundled SQLite) | M1 | MIT; SQLite is public domain |
| `sha2` | M1 | MIT OR Apache-2.0 |
| `zip` | M2 | MIT |
| `sevenz-rust2` | M2 | Apache-2.0 / MIT |
| `unrar` (UnRAR library) | M2 | **UnRAR license**: extraction only, may not be used to build a RAR compressor, not OSI-approved. Allowed to ship; must be listed |
| `quick-xml` | M3 | MIT |
| AES (only if roadmap step (c) is approved) | — | e.g. RustCrypto `aes`: MIT OR Apache-2.0 |
| Heap Adjuster / Packfile Limit Adjuster | M4 | **Not bundled**: users are linked to the official download pages |
| ScriptHookV / SHVDN | M5 | Not bundled; only detected |
