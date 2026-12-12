import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Button } from "@/components/ui/button";
import { api, QK, type DiskUsage, type UsageNode } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { useErrorText } from "@/lib/useErrorText";

/** Largest first, by real use, then by apparent size. */
function sorted(nodes: UsageNode[]): UsageNode[] {
  return [...nodes].sort((a, b) => b.real - a.real || b.apparent - a.apparent);
}

/** The top rows: the mods (drill down), the store, the backups, lml. */
function topRows(u: DiskUsage): UsageNode[] {
  return [u.mods, u.store, u.backups];
}

/**
 * GTAForge's disk use as horizontal bars (owner, 2026-12-12). The last
 * scan comes from the database, so the view opens at once; "Refresh"
 * reads the disk again. Real use counts hard-linked files once.
 */
export function DiskUsagePanel() {
  const { t, i18n } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const cached = useQuery({ queryKey: QK.diskUsage, queryFn: api.diskUsageCached });
  const [seen, setSeen] = useState(0);
  const scan = useMutation({
    mutationFn: () => {
      setSeen(0);
      return api.diskUsageScan();
    },
    onSuccess: (u) => {
      qc.setQueryData(QK.diskUsage, u);
    },
  });
  // Progress of a running scan (folders and files read).
  useEffect(() => {
    let off: (() => void) | undefined;
    let gone = false;
    void api
      .onDiskUsageProgress((n) => {
        setSeen(n);
      })
      .then((f) => {
        if (gone) f();
        else off = f;
      });
    return () => {
      gone = true;
      off?.();
    };
  }, []);
  const [path, setPath] = useState<string[]>([]);
  const usage = cached.data ?? null;

  const label = (n: UsageNode) => {
    if (n.key.startsWith("group:")) return t(`disk.group.${n.label}`);
    if (n.key.startsWith("mod:")) return n.label;
    return t(`disk.node.${n.key.replace(/^folder:/, "")}`);
  };

  // Walk the drill path from the top rows.
  let rows: UsageNode[] = usage ? topRows(usage) : [];
  const trail: UsageNode[] = [];
  for (const key of path) {
    const next = rows.find((r) => r.key === key);
    if (!next) break;
    trail.push(next);
    rows = next.children;
  }
  rows = sorted(rows);
  const max = Math.max(1, ...rows.map((r) => r.apparent));

  return (
    <section className="space-y-4" data-testid="disk-usage">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-medium">{t("disk.title")}</h2>
          {usage && (
            <p className="text-xs text-muted-foreground">
              {t("disk.scannedAt", {
                date: new Date(usage.scannedAt * 1000).toLocaleString(i18n.language),
              })}
            </p>
          )}
        </div>
        <Button
          variant="outline"
          size="sm"
          disabled={scan.isPending}
          onClick={() => {
            scan.mutate();
          }}
        >
          <RefreshCw className={scan.isPending ? "size-4 animate-spin" : "size-4"} aria-hidden />
          {scan.isPending ? t("disk.scanning") : t("disk.refresh")}
        </Button>
      </div>

      {scan.isPending && (
        <div role="status" aria-live="polite" data-testid="disk-progress">
          <div className="relative h-1.5 overflow-hidden rounded-full bg-muted">
            <div className="absolute inset-y-0 w-1/3 animate-[disk-scan_1.2s_ease-in-out_infinite] rounded-full bg-primary" />
          </div>
          <p className="mt-1 text-xs text-muted-foreground tabular-nums">
            {t("disk.progress", { count: seen })}
          </p>
        </div>
      )}

      {(scan.error ?? cached.error) && (
        <p role="alert" className="text-sm text-destructive" data-testid="disk-error">
          {errorText(scan.error ?? cached.error)}
        </p>
      )}

      {cached.isPending ? (
        <p className="text-sm text-muted-foreground">{t("disk.loading")}</p>
      ) : !usage ? (
        !scan.isPending && <p className="text-sm text-muted-foreground">{t("disk.never")}</p>
      ) : (
        <>
          <dl className="grid gap-3 sm:grid-cols-2">
            <div className="rounded-md bg-card px-4 py-3">
              <dt className="text-xs text-muted-foreground">{t("disk.real")}</dt>
              <dd className="text-xl font-medium tabular-nums" data-testid="total-real">
                {formatBytes(usage.totalReal)}
              </dd>
            </div>
            <div className="rounded-md bg-card px-4 py-3">
              <dt className="text-xs text-muted-foreground">{t("disk.apparent")}</dt>
              <dd className="text-xl font-medium tabular-nums" data-testid="total-apparent">
                {formatBytes(usage.totalApparent)}
              </dd>
            </div>
          </dl>
          <p className="text-xs text-muted-foreground">{t("disk.explain")}</p>

          {trail.length > 0 && (
            <nav className="flex flex-wrap items-center gap-1 text-sm" aria-label={t("disk.title")}>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  setPath(path.slice(0, -1));
                }}
              >
                <ChevronLeft className="size-4" aria-hidden />
                {t("disk.back")}
              </Button>
              {trail.map((n, i) => (
                <span key={n.key} className="text-muted-foreground">
                  {i > 0 && " / "}
                  {label(n)}
                </span>
              ))}
            </nav>
          )}

          {rows.length === 0 ? (
            <p className="text-sm text-muted-foreground">{t("disk.empty")}</p>
          ) : (
            <ul className="space-y-2">
              {rows.map((n) => {
                const linked = n.apparent - n.real;
                const body = (
                  <>
                    <div className="flex items-baseline justify-between gap-3 text-sm">
                      <span className="truncate">{label(n)}</span>
                      <span className="shrink-0 tabular-nums">
                        {formatBytes(n.real)}
                        {linked > 0 && (
                          <span className="ml-2 text-xs text-muted-foreground">
                            {t("disk.linked", { size: formatBytes(linked) })}
                          </span>
                        )}
                      </span>
                    </div>
                    {/* apparent size (light) behind the real use (solid) */}
                    <div className="relative mt-1 h-2 rounded-full bg-muted">
                      <div
                        className="absolute inset-y-0 left-0 rounded-full bg-primary/30"
                        style={{ width: `${String((n.apparent / max) * 100)}%` }}
                      />
                      <div
                        className="absolute inset-y-0 left-0 rounded-full bg-primary"
                        style={{ width: `${String((n.real / max) * 100)}%` }}
                      />
                    </div>
                  </>
                );
                return (
                  <li key={n.key} data-testid={`usage-${n.key}`}>
                    {n.children.length > 0 ? (
                      <button
                        type="button"
                        className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left hover:bg-accent"
                        onClick={() => {
                          setPath([...path, n.key]);
                        }}
                      >
                        <div className="min-w-0 flex-1">{body}</div>
                        <ChevronRight className="size-4 text-muted-foreground" aria-hidden />
                      </button>
                    ) : (
                      <div className="flex items-center gap-2 px-2 py-1.5">
                        <div className="min-w-0 flex-1">{body}</div>
                        {n.modId && (
                          <Link
                            to={`/installed?mod=${encodeURIComponent(n.modId)}`}
                            className="shrink-0 text-xs text-primary underline-offset-2 hover:underline"
                          >
                            {t("disk.openInGarage")}
                          </Link>
                        )}
                      </div>
                    )}
                  </li>
                );
              })}
            </ul>
          )}

          {trail.length === 0 && (
            <div className="border-t pt-3" data-testid="usage-lml">
              <div className="flex items-baseline justify-between gap-3 px-2 text-sm text-muted-foreground">
                <span>{label(usage.lml)}</span>
                <span className="tabular-nums">{formatBytes(usage.lml.apparent)}</span>
              </div>
              <p className="mt-1 px-2 text-xs text-muted-foreground">{t("disk.lmlNote")}</p>
            </div>
          )}
        </>
      )}
    </section>
  );
}
