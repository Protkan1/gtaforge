import type { RouteObject } from "react-router";
import { Layout } from "@/components/Layout";
import { AboutPage } from "@/pages/AboutPage";
import { DoctorPage } from "@/pages/DoctorPage";
import { InstallPage } from "@/pages/InstallPage";
import { InstalledModsPage } from "@/pages/InstalledModsPage";
import { PacksPage } from "@/pages/PacksPage";
import { SettingsPage } from "@/pages/SettingsPage";
import { SetupPage } from "@/pages/SetupPage";

export const routes: RouteObject[] = [
  {
    path: "/",
    element: <Layout />,
    children: [
      { index: true, element: <InstallPage /> },
      { path: "installed", element: <InstalledModsPage /> },
      { path: "packs", element: <PacksPage /> },
      { path: "setup", element: <SetupPage /> },
      { path: "doctor", element: <DoctorPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "about", element: <AboutPage /> },
    ],
  },
];
