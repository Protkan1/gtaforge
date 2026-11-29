import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ImagePlus, Info, LayoutGrid, List, Trash2, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { EmptyGarage } from "@/components/EmptyGarage";
import { ModThumb } from "@/components/ModThumb";
import { PageHeader } from "@/components/PageHeader";
import { Plate } from "@/components/Plate";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { ActionMenu } from "@/components/ui/menu";
import { api, type InstalledMod, QK } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { useMotionOff } from "@/lib/motion";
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

function useDate() {
  const { i18n } = useTranslation();
  return (secs: number) =>
    new Date(secs * 1000).toLocaleString(i18n.language, {
      dateStyle: "medium",
      timeStyle: "short",
    });
}

/** Side panel with the technical facts (pack, folders) and the actions. */
function DetailsPanel({
  mod,
  thumb,
  onClose,
  onChangeImage,
  onRemove,
}: {
  mod: InstalledMod;
  thumb: string | null;
  onClose: () => void;
  onChangeImage: () => void;
  onRemove: () => void;
}) {
  const { t } = useTranslation();
  const date = useDate();
  const models = mod.parts.flatMap((p) => p.models);
  return (
    <motion.aside
      role="dialog"
      aria-label={t("installed.details", { name: titleOf(mod) })}
      className="fixed inset-y-0 right-0 z-40 flex w-[26rem] max-w-full flex-col gap-5 overflow-y-auto bg-raised p-6 shadow-2xl shadow-black/50"
      initial={{ x: "100%" }}
      animate={{ x: 0 }}
      exit={{ x: "100%" }}
      transition={{ duration: 0.2, ease: [0.4, 0, 0.2, 1] }}
      data-testid="details-panel"
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="font-car text-lg">{titleOf(mod)}</h2>
          <p className="text-xs break-all text-muted-foreground">{mod.name}</p>
        </div>
        <Button size="sm" variant="ghost" onClick={onClose} aria-label={t("common.close")}>
          <X aria-hidden />
        </Button>
      </div>
      <ModThumb
        src={thumb}
        kind={models.length > 0 ? "vehicle" : "other"}
        title={titleOf(mod)}
        models={models}
        vehicleClass={mod.parts[0]?.classes[0]}
      />
      {models.length > 0 && (
        <div className="space-y-2">
          <p className="text-sm text-muted-foreground">{t("installed.models")}</p>
          <div className="flex flex-wrap gap-2">
            {models.map((m) => (
              <Plate key={m} name={m} />
            ))}
          </div>
        </div>
      )}
      <dl className="space-y-3 text-sm">
        {mod.parts.map((p) => (
          <div key={`${p.title}-${p.folder}`} className="space-y-0.5">
            <dt className="text-muted-foreground">
              {p.title === "manual"
                ? t("installed.manualFiles")
                : p.pack
                  ? t("installed.inPack", { pack: p.pack })
                  : t("installed.separate")}
            </dt>
            <dd className="font-mono text-xs break-all">{p.folder}</dd>
          </div>
        ))}
        <div className="flex justify-between gap-4">
          <dt className="text-muted-foreground">{t("installed.size")}</dt>
          <dd className="tabular-nums">{mod.sizeBytes > 0 ? formatBytes(mod.sizeBytes) : "—"}</dd>
        </div>
        <div className="flex justify-between gap-4">
          <dt className="text-muted-foreground">{t("installed.date")}</dt>
          <dd className="tabular-nums">{date(mod.installedAt)}</dd>
        </div>
      </dl>
      <div className="mt-auto flex gap-2">
        <Button variant="secondary" onClick={onChangeImage}>
          <ImagePlus aria-hidden />
          {t("mods.changeImage")}
        </Button>
        <Button variant="ghost" className="text-destructive" onClick={onRemove}>
          <Trash2 aria-hidden />
          {t("installed.remove")}
        </Button>
      </div>
    </motion.aside>
  );
}

export function InstalledModsPage() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const date = useDate();
  const off = useMotionOff();
  const qc = useQueryClient();
  const list = useQuery({ queryKey: QK.installed, queryFn: api.modsInstalled, retry: false });
  const [confirm, setConfirm] = useState<InstalledMod | null>(null);
  const [details, setDetails] = useState<InstalledMod | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [images, setImages] = useState<Record<string, string>>({});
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
      setDetails(null);
      setMessage(t("installed.removed", { name: m ? titleOf(m) : id }));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const changeImage = (id: string) => {
    api
      .modsSetImage(id)
      .then((url) => {
        if (url) setImages((prev) => ({ ...prev, [id]: url }));
      })
      .catch(() => undefined);
  };
  const error = list.error ?? remove.error;
  const thumbOf = (m: InstalledMod) => images[m.id] ?? m.thumbnail;

  return (
    <>
      <PageHeader title={t("installed.title")} description={t("installed.description")}>
        <div className="flex gap-1" role="group" aria-label={t("installed.view")}>
          {(["grid", "list"] as const).map((v) => (
            <Button
              key={v}
              size="sm"
              variant={view === v ? "secondary" : "ghost"}
              aria-pressed={view === v}
              onClick={() => {
                setView(v);
              }}
            >
              {v === "grid" ? <LayoutGrid aria-hidden /> : <List aria-hidden />}
              {t(`installed.${v}`)}
            </Button>
          ))}
        </div>
      </PageHeader>
      {message && (
        <p className="mb-3 text-sm text-success" role="status">
          {message}
        </p>
      )}
      {error && (
        <p role="alert" className="mb-3 text-sm text-destructive">
          {errorText(error)}
        </p>
      )}
      {list.data?.length === 0 && <EmptyGarage />}
      <ul
        data-testid={`installed-${view}`}
        className={
          view === "grid"
            ? "grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-4"
            : "space-y-2"
        }
      >
        <AnimatePresence initial={false}>
          {list.data?.map((m) => {
            const models = m.parts.flatMap((p) => p.models);
            const kind = models.length > 0 ? "vehicle" : "other";
            const meta = [
              m.sizeBytes > 0 ? formatBytes(m.sizeBytes) : null,
              date(m.installedAt),
            ].filter(Boolean);
            const menu = (
              <ActionMenu
                label={t("installed.actions", { name: titleOf(m) })}
                items={[
                  {
                    label: t("installed.detailsItem"),
                    icon: <Info aria-hidden />,
                    onSelect: () => {
                      setDetails(m);
                    },
                  },
                  {
                    label: t("mods.changeImage"),
                    icon: <ImagePlus aria-hidden />,
                    onSelect: () => {
                      changeImage(m.id);
                    },
                  },
                  {
                    label: t("installed.remove"),
                    icon: <Trash2 aria-hidden />,
                    danger: true,
                    onSelect: () => {
                      setConfirm(m);
                    },
                  },
                ]}
              />
            );
            return (
              <motion.li
                key={m.id}
                layout={!off}
                initial={false}
                exit={off ? { opacity: 0 } : { opacity: 0, x: -48, scale: 0.94 }}
                transition={{ duration: 0.3, ease: [0.4, 0, 0.2, 1] }}
                data-testid="installed-mod"
                className={cn(
                  "rounded-lg bg-card",
                  view === "grid" ? "overflow-visible" : "flex items-center gap-4 p-3",
                )}
              >
                <ModThumb
                  src={thumbOf(m)}
                  kind={kind}
                  title={titleOf(m)}
                  models={models}
                  vehicleClass={m.parts[0]?.classes[0]}
                  size={view === "grid" ? "lg" : "sm"}
                  className={view === "grid" ? "rounded-b-none" : "w-36"}
                />
                <div
                  className={cn(
                    "flex min-w-0 flex-1 items-start justify-between gap-2",
                    view === "grid" && "px-4 pt-3 pb-4",
                  )}
                >
                  <div className="min-w-0 space-y-0.5">
                    <p className="font-car truncate text-[15px]">{titleOf(m)}</p>
                    {m.displayName && (
                      <p className="truncate text-xs text-muted-foreground">{m.cleanName}</p>
                    )}
                    <p className="text-xs text-muted-foreground tabular-nums">{meta.join(" · ")}</p>
                  </div>
                  {menu}
                </div>
              </motion.li>
            );
          })}
        </AnimatePresence>
      </ul>
      <AnimatePresence>
        {details && (
          <DetailsPanel
            key={details.id}
            mod={details}
            thumb={thumbOf(details)}
            onClose={() => {
              setDetails(null);
            }}
            onChangeImage={() => {
              changeImage(details.id);
            }}
            onRemove={() => {
              setConfirm(details);
            }}
          />
        )}
      </AnimatePresence>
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
              variant="destructive"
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
