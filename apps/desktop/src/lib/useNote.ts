import { useTranslation } from "react-i18next";
import type { Note } from "@/lib/api";

/** Translates a report note; unknown codes fall back to the raw code. */
/** Notes whose first text comes from the known-issues list: where their
 * English text is among the arguments. */
const ENGLISH_ARG: Record<string, number> = {
  known_issue: 2,
  known_issue_warn: 2,
  tested_works: 2,
  tested_partial: 2,
  compat_patched: 1,
  known_issue_note: 1,
  package_known_issue: 1,
  ped_known_issue: 1,
};

export function useNote() {
  const { t, i18n } = useTranslation();
  return (kind: string, n: Note) => {
    const key = `report.${kind}.${n.code}`;
    const args: Record<string, string> = Object.fromEntries(
      n.args.map((a, i) => [`a${String(i)}`, a]),
    );
    const english = n.args[ENGLISH_ARG[n.code] ?? -1];
    if (english !== undefined && i18n.language.startsWith("en")) args.a0 = english;
    // A42: the refusal reason of the compatibility patch is a code.
    const reason = `report.compatPatch.refused.${n.args[1] ?? ""}`;
    if (n.code === "compat_patch_refused" && i18n.exists(reason)) args.a1 = t(reason);
    return i18n.exists(key) ? t(key, args) : `${n.code} ${n.args.join(" · ")}`;
  };
}
