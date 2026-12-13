import { useTranslation } from "react-i18next";

import type { OivAddon } from "@/lib/api";

/** M6a: a mod's optional add-ons as tick boxes, grouped by their folder.
 * Add-ons of one group are variants; ticking one unticks the ones it cannot
 * go with (the app does that). */
export function OivAddons({
  addons,
  onToggle,
  busy,
  testId,
}: {
  addons: OivAddon[];
  onToggle: ((a: OivAddon, on: boolean) => void) | undefined;
  busy: boolean;
  testId: string;
}) {
  const { t } = useTranslation();
  if (addons.length === 0) return null;
  const groups: { name: string; items: OivAddon[] }[] = [];
  for (const a of addons) {
    const g = groups.find((x) => x.name === a.group);
    if (g) g.items.push(a);
    else groups.push({ name: a.group, items: [a] });
  }
  const title = (dir: string) => addons.find((a) => a.dir === dir)?.title ?? dir;
  const on = addons.filter((a) => a.selected).length;
  return (
    <details className="text-sm" data-testid={testId}>
      <summary className="cursor-pointer select-none">
        {t("addons.title", { count: addons.length, on })}
      </summary>
      <p className="mt-1 text-xs text-muted-foreground">{t("addons.help")}</p>
      <ul className="mt-2 space-y-2">
        {groups.map((g) => (
          <li key={g.name}>
            {g.items.length > 1 && (
              <p className="text-xs font-medium">
                {t("addons.variants", { group: g.name.replace(/^\d+\.\s*/, "") })}
              </p>
            )}
            <ul className="space-y-1">
              {g.items.map((a) => {
                const desc = t(`addonText.${a.slug}`, { defaultValue: "" });
                const others = a.conflicts.filter((c) => !g.items.some((x) => x.dir === c));
                return (
                  <li key={a.dir}>
                    <label className="flex items-start gap-2" data-testid="oiv-addon">
                      <input
                        type="checkbox"
                        className="mt-1"
                        checked={a.selected}
                        disabled={!onToggle || busy || a.blocked !== null}
                        onChange={() => {
                          onToggle?.(a, !a.selected);
                        }}
                      />
                      <span>
                        <span className="font-medium">{a.title}</span>
                        {desc !== "" && <span className="text-muted-foreground"> — {desc}</span>}
                        {a.blocked !== null && (
                          <span className="block text-xs text-warning">
                            {t(`addons.blocked.${a.blocked}`, { defaultValue: a.blocked })}
                          </span>
                        )}
                        {others.length > 0 && (
                          <span className="block text-xs text-muted-foreground">
                            {t("addons.conflicts", { names: others.map(title).join(", ") })}
                          </span>
                        )}
                      </span>
                    </label>
                  </li>
                );
              })}
            </ul>
          </li>
        ))}
      </ul>
    </details>
  );
}
