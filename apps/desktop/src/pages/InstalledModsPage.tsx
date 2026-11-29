import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PageHeader } from "@/components/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { api, type InstalledMod, QK } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

export function InstalledModsPage() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const list = useQuery({ queryKey: QK.installed, queryFn: api.modsInstalled, retry: false });
  const [confirm, setConfirm] = useState<InstalledMod | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const remove = useMutation({
    mutationFn: (id: string) => api.modsUninstall(id),
    onSuccess: (_tx, id) => {
      const name = list.data?.find((m) => m.id === id)?.name ?? id;
      setConfirm(null);
      setMessage(t("installed.removed", { name }));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const error = list.error ?? remove.error;

  return (
    <>
      <PageHeader title={t("installed.title")} description={t("installed.description")} />
      {message && <p className="mb-3 text-sm text-success">{message}</p>}
      {error && (
        <p role="alert" className="mb-3 text-sm text-destructive">
          {errorText(error)}
        </p>
      )}
      {list.data?.length === 0 && (
        <p className="text-sm text-muted-foreground">{t("installed.empty")}</p>
      )}
      <div className="space-y-3">
        {list.data?.map((m) => (
          <Card key={m.id} data-testid="installed-mod">
            <CardContent className="flex items-start justify-between gap-4 pt-6">
              <div className="space-y-1">
                <p className="font-medium">{m.name}</p>
                {m.parts.map((p) => (
                  <p key={`${p.title}-${p.folder}`} className="text-xs text-muted-foreground">
                    <span className="font-mono">{p.models.join(", ")}</span>{" "}
                    <Badge variant="outline">
                      {p.pack ? t("installed.inPack", { pack: p.pack }) : t("installed.separate")}
                    </Badge>{" "}
                    <span className="font-mono">{p.folder}</span>
                  </p>
                ))}
              </div>
              <Button
                size="sm"
                variant="ghost"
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
        ))}
      </div>
      <Dialog
        open={confirm !== null}
        title={t("installed.confirmTitle", { name: confirm?.name ?? "" })}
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
