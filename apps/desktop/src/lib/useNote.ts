import { useTranslation } from "react-i18next";
import type { Note } from "@/lib/api";

/** Translates a report note; unknown codes fall back to the raw code. */
export function useNote() {
  const { t, i18n } = useTranslation();
  return (kind: string, n: Note) => {
    const key = `report.${kind}.${n.code}`;
    const args = Object.fromEntries(n.args.map((a, i) => [`a${String(i)}`, a]));
    return i18n.exists(key) ? t(key, args) : `${n.code} ${n.args.join(" · ")}`;
  };
}
