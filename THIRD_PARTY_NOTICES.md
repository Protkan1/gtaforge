# Third-Party Notices

GTAForge bundles the components listed below. Each one is used under its own
license. The table is a summary for information only; the authoritative text is
the license that ships with each component (linked in the table).

GTAForge is not affiliated with Rockstar Games or Take-Two Interactive.
Grand Theft Auto and related marks belong to their respective owners.

## Bundled in the installer

| Component | License | Source |
|---|---|---|
| Tauri (runtime + plugins) | MIT OR Apache-2.0 | https://github.com/tauri-apps/tauri |
| Microsoft WebView2 (system component, not redistributed) | Microsoft | https://developer.microsoft.com/microsoft-edge/webview2/ |
| React, React DOM | MIT | https://github.com/facebook/react |
| React Router | MIT | https://github.com/remix-run/react-router |
| TanStack Query | MIT | https://github.com/TanStack/query |
| Zustand | MIT | https://github.com/pmndrs/zustand |
| i18next, react-i18next | MIT | https://github.com/i18next |
| Tailwind CSS | MIT | https://github.com/tailwindlabs/tailwindcss |
| shadcn/ui (copied component source) | MIT | https://github.com/shadcn-ui/ui |
| Radix UI | MIT | https://github.com/radix-ui/primitives |
| Lucide icons | ISC | https://github.com/lucide-icons/lucide |
| Motion (animations) | MIT | https://github.com/motiondivision/motion |
| TanStack Virtual (list virtualisation) | MIT | https://github.com/TanStack/virtual |
| Archivo typeface (via @fontsource-variable/archivo) | SIL Open Font License 1.1 | https://github.com/Omnibus-Type/Archivo |
| class-variance-authority, clsx, tailwind-merge | Apache-2.0 / MIT / MIT | npm |
| Rust crates: serde, tracing, tracing-subscriber, tracing-appender, thiserror | MIT OR Apache-2.0 | https://crates.io |
| sevenz-rust2, lzma-rust2 (7z extraction) | Apache-2.0 | https://crates.io/crates/sevenz-rust2 |
| unrar, unrar_sys (Rust bindings); `unrar` 0.5.8 as a copy with one bug fix (`third_party/unrar/PATCHES.md`) | MIT OR Apache-2.0 | https://crates.io/crates/unrar |
| image, png, image-webp, zune-jpeg and their helpers (mod thumbnails) | MIT OR Apache-2.0 (zune-jpeg also Zlib) | https://crates.io/crates/image |
| base64 | MIT OR Apache-2.0 | https://crates.io/crates/base64 |
| UnRAR library by Alexander Roshal (bundled C++ source, unmodified, RAR extraction only) | UnRAR license (see below) | https://www.rarlab.com |

## Downloaded at the user's request (not bundled)

| Component | Terms | Source |
|---|---|---|
| Gameconfig.xml for LML, by **Dilapidated** (original gameconfig adjustments), **PNWParksFan** and **Jax765** (game updates), the **RDE Team**, and contributors (alexguirre, CamxxCore, Unknown, Cass) | README: redistribution allowed with credit, all commented lines in the XML kept intact | https://github.com/pnwparksfan/gameconfig |

GTAForge never installs Lenny's Mod Loader; it only detects it (its user
agreement forbids copying or transferring the software).

A complete, machine-generated list of transitive Rust and npm dependencies will
be produced at release time (`cargo about` / `license-checker`); this is tracked
in `docs/licenses.md`.

## UnRAR license

GTAForge uses the UnRAR source code, unmodified, only to extract RAR
archives. From the UnRAR license: "UnRAR source code may be used in any
software to handle RAR archives without limitations free of charge, but
cannot be used to develop RAR (WinRAR) compatible archiver and to re-create
RAR compression algorithm, which is proprietary." All copyrights to RAR and
UnRAR belong to Alexander Roshal. The full license text ships with the
`unrar_sys` crate (`vendor/unrar/license.txt`).
