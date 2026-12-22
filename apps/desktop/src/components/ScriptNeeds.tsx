import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { NoteBox } from "@/components/ui/note";
import type { ScriptNeed } from "@/lib/api";

const FINE: ScriptNeed["state"][] = ["ok", "inBatch"];

/** Own wording: libraries, and NIBSHDotNet (A112) or RAGE Plugin Hook /
 * LSPDFR (A122) when missing; ELS with ELS V2 (A130). */
const prefix = (n: ScriptNeed) =>
  n.id === "conflict:els-elsv2"
    ? "els_"
    : n.id === "conflict:key-elsv2-mapeditor"
      ? "key_"
      : n.id.startsWith("library:")
        ? "library_"
        : n.id === "nibshdotnet" && n.state === "missing"
          ? "nib_"
          : (n.id === "ragepluginhook" || n.id === "lspdfr") && n.state === "missing"
            ? "rage_"
            : "";

/**
 * What the scripts of the batch need (M3 3.3): problems as warnings with
 * the way out (Dependencies screen, or drop the library's archive too), the
 * rest in one line. Never blocks the install.
 */
export function ScriptNeeds({ needs }: { needs: ScriptNeed[] }) {
  const { t, i18n } = useTranslation();
  // An own wording that does not exist (NIBSHDotNet "incompatible") falls
  // back to the general one.
  const textKey = (n: ScriptNeed) => {
    const own = `needs.state.${prefix(n)}${n.state}`;
    return i18n.exists(own) ? own : `needs.state.${n.state}`;
  };
  if (needs.length === 0) return null;
  // A key two mods share is no need: its own box (owner, 2026-12-20).
  const keys = needs.filter((n) => n.id.startsWith("conflict:key-"));
  const problems = needs.filter((n) => !FINE.includes(n.state) && !keys.includes(n));
  const fine = needs.filter((n) => FINE.includes(n.state));
  const toDeps = problems.some((n) => n.action === "dependencies");
  return (
    <div className="mb-3 space-y-2" data-testid="script-needs">
      {problems.length > 0 && (
        <NoteBox
          level="warning"
          action={
            toDeps && (
              <Button asChild size="sm" variant="secondary">
                <Link to="/doctor?tab=deps">{t("needs.toDependencies")}</Link>
              </Button>
            )
          }
        >
          <p>{t("needs.title")}</p>
          <ul className="mt-1 list-disc space-y-0.5 pl-5">
            {problems.map((n) => (
              <li key={n.id}>
                {t(textKey(n), {
                  name: n.name,
                  needed: n.needed ?? "",
                  present: n.present ?? "",
                  mods: n.mods.join(", "),
                })}
              </li>
            ))}
          </ul>
        </NoteBox>
      )}
      {keys.length > 0 && (
        <NoteBox level="warning">
          <div data-testid="key-conflicts">
            <p>{t("needs.keyTitle")}</p>
            <ul className="mt-1 list-disc space-y-0.5 pl-5">
              {keys.map((n) => (
                <li key={n.id}>
                  {t(
                    n.id === "conflict:key-ragecoop-menyoo"
                      ? "needs.state.key_conflict_ragecoop"
                      : "needs.state.key_conflict",
                    { present: n.present ?? "" },
                  )}
                </li>
              ))}
            </ul>
          </div>
        </NoteBox>
      )}
      {fine.length > 0 && (
        <NoteBox level="info">
          {t("needs.fine", {
            names: fine
              .map((n) => (n.state === "inBatch" ? t("needs.inBatch", { name: n.name }) : n.name))
              .join(", "),
          })}
        </NoteBox>
      )}
      {needs.some((n) => n.id === "nibshdotnet") && (
        <p className="text-xs text-muted-foreground" data-testid="nib-note">
          {t("needs.nibNote")}
        </p>
      )}
    </div>
  );
}
