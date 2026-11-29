import type { RouteObject } from "react-router";
import { Layout } from "@/components/Layout";
import { AboutPage } from "@/pages/AboutPage";
import { DoctorPage } from "@/pages/DoctorPage";
import { InstallPage } from "@/pages/InstallPage";
import { InstalledModsPage } from "@/pages/InstalledModsPage";
import { PacksPage } from "@/pages/PlaceholderPages";
import { SettingsPage } from "@/pages/SettingsPage";

export const routes: RouteObject[] = [
  {
    path: "/",
    element: <Layout />,
    children: [
      { index: true, element: <InstallPage /> },
      { path: "installed", element: <InstalledModsPage /> },
      { path: "packs", element: <PacksPage /> },
      { path: "doctor", element: <DoctorPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "about", element: <AboutPage /> },
    ],
  },
];
