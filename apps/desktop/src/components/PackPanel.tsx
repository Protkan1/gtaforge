import { CircleCheck, Clock, ExternalLink, X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { NoteBox } from "@/components/ui/note";
import { api, type BatchReport, type PackView } from "@/lib/api";
import { packStates } from "@/lib/packs";

/**
 * M7a: the mods of an opened pack, with a link to each one's page and
 * whether its archive is here. The user downloads and drops the archives;
 * GTAForge never downloads (A125).
 */
export function PackPanel({
  pack,
  report,
  onClose,
  onUntick,
}: {
  pack: PackView;
  report: BatchReport | null;
  onClose: () => void;
  /** The user does not want a different version of a pack mod. */
  onUntick: (modId: string) => void;
}) {
  const { t } = useTranslation();
  const [accepted, setAccepted] = useState<string[]>([]);
  const [refused, setRefused] = useState<string[]>([]);
  const states = packStates(pack, report);
  const open = states.filter((s) => s.state !== "installed");
  const ok = (s: (typeof states)[number]) =>
    s.state === "ready" ||
    (s.state === "otherVersion" && s.dropped !== null && accepted.includes(s.dropped));
  const missing = open.filter((s) => !ok(s)).length;
  const allReady = open.length > 0 && missing === 0;
  return (
    <section className="space-y-3 rounded-lg border p-4" data-testid="pack-panel">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h2 className="font-medium">{t("pack.title", { name: pack.name })}</h2>
          <p className="text-sm text-muted-foreground">
            {open.length === 0
              ? t("pack.allInstalled")
              : allReady
                ? t("pack.ready")
                : t("pack.missing", { count: missing })}
          </p>
        </div>
        <Button size="sm" variant="ghost" onClick={onClose} aria-label={t("pack.close")}>
          <X aria-hidden />
        </Button>
      </div>
      {pack.buildDiffers && (
        <NoteBox level="warning">{t("pack.buildDiffers", { build: pack.build ?? "?" })}</NoteBox>
      )}
      {allReady && (
        <div data-testid="pack-ready">
          <NoteBox level="info">{t("pack.readyHint")}</NoteBox>
        </div>
      )}
      <ul className="divide-y text-sm">
        {pack.mods.map((m, i) => {
          const s = states[i];
          if (!s) return null;
          const other = s.state === "otherVersion" && s.dropped !== null ? s.dropped : null;
          return (
            <li key={m.id} className="py-2" data-testid="pack-mod">
              <div className="flex items-center justify-between gap-3">
                <div className="min-w-0">
                  <p className="truncate font-medium">{m.title}</p>
                  <p className="truncate text-xs text-muted-foreground">
                    {m.archive}
                    {m.version ? ` · ${m.version}` : ""}
                  </p>
                </div>
                <div className="flex shrink-0 items-center gap-2">
                  {m.link && s.state === "waiting" && (
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => {
                        if (m.link) void api.packOpenLink(m.link);
                      }}
                    >
                      <ExternalLink aria-hidden />
                      {t("pack.openLink")}
                    </Button>
                  )}
                  <span
                    className={
                      ok(s) || s.state === "installed"
                        ? "inline-flex items-center gap-1 text-success"
                        : "inline-flex items-center gap-1 text-muted-foreground"
                    }
                  >
                    {ok(s) || s.state === "installed" ? (
                      <CircleCheck className="size-3.5" aria-hidden />
                    ) : (
                      <Clock className="size-3.5" aria-hidden />
                    )}
                    {t(`pack.state.${s.state === "otherVersion" && ok(s) ? "ready" : s.state}`)}
                  </span>
                </div>
              </div>
              {!m.link && s.state === "waiting" && (
                <p className="text-xs text-muted-foreground">{t("pack.noLink")}</p>
              )}
              {other && !accepted.includes(other) && !refused.includes(other) && (
                <NoteBox level="warning">
                  <p>{t("pack.otherVersion")}</p>
                  <div className="mt-2 flex gap-2">
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => {
                        setAccepted((a) => [...a, other]);
                      }}
                    >
                      {t("pack.useAnyway")}
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        setRefused((r) => [...r, other]);
                        onUntick(other);
                      }}
                    >
                      {t("pack.skipIt")}
                    </Button>
                  </div>
                </NoteBox>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
