import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { api, QK, type OivFileGroup } from "@/lib/api";

/** M4.5b: the groups of an installed OIV package's replacements, each
 * switched off or on without a re-install (to find which files a problem
 * comes from). Read only when opened: the package is read from the store. */
export function OivFileGroups({
  id,
  busy,
  onMessage,
}: {
  id: string;
  busy: boolean;
  onMessage: (text: string) => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const groups = useQuery({
    queryKey: QK.fileGroups(id),
    queryFn: () => api.modsOivFileGroups(id),
    enabled: open,
  });
  const name = (g: OivFileGroup) => {
    if (g.key === "outdated") return t("installed.fileGroupOutdated");
    if (g.key === "scripts" && g.folder === "")
      return t("installed.fileGroupScripts", { title: g.title });
    // A replace package next to other packages: a short name; what it does
    // goes on its own line (owner, 2026-12-17).
    if (g.key === "package") return /prop/i.test(g.title) ? t("installed.fileGroupProps") : g.title;
    if (g.key === "reshade" && g.folder === "")
      return t("installed.fileGroupReShade", { title: g.title });
    // Groups by meaning (packages with many game folders, M6 Redux).
    if (g.key === "shaders") return t("installed.fileGroupShaders");
    if (g.key === "visuals") return t("installed.fileGroupVisuals");
    if (g.key === "gameplay") return t("installed.fileGroupGameplay");
    if (g.key === "models") return t("installed.fileGroupModels");
    return g.key;
  };
  const toggle = useMutation({
    mutationFn: (v: { g: OivFileGroup; on: boolean }) =>
      api.modsOivFiles(id, v.g.part, v.g.folder, v.g.key, v.on),
    onSuccess: (_r, v) => {
      onMessage(
        t(v.on ? "installed.fileGroupOnMsg" : "installed.fileGroupOffMsg", { name: name(v.g) }),
      );
      void qc.invalidateQueries({ queryKey: QK.fileGroups(id) });
    },
  });
  const list = groups.data ?? [];
  return (
    <details
      className="text-sm"
      data-testid="garage-file-groups"
      onToggle={(e) => {
        setOpen(e.currentTarget.open);
      }}
    >
      <summary className="cursor-pointer font-medium">{t("installed.fileGroups")}</summary>
      <p className="text-muted-foreground mt-1 text-xs">{t("installed.fileGroupsHint")}</p>
      {groups.isLoading && <p className="mt-1 text-xs">{t("installed.fileGroupsLoading")}</p>}
      <ul className="mt-2 space-y-1">
        {list.map((g) => {
          const pending =
            toggle.isPending &&
            toggle.variables.g.part === g.part &&
            toggle.variables.g.key === g.key &&
            toggle.variables.g.folder === g.folder;
          const on = pending ? toggle.variables.on : g.on;
          return (
            <li key={`${g.part}-${g.folder}-${g.key}`}>
              <label className="flex items-start gap-2">
                <input
                  type="checkbox"
                  className="mt-0.5"
                  checked={on}
                  disabled={busy || toggle.isPending}
                  onChange={() => {
                    toggle.mutate({ g, on: !g.on });
                  }}
                />
                <span>
                  <span className="font-mono text-xs break-all">{name(g)}</span>{" "}
                  <span className="text-muted-foreground text-xs">
                    ({t("installed.fileGroupCount", { count: g.files.length })})
                  </span>
                  {g.key === "package" && (
                    <span
                      className="text-muted-foreground block text-xs"
                      data-testid="file-group-note"
                    >
                      {g.note ?? t("installed.fileGroupPackageHint")}
                    </span>
                  )}
                  {g.key === "scripts" && g.folder === "" && (
                    <span
                      className="text-muted-foreground block font-mono text-xs break-all"
                      data-testid="file-group-scripts"
                    >
                      {g.files.join(", ")}
                    </span>
                  )}
                </span>
              </label>
            </li>
          );
        })}
      </ul>
    </details>
  );
}
