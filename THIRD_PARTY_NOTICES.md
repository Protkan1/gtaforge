# Third-Party Notices

GTAForge bundles the components below. Each is used under its own license; the
summary here is informational, and the authoritative text is the license shipped
with each component (linked).

GTAForge is not affiliated with Rockstar Games or Take-Two Interactive.
Grand Theft Auto and related marks belong to their respective owners.

## Bundled in the installer

| Component | License | Source |
|---|---|---|
| Tauri (runtime + plugins) | MIT OR Apache-2.0 | https://github.com/tauri-apps/tauri |
| Microsoft WebView2 (system component, not redistributed) | Microsoft | https://developer.microsoft.com/microsoft-edge/webview2/ |
| .NET Runtime (self-contained in RpfEngine.exe) | MIT | https://github.com/dotnet/runtime |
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
| Rust crates: tokio, serde, serde_json, tracing, tracing-subscriber, tracing-appender, thiserror | MIT OR Apache-2.0 | https://crates.io |

A complete, machine-generated list of transitive Rust and npm dependencies will
be produced at release time (`cargo about` / `license-checker`) — tracked in
`docs/licenses.md`.

## Not bundled (pending decision)

- **CodeWalker** (dexyfex) — present only as a git submodule reference for
  evaluation; not compiled into or shipped with GTAForge. See `docs/licenses.md`.
