import {
  Download,
  Info,
  Package,
  PackageCheck,
  Settings,
  Stethoscope,
  type LucideIcon,
} from "lucide-react";

export interface NavItem {
  to: string;
  key: string;
  icon: LucideIcon;
}

export const NAV_ITEMS: readonly NavItem[] = [
  { to: "/", key: "nav.install", icon: Download },
  { to: "/installed", key: "nav.installed", icon: PackageCheck },
  { to: "/packs", key: "nav.packs", icon: Package },
  { to: "/doctor", key: "nav.doctor", icon: Stethoscope },
  { to: "/settings", key: "nav.settings", icon: Settings },
  { to: "/about", key: "nav.about", icon: Info },
];
