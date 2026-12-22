import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderOpen, Gamepad2, RefreshCw, Search, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { NoteBox } from "@/components/ui/note";
import { api, type GameInstall, QK } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

function invalidateAll(qc: ReturnType<typeof useQueryClient>) {
  for (const key of [QK.systemInfo, QK.doctor, QK.deps, QK.firstRun]) {
    void qc.invalidateQueries({ queryKey: key });
  }
}

export function GameCard() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const info = useQuery({ queryKey: QK.systemInfo, queryFn: api.systemInfo, retry: false });
  const games = useQuery({
    queryKey: QK.games,
    queryFn: api.detectGames,
    retry: false,
    enabled: false,
  });
  const select = useMutation({
    mutationFn: (root: string) => api.selectGame(root),
    onSuccess: () => {
      invalidateAll(qc);
    },
  });
  const pick = useMutation({
    mutationFn: api.pickGameFolder,
    onSuccess: () => {
      invalidateAll(qc);
    },
  });

  const current = info.data?.game ?? null;
  const error = select.error ?? pick.error ?? games.error;
  const lost = info.data?.unreachableGame ?? null;
  const found = games.isFetching ? undefined : games.data;
  const pickButton = (
    <Button
      size="sm"
      variant="outline"
      onClick={() => {
        pick.mutate();
      }}
      disabled={pick.isPending}
    >
      <FolderOpen aria-hidden />
      {t("doctor.game.pickFolder")}
    </Button>
  );

  const describe = (g: GameInstall) => (
    <div className="flex flex-wrap items-center gap-2">
      <span className="font-mono text-xs break-all">{g.root}</span>
      {g.build !== null && <Badge>{t("doctor.game.build", { build: g.build })}</Badge>}
      {g.edition === "enhanced" && (
        <Badge variant="destructive">{t("doctor.game.enhancedUnsupported")}</Badge>
      )}
      {g.sources.map((s) => (
        <Badge key={s} variant="outline">
          {t(`doctor.game.sources.${s}`)}
        </Badge>
      ))}
    </div>
  );

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Gamepad2 className="size-4 text-primary" aria-hidden />
          {t("doctor.game.title")}
        </CardTitle>
      </CardHeader>
      <CardContent className="space-y-4">
        {current ? (
          describe(current)
        ) : lost ? (
          <NoteBox level="warning">
            <div className="space-y-2" data-testid="game-unreachable">
              <p>{t(lost.diskMissing ? "doctor.game.diskMissing" : "doctor.game.folderMissing")}</p>
              <p className="font-mono text-xs break-all">{lost.root}</p>
              <Button
                size="sm"
                variant="secondary"
                disabled={info.isFetching}
                onClick={() => {
                  invalidateAll(qc);
                }}
              >
                <RefreshCw aria-hidden />
                {t("doctor.game.retry")}
              </Button>
            </div>
          </NoteBox>
        ) : (
          <p className="text-sm text-muted-foreground">{t("doctor.game.none")}</p>
        )}

        <div className="flex flex-wrap gap-2">
          <Button size="sm" onClick={() => void games.refetch()} disabled={games.isFetching}>
            <Search aria-hidden />
            {games.isFetching ? t("doctor.game.searching") : t("doctor.game.detect")}
          </Button>
          {games.isFetching && (
            <Button
              size="sm"
              variant="outline"
              onClick={() => {
                void api.cancelDetectGames();
              }}
            >
              <X aria-hidden />
              {t("doctor.game.cancel")}
            </Button>
          )}
          {pickButton}
        </div>

        {found && (
          <div className="space-y-2" data-testid="game-search">
            {found.games.length > 0 && (
              <p className="text-xs font-medium text-muted-foreground">
                {t("doctor.game.detected")}
              </p>
            )}
            {found.games.length === 0 && found.cancelled && (
              <p className="text-sm text-muted-foreground">{t("doctor.game.cancelled")}</p>
            )}
            {found.offline.map((o) => (
              <p key={o.root} className="text-sm text-warning">
                {t("doctor.game.offline", {
                  store: t(`doctor.game.sources.${o.source}`),
                  root: o.root,
                })}
              </p>
            ))}
            {found.slow.length > 0 && (
              <p className="text-sm text-warning">
                {t("doctor.game.slow", { disks: found.slow.join(", ") })}
              </p>
            )}
            {found.games.length === 0 && !found.cancelled && (
              <div className="flex flex-wrap items-center gap-3 text-sm">
                <p>{t("doctor.game.noneFound")}</p>
                {pickButton}
              </div>
            )}
            {found.games.map((g) => {
              const isCurrent = current?.root.toLowerCase() === g.root.toLowerCase();
              return (
                <div
                  key={g.root}
                  className="flex items-center justify-between gap-3 rounded-md border p-2"
                >
                  {describe(g)}
                  {isCurrent ? (
                    <Badge variant="success">{t("doctor.game.selected")}</Badge>
                  ) : (
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={g.edition !== "legacy" || select.isPending}
                      onClick={() => {
                        select.mutate(g.root);
                      }}
                    >
                      {t("doctor.game.select")}
                    </Button>
                  )}
                </div>
              );
            })}
          </div>
        )}

        {error && (
          <p role="alert" className="text-sm text-destructive">
            {errorText(error)}
          </p>
        )}
      </CardContent>
    </Card>
  );
}
