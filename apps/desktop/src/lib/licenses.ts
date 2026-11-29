// Components shipped inside the installer. Keep in sync with THIRD_PARTY_NOTICES.md
// (full texts live there). Only list what is actually bundled.
export interface ThirdParty {
  name: string;
  license: string;
  url: string;
}

export const THIRD_PARTY: readonly ThirdParty[] = [
  { name: "Tauri", license: "MIT OR Apache-2.0", url: "https://tauri.app" },
  { name: "React", license: "MIT", url: "https://react.dev" },
  { name: "React Router", license: "MIT", url: "https://reactrouter.com" },
  { name: "TanStack Query", license: "MIT", url: "https://tanstack.com/query" },
  { name: "Zustand", license: "MIT", url: "https://github.com/pmndrs/zustand" },
  { name: "i18next / react-i18next", license: "MIT", url: "https://www.i18next.com" },
  { name: "Tailwind CSS", license: "MIT", url: "https://tailwindcss.com" },
  { name: "shadcn/ui", license: "MIT", url: "https://ui.shadcn.com" },
  { name: "Radix UI", license: "MIT", url: "https://www.radix-ui.com" },
  { name: "Lucide", license: "ISC", url: "https://lucide.dev" },
  {
    name: "sevenz-rust2, lzma-rust2 (7z)",
    license: "Apache-2.0",
    url: "https://crates.io/crates/sevenz-rust2",
  },
  {
    name: "unrar (Rust bindings)",
    license: "MIT OR Apache-2.0",
    url: "https://crates.io/crates/unrar",
  },
  {
    name: "UnRAR (Alexander Roshal)",
    license: "UnRAR license (extraction only)",
    url: "https://www.rarlab.com",
  },
  {
    name: "tokio, serde, tracing, thiserror",
    license: "MIT OR Apache-2.0",
    url: "https://crates.io",
  },
];

// Not bundled: downloaded from the official source when the user asks for it.
// Credit is a condition of the gameconfig README ("give credit").
export const CREDITS: readonly ThirdParty[] = [
  {
    name: "Gameconfig.xml for LML — Dilapidated, PNWParksFan, Jax765, RDE Team and contributors",
    license: "Redistribution with credit (README)",
    url: "https://github.com/pnwparksfan/gameconfig",
  },
];
