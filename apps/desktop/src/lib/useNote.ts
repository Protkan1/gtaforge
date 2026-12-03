import { useTranslation } from "react-i18next";
import type { Note } from "@/lib/api";

/** Translates a report note; unknown codes fall back to the raw code. */
export function useNote() {
  const { t, i18n } = useTranslation();
  return (kind: string, n: Note) => {
    const key = `report.${kind}.${n.code}`;
    const args: Record<string, string> = Object.fromEntries(
      n.args.map((a, i) => [`a${String(i)}`, a]),
    );
    // A42: the refusal reason of the compatibility patch is a code.
    const reason = `report.compatPatch.refused.${n.args[1] ?? ""}`;
    if (n.code === "compat_patch_refused" && i18n.exists(reason)) args.a1 = t(reason);
    return i18n.exists(key) ? t(key, args) : `${n.code} ${n.args.join(" · ")}`;
  };
}
