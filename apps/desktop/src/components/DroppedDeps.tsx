import { useTranslation } from "react-i18next";
import { GameconfigDownload } from "@/components/GameconfigDownload";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { NoteBox } from "@/components/ui/note";
import { api, type BatchReport, type DroppedDep } from "@/lib/api";
import { type DepPick, depTicked, optionTicked } from "@/lib/droppedDeps";

/**
 * Dependency downloads of the drop (LML, Script Hook V, gameconfig): one row
 * each with its tick boxes, and what the drop still lacks. They are
 * installed before the mods and never enter the mod store.
 */
export function DroppedDeps({
  report,
  picks,
  busy,
  onPick,
}: {
  report: BatchReport;
  picks: Record<string, DepPick>;
  busy: boolean;
  onPick: (id: string, pick: DepPick) => void;
}) {
  const { t } = useTranslation();
  const deps = report.deps ?? [];
  const brings = (id: string) => deps.some((d) => d.depId === id && depTicked(d, picks));
  const page = (id: string) => (
    <Button
      size="sm"
      variant="secondary"
      onClick={() => {
        void api.depsOpenPage(id).catch(() => undefined);
      }}
    >
      {t("deps.actions.openPage")}
    </Button>
  );
  const row = (d: DroppedDep) => {
    const on = depTicked(d, picks);
    const pick = picks[d.depId] ?? {};
    return (
      <li key={d.depId} className="rounded-md bg-card px-4 py-3" data-testid={`dep-${d.depId}`}>
        <label className="flex flex-wrap items-center gap-2">
          <input
            type="checkbox"
            className="size-4 accent-primary"
            checked={on}
            disabled={busy || !d.canInstall}
            onChange={(e) => {
              onPick(d.depId, { ...pick, on: e.target.checked });
            }}
          />
          <span className="font-medium">{d.name}</span>
          {d.version !== "?" && (
            <span className="text-sm text-muted-foreground tabular-nums">{d.version}</span>
          )}
          <Badge
            variant={
              d.state === "alreadyInstalled" ? "success" : d.state === "new" ? "default" : "warning"
            }
          >
            {t(`install.deps.state.${d.state}`)}
          </Badge>
        </label>
        {on && d.options.length > 0 && (
          <ul className="mt-2 space-y-1 pl-6 text-sm">
            {d.options.map((o) => (
              <li key={o.id}>
                <label className="flex items-start gap-2">
                  <input
                    type="checkbox"
                    className="mt-0.5 size-4 accent-primary"
                    checked={optionTicked(o, pick)}
                    disabled={busy}
                    onChange={(e) => {
                      onPick(d.depId, { ...pick, [o.id]: e.target.checked });
                    }}
                  />
                  <span>
                    <span className="font-mono text-xs">{o.file}</span>{" "}
                    <span className="text-muted-foreground">
                      {t(`install.deps.option.${o.id}`)}
                    </span>
                  </span>
                </label>
              </li>
            ))}
          </ul>
        )}
        {d.notes.map((n) => (
          <p key={n.code} className="mt-1 pl-6 text-xs text-warning">
            {t(`install.deps.note.${n.code}`, { a: n.args[0] ?? "", b: n.args[1] ?? "" })}
          </p>
        ))}
        {d.canInstall &&
          d.leftOut.map((l) => (
            <p key={l.file} className="mt-1 pl-6 text-xs text-muted-foreground">
              <span className="font-mono">{l.file}</span>: {t(`install.deps.leftOut.${l.reason}`)}
            </p>
          ))}
      </li>
    );
  };
  return (
    <>
      {report.bareGameconfig && (
        <div className="mb-3" data-testid="bare-gameconfig">
          <NoteBox level="warning">
            {t("install.deps.bareGameconfig")}
            <GameconfigDownload busy={busy} />
          </NoteBox>
        </div>
      )}
      {report.lmlMissing && !brings("lml") && (
        <div className="mb-3" data-testid="lml-first">
          <NoteBox level="warning" action={page("lml")}>
            {t("install.deps.lmlFirst")}
          </NoteBox>
        </div>
      )}
      {deps.length > 0 && (
        <section className="mb-3 space-y-2">
          <h2 className="text-sm font-medium">
            {t(
              deps.every((d) => d.state === "alreadyInstalled")
                ? "install.deps.allInstalled"
                : "install.deps.title",
            )}
          </h2>
          <ul className="space-y-2">{deps.map(row)}</ul>
        </section>
      )}
    </>
  );
}
