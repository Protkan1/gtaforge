# Third-Party Notices

GTAForge itself is Copyright (C) 2026 GTAForge contributors and licensed under
the GNU General Public License, version 3 only (`LICENSE`, installed as
`LICENSE.txt`). Source code: https://github.com/Protkan1/gtaforge

GTAForge bundles the components listed below. Each one is used under its own
license. The table is a summary for information only; the authoritative text is
the license that ships with each component (linked in the table).

GTAForge is not affiliated with Rockstar Games or Take-Two Interactive.
Grand Theft Auto and related marks belong to their respective owners.

## Bundled in the installer

| Component | License | Source |
|---|---|---|
| Tauri (runtime + plugins) | MIT OR Apache-2.0 | https://github.com/tauri-apps/tauri |
| Microsoft WebView2 loader (the WebView2 runtime is a system component, not redistributed) | BSD-3-Clause (Microsoft) | https://developer.microsoft.com/microsoft-edge/webview2/ |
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
| rar-reader 0.1.0 (RAR extraction; Rust port of libarchive's RAR readers) | BSD-2-Clause (see below) | https://crates.io/crates/rar-reader |
| image, png, image-webp, zune-jpeg and their helpers (mod thumbnails) | MIT OR Apache-2.0 (zune-jpeg also Zlib) | https://crates.io/crates/image |
| minisign-verify (signature check of updates) | MIT | https://crates.io/crates/minisign-verify |
| base64 | MIT OR Apache-2.0 | https://crates.io/crates/base64 |

## Downloaded at the user's request (not bundled)

| Component | Terms | Source |
|---|---|---|
| Gameconfig.xml for LML, by **Dilapidated** (original gameconfig adjustments), **PNWParksFan** and **Jax765** (game updates), the **RDE Team**, and contributors (alexguirre, CamxxCore, Unknown, Cass) | README: redistribution allowed with credit, all commented lines in the XML kept intact | https://github.com/pnwparksfan/gameconfig |

GTAForge never installs Lenny's Mod Loader; it only detects it (its user
agreement forbids copying or transferring the software).

The full license texts of every bundled Rust and npm package are in
`THIRD_PARTY_LICENSES.txt`, installed next to the app; each release build
collects them from the packages themselves.

## rar-reader license

RAR archives are read by `rar-reader`, a Rust port of the RAR readers of
libarchive (https://www.libarchive.org). Its PPMd code goes back to public
domain code by Igor Pavlov and Dmitry Shkarin, and its BLAKE2 code to
reference code by Samuel Neves (CC0). It holds no UnRAR code.

```
Copyright (c) 2003-2007 Tim Kientzle
Copyright (c) 2011 Andres Mejia
Copyright (c) 2018 Grzegorz Antoniak (http://antoniak.org)
Copyright (c) 2026 Josh Lambert
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR(S) ``AS IS'' AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
IN NO EVENT SHALL THE AUTHOR(S) BE LIABLE FOR ANY DIRECT, INDIRECT,
INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
