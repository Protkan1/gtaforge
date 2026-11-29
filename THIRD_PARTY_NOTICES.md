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
| class-variance-authority, clsx, tailwind-merge | Apache-2.0 / MIT / MIT | npm |
| Rust crates: serde, tracing, tracing-subscriber, tracing-appender, thiserror | MIT OR Apache-2.0 | https://crates.io |

## Downloaded at the user's request (not bundled)

| Component | Terms | Source |
|---|---|---|
| Gameconfig.xml for LML, by **Dilapidated** (original gameconfig adjustments), **PNWParksFan** and **Jax765** (game updates), the **RDE Team**, and contributors (alexguirre, CamxxCore, Unknown, Cass) | README: redistribution allowed with credit, all commented lines in the XML kept intact | https://github.com/pnwparksfan/gameconfig |

GTAForge never installs Lenny's Mod Loader; it only detects it (its user
agreement forbids copying or transferring the software).

A complete, machine-generated list of transitive Rust and npm dependencies will
be produced at release time (`cargo about` / `license-checker`); this is tracked
in `docs/licenses.md`.
