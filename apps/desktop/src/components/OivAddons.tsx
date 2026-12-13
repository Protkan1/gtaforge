import { useState } from "react";
import { useTranslation } from "react-i18next";

import type { OivAddon } from "@/lib/api";

/** Ticks clicked here and not yet in `addons` (the app's answer is on its
 * way): shown at once, so a click never waits on the app (owner, T3+T4). */
type Pending = Record<string, boolean>;

function withPending(addons: OivAddon[], pending: Pending): OivAddon[] {
  const out = addons.map((a) => ({ ...a }));
  for (const [dir, on] of Object.entries(pending)) {
    const a = out.find((x) => x.dir === dir);
    if (!a) continue;
    a.selected = on;
    if (on) {
      for (const x of out) if (a.conflicts.includes(x.dir)) x.selected = false;
    }
  }
  return out;
}

/** M6a: a mod's optional add-ons as tick boxes, grouped by their folder,
 * with a search box and a "ticked only" filter. Add-ons of one group are
 * variants; ticking one unticks the ones it cannot go with. */
export function OivAddons({
  addons: given,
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
  const [query, setQuery] = useState("");
  const [onlyTicked, setOnlyTicked] = useState(false);
  // Pending ticks, dropped once the app's list says the same.
  const [pending, setPending] = useState<Pending>({});
  const live = Object.fromEntries(
    Object.entries(pending).filter(
      ([dir, on]) => given.find((a) => a.dir === dir)?.selected !== on,
    ),
  );
  const addons = withPending(given, live);
  if (addons.length === 0) return null;
  const text = (a: OivAddon) => t(`addonText.${a.slug}`, { defaultValue: "" });
  const q = query.trim().toLocaleLowerCase();
  const shown = addons.filter(
    (a) =>
      (!onlyTicked || a.selected) &&
      (q === "" || `${a.title} ${text(a)} ${a.group}`.toLocaleLowerCase().includes(q)),
  );
  const groups: { name: string; items: OivAddon[]; size: number }[] = [];
  for (const a of shown) {
    const g = groups.find((x) => x.name === a.group);
    if (g) g.items.push(a);
    else
      groups.push({
        name: a.group,
        items: [a],
        size: addons.filter((x) => x.group === a.group).length,
      });
  }
  const title = (dir: string) => addons.find((a) => a.dir === dir)?.title ?? dir;
  const on = addons.filter((a) => a.selected).length;
  return (
    <details className="text-sm" data-testid={testId} open={testId === "oiv-addons"}>
      <summary className="cursor-pointer select-none">
        <span className="font-medium">{t("addons.title", { count: addons.length, on })}</span>
      </summary>
      <p className="mt-1 text-xs text-muted-foreground">{t("addons.help")}</p>
      <div className="mt-2 flex flex-wrap items-center gap-3">
        <input
          type="search"
          className="h-8 min-w-48 flex-1 rounded-md border border-border bg-background px-2 text-sm"
          placeholder={t("addons.search")}
          aria-label={t("addons.search")}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
          }}
        />
        <label className="flex items-center gap-1.5 text-xs">
          <input
            type="checkbox"
            checked={onlyTicked}
            onChange={() => {
              setOnlyTicked(!onlyTicked);
            }}
          />
          {t("addons.onlyTicked", { count: on })}
        </label>
      </div>
      {shown.length === 0 && (
        <p className="mt-2 text-xs text-muted-foreground">{t("addons.none")}</p>
      )}
      <ul className="mt-2 space-y-2">
        {groups.map((g) => (
          <li key={g.name}>
            {g.size > 1 && (
              <p className="text-xs font-medium">
                {t("addons.variants", { group: g.name.replace(/^\d+\.\s*/, "") })}
              </p>
            )}
            <ul className="space-y-1">
              {g.items.map((a) => {
                const desc = text(a);
                const others = a.conflicts.filter(
                  (c) => addons.find((x) => x.dir === c)?.group !== g.name,
                );
                return (
                  <li key={a.dir}>
                    <label className="flex items-start gap-2" data-testid="oiv-addon">
                      <input
                        type="checkbox"
                        className="mt-1"
                        checked={a.selected}
                        disabled={
                          !onToggle || a.blocked !== null || (busy && testId !== "oiv-addons")
                        }
                        onChange={() => {
                          setPending({ ...live, [a.dir]: !a.selected });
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
