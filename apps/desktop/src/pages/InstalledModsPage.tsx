import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { LayoutGrid, List, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { EditableThumb } from "@/components/EditableThumb";
import { PageHeader } from "@/components/PageHeader";
import { Plate } from "@/components/Plate";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { api, type InstalledMod, QK } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { useErrorText } from "@/lib/useErrorText";
import { cn } from "@/lib/utils";

type View = "grid" | "list";
const VIEW_KEY = "gtaforge.installed.view";

function loadView(): View {
  try {
    return localStorage.getItem(VIEW_KEY) === "list" ? "list" : "grid";
  } catch {
    return "grid";
  }
}

function titleOf(m: InstalledMod): string {
  return m.displayName ?? m.cleanName;
}

export function InstalledModsPage() {
  const { t, i18n } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const list = useQuery({ queryKey: QK.installed, queryFn: api.modsInstalled, retry: false });
  const [confirm, setConfirm] = useState<InstalledMod | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [view, setViewState] = useState<View>(loadView);
  const setView = (v: View) => {
    setViewState(v);
    try {
      localStorage.setItem(VIEW_KEY, v);
    } catch {
      // storage unavailable: keep the choice for this session only
    }
  };
  const remove = useMutation({
    mutationFn: (id: string) => api.modsUninstall(id),
    onSuccess: (_tx, id) => {
      const m = list.data?.find((x) => x.id === id);
      setConfirm(null);
      setMessage(t("installed.removed", { name: m ? titleOf(m) : id }));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const error = list.error ?? remove.error;
  const date = (secs: number) =>
    new Date(secs * 1000).toLocaleString(i18n.language, {
      dateStyle: "medium",
      timeStyle: "short",
    });

  return (
    <>
      <PageHeader title={t("installed.title")} description={t("installed.description")} />
      <div className="mb-3 flex items-center justify-between gap-2">
        <div>{message && <p className="text-sm text-success">{message}</p>}</div>
        <div className="flex gap-1" role="group" aria-label={t("installed.view")}>
          <Button
            size="sm"
            variant={view === "grid" ? "secondary" : "ghost"}
            aria-pressed={view === "grid"}
            onClick={() => {
              setView("grid");
            }}
          >
            <LayoutGrid aria-hidden />
            {t("installed.grid")}
          </Button>
          <Button
            size="sm"
            variant={view === "list" ? "secondary" : "ghost"}
            aria-pressed={view === "list"}
            onClick={() => {
              setView("list");
            }}
          >
            <List aria-hidden />
            {t("installed.list")}
          </Button>
        </div>
      </div>
      {error && (
        <p role="alert" className="mb-3 text-sm text-destructive">
          {errorText(error)}
        </p>
      )}
      {list.data?.length === 0 && (
        <p className="text-sm text-muted-foreground">{t("installed.empty")}</p>
      )}
      <div
        data-testid={`installed-${view}`}
        className={cn(
          view === "grid"
            ? "grid grid-cols-[repeat(auto-fill,minmax(16rem,1fr))] gap-3"
            : "space-y-3",
        )}
      >
        {list.data?.map((m) => {
          const kind = m.parts.some((p) => p.models.length > 0) ? "vehicle" : "other";
          const models = m.parts.flatMap((p) => p.models);
          const packs = [...new Set(m.parts.map((p) => p.pack))];
          return (
            <Card key={m.id} data-testid="installed-mod">
              <CardContent
                className={cn("pt-6", view === "grid" ? "space-y-3" : "flex items-start gap-4")}
              >
                <EditableThumb
                  modId={m.id}
                  src={m.thumbnail}
                  kind={kind}
                  title={titleOf(m)}
                  model={models[0]}
                  vehicleClass={m.parts[0]?.classes[0]}
                  className={view === "list" ? "w-40 shrink-0" : undefined}
                />
                <div className="min-w-0 flex-1 space-y-1">
                  <p className="font-medium">{titleOf(m)}</p>
                  {m.displayName && (
                    <p className="truncate text-xs text-muted-foreground">{m.cleanName}</p>
                  )}
                  {models.length > 0 && (
                    <div className="flex flex-wrap gap-1.5">
                      {models.map((name) => (
                        <Plate key={name} name={name} size="sm" />
                      ))}
                    </div>
                  )}
                  <div className="flex flex-wrap gap-1">
                    {packs.map((p) => (
                      <Badge key={p ?? "-"} variant="outline">
                        {p ? t("installed.inPack", { pack: p }) : t("installed.separate")}
                      </Badge>
                    ))}
                  </div>
                  <p className="text-xs text-muted-foreground">
                    {m.sizeBytes > 0 && (
                      <>
                        {t("installed.size")}: {formatBytes(m.sizeBytes)} ·{" "}
                      </>
                    )}
                    {t("installed.date")}: {date(m.installedAt)}
                  </p>
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  className={view === "grid" ? "w-full" : undefined}
                  onClick={() => {
                    setConfirm(m);
                  }}
                  disabled={remove.isPending}
                >
                  <Trash2 aria-hidden />
                  {t("installed.remove")}
                </Button>
              </CardContent>
            </Card>
          );
        })}
      </div>
      <Dialog
        open={confirm !== null}
        title={t("installed.confirmTitle", { name: confirm ? titleOf(confirm) : "" })}
        onClose={() => {
          setConfirm(null);
        }}
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                setConfirm(null);
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              onClick={() => {
                if (confirm) remove.mutate(confirm.id);
              }}
              disabled={remove.isPending}
            >
              {remove.isPending ? t("common.working") : t("installed.remove")}
            </Button>
          </>
        }
      >
        <p className="text-sm">{t("installed.confirmText")}</p>
      </Dialog>
    </>
  );
}
