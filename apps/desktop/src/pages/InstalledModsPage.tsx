import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { PackExportButton } from "@/components/PackExport";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  Check,
  FolderOpen,
  ImagePlus,
  Info,
  LayoutGrid,
  List,
  Loader2,
  Power,
  PowerOff,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { EmptyGarage } from "@/components/EmptyGarage";
import { type ModKind, ModThumb } from "@/components/ModThumb";
import { CarSoundLine, CarSoundPicker, CarSoundsDialog } from "@/components/CarSounds";
import { PageHeader } from "@/components/PageHeader";
import { RemovalOverlay } from "@/components/RemovalOverlay";
import { Renamed } from "@/components/Renamed";
import { CARD_LINES, ReplaceBadges } from "@/components/ReplaceBadges";
import { Plate } from "@/components/Plate";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { ActionMenu } from "@/components/ui/menu";
import { api, type CarSound, type InstalledMod, QK } from "@/lib/api";
import { OivAddons } from "@/components/OivAddons";
import { OivFileGroups } from "@/components/OivFileGroups";
import { formatBytes } from "@/lib/format";
import {
  type GarageKind,
  type GarageSort,
  coordsText,
  garageView,
  kindOf,
  thumbKindOf,
  kindsOf,
  titleOf,
} from "@/lib/garage";
import { useMotionOff } from "@/lib/motion";
import { conflictModelOf, replaceThumbKind, useModReplaces, useUseThis } from "@/lib/replaces";
import { useCarSounds } from "@/lib/carSounds";
import { useErrorText } from "@/lib/useErrorText";
import { useNote } from "@/lib/useNote";
import { useRemoveProgress } from "@/lib/useRemoveProgress";
import { cn } from "@/lib/utils";
import { clearFinished } from "@/store/installSession";

type View = "grid" | "list";
const VIEW_KEY = "gtaforge.installed.view";

/** Owner, 2026-12-20: what a package left out, in three plain groups. */
const LEFT_OUT_ON_PURPOSE = [
  "oiv_skip_gameconfig",
  "oiv_skip_root_file",
  "oiv_movie_left_out",
  "oiv_skip_mount",
  "oiv_skip_needs_mount",
];
function leftOutGroups(items: { code: string }[]) {
  const same = items.filter((i) => i.code === "oiv_skip_same_name").length;
  const purpose = items.filter((i) => LEFT_OUT_ON_PURPOSE.includes(i.code)).length;
  const audio = items.filter((i) => i.code === "oiv_skip_audio").length;
  const other = items.length - same - purpose - audio;
  return { total: items.length, audio, same, purpose, other };
}

function loadView(): View {
  try {
    return localStorage.getItem(VIEW_KEY) === "list" ? "list" : "grid";
  } catch {
    return "grid";
  }
}

/** Installed names with the mod's own name where GTAForge renamed a car. */
function renamedOf(m: InstalledMod): { from: string | null; name: string }[] {
  return m.parts.flatMap((p) =>
    p.models.map((name, i) => ({ name, from: p.renamedFrom[i] ?? null })),
  );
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
  names,
  sounds,
  busy,
  onMessage,
}: {
  mod: InstalledMod;
  /** A115: the mod's add-on cars and their sounds. */
  sounds: CarSound[];
  busy: boolean;
  onMessage: (text: string) => void;
  thumb: string | null;
  onClose: () => void;
  onChangeImage: () => void;
  onRemove: () => void;
  /** Names of other installed mods, by id. */
  names: (ids: string[]) => string;
}) {
  const { t } = useTranslation();
  const note = useNote();
  const date = useDate();
  const models = mod.parts.flatMap((p) => p.models);
  const weapons = mod.parts.flatMap((p) => p.weapons ?? []);
  const peds = mod.parts.flatMap((p) =>
    (p.peds ?? []).map((name) => ({ name, label: p.pedLabel ?? null })),
  );
  // A hand-mapped part whose files all became shared (A104) shows nothing.
  const parts = mod.parts.filter((p) => !(p.title === "manual" && p.files.length === 0));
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
        kind={thumbKindOf(mod)}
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
      <CarSoundPicker cars={sounds} busy={busy} onMessage={onMessage} />
      {weapons.length > 0 && (
        <div className="space-y-2" data-testid="weapon-spawn-names">
          <p className="text-sm text-muted-foreground">{t("installed.weaponSpawnNames")}</p>
          <div className="flex flex-wrap gap-2">
            {weapons.map((w) => (
              <Plate key={w} name={w} size="sm" />
            ))}
          </div>
          <p className="text-xs text-muted-foreground" data-testid="weapon-how">
            {t("installed.weaponHow")}
          </p>
        </div>
      )}
      {(mod.partsLeftOut ?? []).map((p) => (
        <p key={p.title} className="text-sm text-muted-foreground" data-testid="part-left-out">
          {t("install.leftOutPart", { part: p.title, why: note("blocker", p.reason) })}
        </p>
      ))}
      {(mod.pedsLeftOut ?? []).length > 0 && (
        <p className="text-sm text-muted-foreground" data-testid="peds-left-out">
          {t("installed.pedsLeftOut", { names: (mod.pedsLeftOut ?? []).join(", ") })}
        </p>
      )}
      {peds.length > 0 && (
        <div className="space-y-2" data-testid="ped-spawn-names">
          <p className="text-sm text-muted-foreground">{t("installed.pedSpawnNames")}</p>
          <div className="space-y-2">
            {peds.map((p) => (
              <div key={p.name} className="flex items-center gap-3" data-testid="ped-row">
                {mod.pedPictures?.[p.name] && (
                  <img
                    src={mod.pedPictures[p.name]}
                    alt=""
                    className="size-12 shrink-0 rounded-sm object-cover"
                  />
                )}
                <div className="min-w-0 space-y-1">
                  {p.label && <p className="truncate text-sm">{p.label}</p>}
                  <Plate name={p.name} size="sm" />
                </div>
              </div>
            ))}
          </div>
          <p className="text-xs text-muted-foreground" data-testid="ped-how">
            {t("installed.pedHow")}
          </p>
          <p className="text-xs text-muted-foreground" data-testid="ped-money-tip">
            {t("installed.pedMoneyTip")}
          </p>
        </div>
      )}
      <dl className="space-y-3 text-sm">
        {parts.map((p) => (
          <div key={`${p.title}-${p.folder}`} className="space-y-0.5">
            <dt className="text-muted-foreground">
              {p.kind.startsWith("script") || p.kind === "ragePlugin"
                ? t(`installed.scriptKind.${p.kind}`, { title: p.title })
                : p.kind === "oivPackage"
                  ? t("installed.oivPackage", { title: p.title })
                  : p.title === "manual"
                    ? t("installed.manualFiles")
                    : p.pack
                      ? t("installed.inPack", { pack: p.pack })
                      : t("installed.separate")}
            </dt>
            {p.kind.startsWith("script") || p.kind === "ragePlugin" ? (
              <dd>
                <ul className="space-y-0.5" data-testid="part-files">
                  {p.files.map((f) => (
                    <li key={f} className="font-mono text-xs break-all">
                      {f.replace(/\//g, "\\")}
                      {p.compatPatched?.includes(f) && (
                        <span className="ml-2 font-sans text-success" data-testid="patched-file">
                          {t("installed.patchedFile")}
                        </span>
                      )}
                    </li>
                  ))}
                </ul>
              </dd>
            ) : (
              <dd className="font-mono text-xs break-all">{p.folder}</dd>
            )}
          </div>
        ))}
        {(mod.leftOut ?? []).length > 0 && (
          <div className="space-y-0.5" data-testid="left-out-files">
            <dt className="text-muted-foreground">{t("installed.leftOutTitle")}</dt>
            <dd>
              <ul className="space-y-0.5">
                {(mod.leftOut ?? []).map((l) => (
                  <li key={`${l.code}-${l.what}`} className="text-xs break-all">
                    <span className="font-mono">{l.what.replace(/\//g, "\\")}</span>
                    <span className="ml-2 text-muted-foreground">
                      {t(`installed.leftOutWhy.${l.code}`, {
                        defaultValue: t("installed.leftOutWhy.other"),
                      })}
                    </span>
                  </li>
                ))}
              </ul>
            </dd>
          </div>
        )}
        {(mod.libraries ?? []).length > 0 && (
          <div className="space-y-0.5" data-testid="shared-libraries">
            <dt className="text-muted-foreground">{t("installed.sharedLibraries")}</dt>
            {(mod.libraries ?? []).map((l) => (
              <dd key={l.name}>
                {l.with.length > 0
                  ? t("installed.sharedWith", { name: l.name, names: names(l.with) })
                  : l.name}
              </dd>
            ))}
          </div>
        )}
        {mod.menuKey && (
          <div className="flex justify-between gap-4" data-testid="menu-key">
            <dt className="text-muted-foreground">{t("installed.menuKey")}</dt>
            <dd>
              <kbd className="rounded bg-card px-1.5 py-0.5 font-mono text-xs">{mod.menuKey}</kbd>
            </dd>
          </div>
        )}
        {mod.keyConflict && (
          <div className="text-warning" data-testid="key-conflict">
            <dt className="font-medium">{t("needs.keyTitle")}</dt>
            <dd>
              {t(
                mod.keyConflict[0] === "conflict:key-ragecoop-menyoo"
                  ? "needs.state.key_conflict_ragecoop"
                  : "needs.state.key_conflict",
                { present: mod.keyConflict[1] },
              )}
            </dd>
          </div>
        )}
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

/** From this many cards on, only the visible rows are rendered. */
const VIRTUALIZE_AT = 40;
const CARD_MIN = 272; // 17rem
const GAP = 16;

/** Width of an element, followed on resize. */
function useWidth(ref: React.RefObject<HTMLElement | null>): number {
  const [w, setW] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    setW(el.clientWidth);
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => {
      setW(el.clientWidth);
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
    };
  }, [ref]);
  return w;
}

/** Only the rows in view are in the DOM (100+ cars stay smooth). */
function VirtualRows({
  items,
  view,
  render,
}: {
  items: InstalledMod[];
  view: View;
  render: (m: InstalledMod) => React.ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const width = useWidth(box);
  const cols = view === "grid" ? Math.max(1, Math.floor((width + GAP) / (CARD_MIN + GAP))) : 1;
  const rows = Math.ceil(items.length / cols);
  const [margin, setMargin] = useState(0);
  const scroller = () => box.current?.closest("main") ?? null;
  useLayoutEffect(() => {
    const el = box.current;
    const main = el?.closest("main");
    if (!el || !main) return;
    setMargin(el.getBoundingClientRect().top - main.getBoundingClientRect().top + main.scrollTop);
  }, [view, items.length]);
  // The virtualizer's functions are only used in this component's own render.
  // eslint-disable-next-line react-hooks/incompatible-library
  const v = useVirtualizer({
    count: rows,
    getScrollElement: scroller,
    estimateSize: () => (view === "grid" ? 300 : 96),
    overscan: 3,
    scrollMargin: margin,
    initialRect: { width: 1000, height: 900 },
  });
  return (
    <div
      ref={box}
      data-testid={`installed-${view}`}
      data-virtual="true"
      style={{ height: v.getTotalSize(), position: "relative" }}
    >
      {v.getVirtualItems().map((r) => (
        <ul
          key={r.key}
          data-index={r.index}
          ref={v.measureElement}
          className="absolute inset-x-0 top-0 grid"
          style={{
            transform: `translateY(${String(r.start - margin)}px)`,
            gridTemplateColumns: `repeat(${String(cols)}, minmax(0, 1fr))`,
            gap: view === "grid" ? GAP : 8,
            paddingBottom: view === "grid" ? GAP : 8,
          }}
        >
          {items.slice(r.index * cols, r.index * cols + cols).map(render)}
        </ul>
      ))}
    </div>
  );
}

/** Empty places for the cards until the list is there. */
function GarageLoading() {
  const { t } = useTranslation();
  return (
    <div role="status" aria-label={t("installed.loading")}>
      <div
        aria-hidden
        className="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-4 opacity-60"
      >
        {Array.from({ length: 6 }, (_, i) => (
          <div key={i} className="h-56 rounded-lg bg-card" />
        ))}
      </div>
    </div>
  );
}

export function InstalledModsPage() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  // A115: add-on cars with their sounds, for the cards, Details and the
  // bulk window.
  const soundsView = useCarSounds();
  const carsOf = (id: string): CarSound[] =>
    (soundsView.data?.cars ?? []).filter((c) => c.modId === id);
  const [soundsOpen, setSoundsOpen] = useState(false);
  const date = useDate();
  const off = useMotionOff();
  const qc = useQueryClient();
  const list = useQuery({ queryKey: QK.installed, queryFn: api.modsInstalled, retry: false });
  // Read from the stored mods, which takes longer: the cards do not wait.
  const checks = useQuery({
    queryKey: QK.installedChecks,
    queryFn: api.modsInstalledChecks,
    enabled: list.isSuccess,
    retry: false,
  });
  const all = useMemo(
    () => (list.data ?? []).map((m) => ({ ...m, ...checks.data?.[m.id] })),
    [list.data, checks.data],
  );
  const openFolder = useMutation({ mutationFn: () => api.openGameFolder() });
  // A120, A125: GTAForge never starts RAGEPluginHook.exe; it opens the
  // folder and says which file to start.
  const hasRage = (list.data ?? []).some(
    (m) => !m.disabled && m.parts.some((p) => p.kind === "ragePlugin"),
  );
  // A126: JulioNIB's mods (NIBSHDotNet) and LSPDFR freeze the game together.
  const hasNib = (list.data ?? []).some(
    (m) =>
      !m.disabled &&
      m.parts.some((p) =>
        p.files.some((f) => {
          const l = f.toLowerCase();
          return l.endsWith(".ndll") || l.endsWith("nibshdotnet_loader.asi");
        }),
      ),
  );
  const [confirm, setConfirm] = useState<InstalledMod | null>(null);
  const [picked, setPicked] = useState<InstalledMod | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [images, setImages] = useState<Record<string, string>>({});
  const [view, setViewState] = useState<View>(loadView);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<GarageSort>("name");
  const [kind, setKind] = useState<GarageKind>("all");
  // `?mod=<id>` (from the disk usage view) opens that mod's card.
  const [params, setParams] = useSearchParams();
  const wanted = params.get("mod");
  const details = all.find((x) => x.id === (picked?.id ?? wanted)) ?? picked;
  const setDetails = (m: InstalledMod | null) => {
    setPicked(m);
    if (wanted !== null) setParams({}, { replace: true });
  };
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
      clearFinished();
      setMessage(t("installed.removed", { name: m ? titleOf(m) : id }));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const note = useNote();
  const [askDisable, setAskDisable] = useState<InstalledMod | null>(null);
  const [askForget, setAskForget] = useState<InstalledMod | null>(null);
  const disable = useMutation({
    mutationFn: (id: string) => api.modsDisable(id),
    onSuccess: (_r, id) => {
      const m = list.data?.find((x) => x.id === id);
      setAskDisable(null);
      clearFinished();
      setMessage(t("installed.disabledMsg", { name: m ? titleOf(m) : id }));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const enable = useMutation({
    mutationFn: (id: string) => api.modsEnable(id),
    onSuccess: (r, id) => {
      const m = list.data?.find((x) => x.id === id);
      const restored = r.restored ?? [];
      setMessage(
        t("installed.enabledMsg", { name: m ? titleOf(m) : id }) +
          (restored.length > 0 ? ` ${t("install.restored", { files: restored.join(", ") })}` : ""),
      );
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const setting = useMutation({
    mutationFn: (v: { id: string; file: string; key: string; apply: boolean }) =>
      api.modsSetSetting(v.id, v.file, v.key, v.apply),
    onSuccess: (_r, v) => {
      setMessage(
        t(v.apply ? "installed.settingApplied" : "installed.settingReset", { key: v.key }),
      );
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  // A92: the package's own ReShade build, switched without a re-install.
  const reshadeBuild = useMutation({
    mutationFn: (v: { id: string; on: boolean }) => api.modsReshadeBuild(v.id, v.on),
    onSuccess: (_r, v) => {
      setMessage(t(v.on ? "installed.reshadeBuildOnMsg" : "installed.reshadeBuildOffMsg"));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  // M6a: an optional add-on, added or removed without a re-install.
  const addon = useMutation({
    mutationFn: (v: { id: string; dir: string; on: boolean; title: string }) =>
      api.modsOivAddon(v.id, v.dir, v.on),
    onSuccess: (_r, v) => {
      setMessage(t(v.on ? "installed.addonOnMsg" : "installed.addonOffMsg", { name: v.title }));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  // A135: the ReShade preset of a package with presets.
  const preset = useMutation({
    mutationFn: (v: { id: string; preset: string }) => api.modsReshadePreset(v.id, v.preset),
    onSuccess: () => {
      setMessage(t("installed.presetMsg"));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  // A94: in-game MSAA off for a mod that asks for it.
  const msaaOff = useMutation({
    mutationFn: (v: { id: string; on: boolean }) => api.modsMsaaOff(v.id, v.on),
    onSuccess: (_r, v) => {
      setMessage(t(v.on ? "installed.msaaOffOnMsg" : "installed.msaaOffOffMsg"));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const copyLocation = (l: { x: number; y: number; z: number }) => {
    void navigator.clipboard
      .writeText(coordsText(l))
      .then(() => {
        setMessage(t("installed.locationCopied", { coords: coordsText(l) }));
      })
      .catch(() => undefined);
  };
  const forget = useMutation({
    mutationFn: (id: string) => api.modsForgetDisabled(id),
    onSuccess: (_r, id) => {
      const m = list.data?.find((x) => x.id === id);
      setAskForget(null);
      setMessage(t("installed.removed", { name: m ? titleOf(m) : id }));
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const removing = useRemoveProgress(remove.isPending || disable.isPending);
  // One Garage action at a time: every menu is locked while one runs, so
  // quick clicks cannot queue more actions unseen (owner finding,
  // 2026-12-01: five "Etkinleştir" ran back to back).
  const busy =
    remove.isPending ||
    disable.isPending ||
    enable.isPending ||
    forget.isPending ||
    setting.isPending;
  const enabling = enable.isPending ? list.data?.find((x) => x.id === enable.variables) : undefined;
  /** What removing this mod does, in words that fit its kind. */
  /** Names of installed mods by id (for the dependents warning). */
  const names = (ids: string[] | undefined) =>
    (ids ?? [])
      .map((id) => {
        const d = list.data?.find((x) => x.id === id);
        return d ? titleOf(d) : id;
      })
      .join(", ");
  /** M4 close: mods that stop working without `m`, or that keep its library file. */
  const dependents = (m: InstalledMod) => (
    <>
      {(m.neededBy ?? []).length > 0 && (
        <p className="mt-2 text-sm font-medium text-warning" role="note" data-testid="needed-by">
          {t("installed.neededBy", { names: names(m.neededBy) })}
        </p>
      )}
      {(m.usedBy ?? []).length > 0 && (
        <p className="mt-2 text-sm text-muted-foreground" data-testid="used-by">
          {t("installed.usedBy", { names: names(m.usedBy) })}
        </p>
      )}
    </>
  );
  const replaces = useModReplaces();
  const useThis = useUseThis((p) => {
    setMessage(t("replace.winnerSet", { model: p.model, name: p.modName }));
  });
  /** Thumbnail kind: a replace-only mod shows its category (M5a). */
  const thumbKind = (m: InstalledMod): ModKind => {
    const k = thumbKindOf(m);
    if (k !== "other") return k;
    const c = replaceThumbKind(replaces.get(m.id));
    return c ?? "other";
  };
  const thumbModels = (m: InstalledMod) => {
    const models = m.parts.flatMap((p) => p.models);
    if (models.length > 0) return models;
    return (replaces.get(m.id) ?? [])
      .filter((r) => r.part.category === "vehicle")
      .map((r) => r.part.model);
  };
  const confirmText = (m: InstalledMod) => {
    // A137: the update goes first (removing this one alone is refused).
    if (m.updatedBy) return t("installed.confirmUpdatedBy", { name: m.updatedBy });
    const rs = replaces.get(m.id) ?? [];
    if (rs.length > 0 && m.parts.every((p) => p.kind === "replace"))
      return t("installed.confirmReplace", { models: rs.map((r) => r.part.model).join(", ") });
    // A mod with its own scripts too (GTAO Diamond Casino) loses its own
    // files; only the shared libraries other mods use stay (owner test).
    const kept = (m.libraries ?? []).filter((l) => l.with.length > 0);
    if (m.parts.some((p) => p.kind !== "scriptLibrary") && kept.length > 0)
      return t("installed.confirmKeepsLibraries", {
        names: kept.map((l) => l.name).join(", "),
      });
    const lib = m.parts.find((p) => p.kind === "scriptLibrary");
    if (lib)
      return lib.sharedUsers > 0
        ? t("installed.confirmLibraryUsed", { count: lib.sharedUsers })
        : t("installed.confirmLibrary");
    const kinds = kindsOf(m);
    if (kinds.length > 1)
      return t("installed.confirmMixed", {
        kinds: kinds.map((k) => t(`installed.kinds.${k}`)).join(" + "),
      });
    if (kinds.includes("script")) return t("installed.confirmScript");
    if (kinds.includes("map")) return t("installed.confirmMap");
    return kindOf(m) === "vehicle" ? t("installed.confirmText") : t("installed.confirmOther");
  };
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
  const shown = useMemo(
    () =>
      garageView(all, {
        query,
        kind,
        sort,
        conflictModel: (m) => conflictModelOf(replaces.get(m.id)),
      }),
    [all, query, kind, sort, replaces],
  );
  const virtual = shown.length >= VIRTUALIZE_AT;

  const card = (m: InstalledMod, animated: boolean) => {
    const models = thumbModels(m);
    const rs = replaces.get(m.id) ?? [];
    const meta = [m.sizeBytes > 0 ? formatBytes(m.sizeBytes) : null, date(m.installedAt)].filter(
      Boolean,
    );
    const body = (
      <>
        <ModThumb
          src={thumbOf(m)}
          kind={thumbKind(m)}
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
            {(m.displayName ?? m.version) && (
              <p className="truncate text-xs text-muted-foreground" data-testid="subtitle">
                {m.version ? t("installed.version", { version: m.version }) : m.cleanName}
              </p>
            )}
            <Renamed pairs={renamedOf(m)} />
            <CarSoundLine cars={carsOf(m.id)} />
            <p className="text-xs text-muted-foreground tabular-nums">{meta.join(" · ")}</p>
            {!m.disabled && rs.length > 0 && (
              <ReplaceBadges
                replaces={rs}
                busy={busy || useThis.isPending}
                onUse={(p) => {
                  setMessage(null);
                  useThis.mutate(p);
                }}
              />
            )}
            {m.disabled && (
              <p className="text-xs font-medium text-muted-foreground" data-testid="disabled-badge">
                {t("installed.disabledBadge")}
              </p>
            )}
            {m.parts.some((p) => (p.compatPatched ?? []).length > 0) && (
              <p
                className="text-xs font-medium text-success"
                title={t("installed.patchedHint")}
                data-testid="patched-badge"
              >
                {t("installed.patchedBadge")}
              </p>
            )}
            {m.keyConflict && (
              <p
                className="text-xs font-medium text-warning"
                title={t(
                  m.keyConflict[0] === "conflict:key-ragecoop-menyoo"
                    ? "needs.state.key_conflict_ragecoop"
                    : "needs.state.key_conflict",
                  { present: m.keyConflict[1] },
                )}
                data-testid="key-conflict-badge"
              >
                {t("needs.keyTitle")}: {m.keyConflict[1]}
              </p>
            )}
            {m.risk && (
              <p
                className="text-xs font-medium text-warning"
                title={m.risk.reasons.map((n) => note("compatReason", n)).join(" ")}
                data-testid="risk-badge"
              >
                {t("installed.riskBadge")}
              </p>
            )}
            {m.location && (
              <button
                type="button"
                className="block text-left text-xs text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
                title={t("installed.locationCopy")}
                data-testid="location"
                onClick={(e) => {
                  e.stopPropagation();
                  if (m.location) copyLocation(m.location);
                }}
              >
                {t("installed.location", { coords: coordsText(m.location) })}
              </button>
            )}
            {m.reshadeBuild !== undefined && m.reshadeBuild !== null && !m.disabled && (
              <label
                className="flex items-start gap-2 text-xs text-muted-foreground"
                data-testid="reshade-build"
                onClick={(e) => {
                  e.stopPropagation();
                }}
              >
                <input
                  type="checkbox"
                  className="mt-0.5"
                  checked={m.reshadeBuild}
                  disabled={busy || reshadeBuild.isPending}
                  onChange={() => {
                    reshadeBuild.mutate({ id: m.id, on: !m.reshadeBuild });
                  }}
                />
                <span>{t("installed.reshadeBuild")}</span>
              </label>
            )}
            {m.updateOf && (
              <p className="text-xs text-muted-foreground" data-testid="update-of">
                {t("installed.updateOf", { name: m.updateOf })}
              </p>
            )}
            {(m.leftOut ?? []).length > 0 && !m.disabled && (
              <p className="text-xs text-warning" data-testid="left-out">
                {(() => {
                  const g = leftOutGroups(m.leftOut ?? []);
                  const parts = [
                    g.audio > 0 ? t("installed.leftOutAudio", { count: g.audio }) : null,
                    g.same > 0 ? t("installed.leftOutSame", { count: g.same }) : null,
                    g.other > 0 ? t("installed.leftOutOther", { count: g.other }) : null,
                    g.purpose > 0 ? t("installed.leftOutPurpose", { count: g.purpose }) : null,
                  ].filter((x) => x !== null);
                  return t("installed.leftOut", { count: g.total, parts: parts.join(", ") });
                })()}
              </p>
            )}
            {m.reshadePresets && !m.disabled && (
              <label
                className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground"
                data-testid="reshade-preset"
                onClick={(e) => {
                  e.stopPropagation();
                }}
              >
                <span>{t("installed.preset")}</span>
                <select
                  className="rounded border bg-background px-1 py-0.5"
                  value={m.reshadePresets.current}
                  disabled={busy || preset.isPending}
                  onChange={(e) => {
                    preset.mutate({ id: m.id, preset: e.target.value });
                  }}
                >
                  {m.reshadePresets.options.map((o) => (
                    <option key={o} value={o}>
                      {o.replace(/\.ini$/i, "")}
                    </option>
                  ))}
                  <option value="">{t("installed.presetNone")}</option>
                </select>
              </label>
            )}
            {m.msaaOff !== undefined && m.msaaOff !== null && !m.disabled && (
              <label
                className="flex items-start gap-2 text-xs text-muted-foreground"
                data-testid="msaa-off"
                onClick={(e) => {
                  e.stopPropagation();
                }}
              >
                <input
                  type="checkbox"
                  className="mt-0.5"
                  checked={m.msaaOff}
                  disabled={busy || msaaOff.isPending}
                  onChange={() => {
                    msaaOff.mutate({ id: m.id, on: !m.msaaOff });
                  }}
                />
                <span>{t("installed.msaaOff")}</span>
              </label>
            )}
            {(m.addons ?? []).length > 0 && !m.disabled && (
              <div
                onClick={(e) => {
                  e.stopPropagation();
                }}
              >
                <OivAddons
                  addons={m.addons ?? []}
                  busy={busy || addon.isPending}
                  testId="garage-addons"
                  onToggle={(a, on) => {
                    addon.mutate({ id: m.id, dir: a.dir, on, title: a.title });
                  }}
                />
              </div>
            )}
            {m.parts.some((p) => p.kind === "oivPackage") && !m.disabled && (
              <div
                onClick={(e) => {
                  e.stopPropagation();
                }}
              >
                <OivFileGroups id={m.id} busy={busy} onMessage={setMessage} />
              </div>
            )}
            {(m.settings ?? []).map((s) => {
              const on = s.current === s.suggested;
              return (
                <div
                  key={`${s.file}-${s.key}`}
                  className="flex flex-wrap items-center gap-x-2 text-xs"
                  data-testid="mod-setting"
                >
                  <span
                    className={on ? "text-muted-foreground" : "text-warning"}
                    title={t(`settingAbout.${s.about}`)}
                  >
                    {s.key} = {s.current ?? "?"}
                  </span>
                  {!on || s.shipped !== s.suggested ? (
                    <button
                      type="button"
                      disabled={busy || m.disabled === true}
                      className="font-medium text-primary hover:underline disabled:opacity-40"
                      onClick={(e) => {
                        e.stopPropagation();
                        setting.mutate({ id: m.id, file: s.file, key: s.key, apply: !on });
                      }}
                    >
                      {on
                        ? t("installed.settingBack", { value: s.shipped ?? "?" })
                        : t("installed.settingApply", { value: s.suggested })}
                    </button>
                  ) : null}
                </div>
              );
            })}
          </div>
          <ActionMenu
            disabled={busy}
            label={t("installed.actions", { name: titleOf(m) })}
            items={
              m.disabled
                ? [
                    {
                      label: t("installed.enable"),
                      icon: <Power aria-hidden />,
                      onSelect: () => {
                        enable.mutate(m.id);
                      },
                    },
                    {
                      label: t("installed.forget"),
                      icon: <Trash2 aria-hidden />,
                      danger: true,
                      onSelect: () => {
                        setAskForget(m);
                      },
                    },
                  ]
                : [
                    {
                      label: t("installed.detailsItem"),
                      icon: <Info aria-hidden />,
                      onSelect: () => {
                        setDetails(m);
                      },
                    },
                    // Lines the card has no room for (CARD_LINES).
                    ...rs.slice(CARD_LINES).map((r) => ({
                      label: t("replace.menuLine", {
                        line: `${r.part.model} (${t(`replace.category.${r.part.category}`)})`,
                        name: r.used.modName,
                      }),
                      icon: <Info aria-hidden />,
                      onSelect: () => undefined,
                    })),
                    ...rs
                      .filter((r) => r.total > 1 && !r.winner)
                      .map((r) => ({
                        label: t("replace.menuUse", {
                          model: `${r.part.model} (${t(`replace.category.${r.part.category}`)}) · ${r.used.modName}`,
                        }),
                        icon: <Check aria-hidden />,
                        onSelect: () => {
                          useThis.mutate(r.part);
                        },
                      })),
                    {
                      label: t("mods.changeImage"),
                      icon: <ImagePlus aria-hidden />,
                      onSelect: () => {
                        changeImage(m.id);
                      },
                    },
                    {
                      label: t("installed.disable"),
                      icon: <PowerOff aria-hidden />,
                      onSelect: () => {
                        setAskDisable(m);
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
                  ]
            }
          />
        </div>
      </>
    );
    const className = cn(
      "rounded-lg bg-card",
      view === "grid" ? "overflow-visible" : "flex items-center gap-4 p-3",
      m.disabled && "opacity-60 grayscale",
    );
    return animated ? (
      <motion.li
        key={m.id}
        layout={!off}
        initial={false}
        exit={off ? { opacity: 0 } : { opacity: 0, x: -48, scale: 0.94 }}
        transition={{ duration: 0.3, ease: [0.4, 0, 0.2, 1] }}
        data-testid="installed-mod"
        className={className}
      >
        {body}
      </motion.li>
    ) : (
      <li key={m.id} data-testid="installed-mod" className={className}>
        {body}
      </li>
    );
  };

  return (
    <>
      <PageHeader title={t("installed.title")} description={t("installed.description")}>
        <PackExportButton />
        <Button
          size="sm"
          variant="secondary"
          data-testid="open-game-folder"
          onClick={() => {
            openFolder.mutate();
          }}
        >
          <FolderOpen aria-hidden />
          {t("installed.openGameFolder")}
        </Button>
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
      {hasRage && hasNib && (
        <p role="alert" className="mb-3 text-sm text-warning" data-testid="rage-nib-conflict">
          {t("installed.rageNibConflict")}
        </p>
      )}
      {hasRage && (
        <div className="mb-3 space-y-1 text-sm text-muted-foreground" data-testid="rage-start">
          <p>{t("installed.rageStart")}</p>
          <p>{t("installed.rageAltTab")}</p>
          <p data-testid="rage-tips">{t("installed.rageTips")}</p>
        </div>
      )}
      <CarSoundsDialog
        open={soundsOpen}
        busy={busy}
        onClose={() => {
          setSoundsOpen(false);
        }}
        onMessage={setMessage}
      />
      {enable.isPending && (
        <p className="mb-3 text-sm text-muted-foreground" role="status" data-testid="garage-busy">
          {t("installed.enabling", { name: enabling ? titleOf(enabling) : "" })}
        </p>
      )}
      {message && !busy && (
        <p className="mb-3 text-sm text-success" role="status">
          {message}
        </p>
      )}
      {error && (
        <p role="alert" className="mb-3 text-sm text-destructive">
          {errorText(error)}
        </p>
      )}
      {list.isPending && <GarageLoading />}
      {list.data?.length === 0 && <EmptyGarage />}
      {all.length > 0 && (
        <div className="mb-4 flex flex-wrap items-center gap-2" data-testid="garage-toolbar">
          {(soundsView.data?.cars.length ?? 0) > 0 && (
            <Button
              size="sm"
              variant="secondary"
              data-testid="sounds-open"
              onClick={() => {
                setSoundsOpen(true);
              }}
            >
              {t("sounds.bulkOpen")}
            </Button>
          )}
          <label className="relative min-w-56 flex-1">
            <span className="sr-only">{t("installed.search")}</span>
            <Search
              className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
              aria-hidden
            />
            <input
              type="search"
              value={query}
              placeholder={t("installed.searchHint")}
              onChange={(e) => {
                setQuery(e.target.value);
              }}
              className="h-9 w-full rounded-md bg-card pr-3 pl-8 text-sm placeholder:text-muted-foreground"
            />
          </label>
          <label className="flex items-center gap-2 text-sm text-muted-foreground">
            {t("installed.kind")}
            <select
              value={kind}
              onChange={(e) => {
                setKind(e.target.value as GarageKind);
              }}
              className="h-9 rounded-md bg-card px-2 text-foreground"
            >
              {(["all", "vehicle", "script", "map", "other", "disabled", "conflicts"] as const).map(
                (k) => (
                  <option key={k} value={k}>
                    {t(`installed.kinds.${k}`)}
                  </option>
                ),
              )}
            </select>
          </label>
          <label className="flex items-center gap-2 text-sm text-muted-foreground">
            {t("installed.sort")}
            <select
              value={sort}
              onChange={(e) => {
                setSort(e.target.value as GarageSort);
              }}
              className="h-9 rounded-md bg-card px-2 text-foreground"
            >
              {(["name", "date", "size"] as const).map((k) => (
                <option key={k} value={k}>
                  {t(`installed.sorts.${k}`)}
                </option>
              ))}
            </select>
          </label>
          <span className="text-sm text-muted-foreground tabular-nums" aria-live="polite">
            {shown.length === all.length
              ? t("installed.count", { count: all.length })
              : t("installed.countOf", { count: shown.length, total: all.length })}
          </span>
          {checks.isLoading && (
            <span role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
              <Loader2 className="size-3.5 animate-spin" aria-hidden />
              {t("installed.checking")}
            </span>
          )}
        </div>
      )}
      {all.length > 0 && shown.length === 0 && (
        <p className="text-sm text-muted-foreground">{t("installed.noMatch")}</p>
      )}
      {virtual ? (
        <VirtualRows items={shown} view={view} render={(m) => card(m, false)} />
      ) : (
        <ul
          // A new search, filter or sort shows the new list at once; only a
          // removal animates (exit) within the same list.
          key={`${query}|${kind}|${sort}`}
          data-testid={`installed-${view}`}
          className={
            view === "grid"
              ? "grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-4"
              : "space-y-2"
          }
        >
          <AnimatePresence initial={false}>{shown.map((m) => card(m, true))}</AnimatePresence>
        </ul>
      )}

      <AnimatePresence>
        {(remove.isPending || disable.isPending) && (
          <RemovalOverlay
            progress={removing}
            title={disable.isPending ? t("removal.disable") : t("removal.removeOne")}
          />
        )}
      </AnimatePresence>
      <AnimatePresence>
        {details && (
          <DetailsPanel
            key={details.id}
            mod={details}
            names={names}
            sounds={carsOf(details.id)}
            busy={busy}
            onMessage={setMessage}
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
        open={confirm !== null && !remove.isPending}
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
        <p className="text-sm">{confirm ? confirmText(confirm) : ""}</p>
        {confirm && dependents(confirm)}
      </Dialog>
      <Dialog
        open={askDisable !== null && !disable.isPending}
        title={t("installed.disableTitle", { name: askDisable ? titleOf(askDisable) : "" })}
        onClose={() => {
          setAskDisable(null);
        }}
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                setAskDisable(null);
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              onClick={() => {
                if (askDisable) disable.mutate(askDisable.id);
              }}
            >
              {t("installed.disable")}
            </Button>
          </>
        }
      >
        <p className="text-sm">{t("installed.disableText")}</p>
        {askDisable && dependents(askDisable)}
      </Dialog>
      <Dialog
        open={askForget !== null}
        title={t("installed.forgetTitle", { name: askForget ? titleOf(askForget) : "" })}
        onClose={() => {
          setAskForget(null);
        }}
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                setAskForget(null);
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant="destructive"
              disabled={forget.isPending}
              onClick={() => {
                if (askForget) forget.mutate(askForget.id);
              }}
            >
              {t("installed.forget")}
            </Button>
          </>
        }
      >
        <p className="text-sm">{t("installed.forgetText")}</p>
      </Dialog>
    </>
  );
}
