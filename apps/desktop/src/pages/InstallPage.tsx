import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FileArchive, FileJson, FileText } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { AnalysisStrip } from "@/components/AnalysisStrip";
import { DroppedDeps } from "@/components/DroppedDeps";
import { Dropzone } from "@/components/Dropzone";
import { LargeModDialog } from "@/components/LargeModDialog";
import { ManifestRow } from "@/components/Manifest";
import { ModThumb } from "@/components/ModThumb";
import { PackPanel } from "@/components/PackPanel";
import { PageHeader } from "@/components/PageHeader";
import { Renamed } from "@/components/Renamed";
import { ReplaceConflicts } from "@/components/ReplaceConflicts";
import { ScriptNeeds } from "@/components/ScriptNeeds";
import { Shutter } from "@/components/Shutter";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { ActionMenu } from "@/components/ui/menu";
import { NoteBox } from "@/components/ui/note";
import {
  api,
  type BatchReport,
  compatPatchKey,
  type Conflict,
  type DepDone,
  inTauri,
  isOff,
  type LimitAdvice,
  type ItemProgress,
  type ModReport,
  type ModsInstallOutcome,
  type Precheck,
  QK,
} from "@/lib/api";
import { type DepPick, depsToInstall } from "@/lib/droppedDeps";
import { reportHtml, reportJson } from "@/lib/exportReport";
import { formatBytes } from "@/lib/format";
import { useMotionOff } from "@/lib/motion";
import {
  allResolved,
  conflictTotal,
  modBlocked,
  modWarnings,
  outfitCount,
  patchesNotChosen,
  vehicleModels,
} from "@/lib/report";
import { useErrorText } from "@/lib/useErrorText";
import { useNote } from "@/lib/useNote";
import { useInstallSession } from "@/store/installSession";
import { useToasts } from "@/store/toast";

/** An archive that could not be analysed keeps its own red-edged row. */
function FailedRow({ item }: { item: ItemProgress }) {
  const errorText = useErrorText();
  return (
    <div
      className="flex items-center gap-4 rounded-md border-l-2 border-destructive bg-card px-4 py-3"
      data-testid="failed-archive"
    >
      <FileArchive className="size-5 shrink-0 text-destructive" aria-hidden />
      <div className="min-w-0">
        <p className="truncate font-medium">{item.name}</p>
        <p className="text-sm text-destructive">
          {errorText({ code: item.code ?? "E_INSTALL", message: item.message ?? "" })}
        </p>
      </div>
    </div>
  );
}

/** "Dışa aktar": the report as JSON or as an HTML page, saved by the user. */
function ExportMenu({ report }: { report: BatchReport }) {
  const { t, i18n } = useTranslation();
  const note = useNote();
  const show = useToasts((s) => s.show);
  const save = (kind: "json" | "html") => {
    const now = new Date();
    const content =
      kind === "json" ? reportJson(report, now) : reportHtml(report, t, note, now, i18n.language);
    api
      .modsExportReport(kind, content)
      .then((name) => {
        if (name) show(t("export.saved", { name }));
      })
      .catch(() => {
        show(t("export.failed"));
      });
  };
  return (
    <ActionMenu
      label={t("export.menu")}
      items={[
        {
          label: t("export.html"),
          icon: <FileText aria-hidden />,
          onSelect: () => {
            save("html");
          },
        },
        {
          label: t("export.json"),
          icon: <FileJson aria-hidden />,
          onSelect: () => {
            save("json");
          },
        },
      ]}
    />
  );
}

/** Sticky summary over the manifest with the primary action. */
/**
 * Installable parts of the ticked mods, whatever their kind: the backend's
 * `installableParts` per mod (M5a). Without it (older reports), the sum of
 * the per-kind counts.
 */
function installableParts(report: BatchReport, picked: ModReport[], perMod: boolean) {
  if (perMod && picked.every((m) => m.installableParts !== undefined)) {
    return picked.reduce((n, m) => n + (m.installableParts ?? 0), 0);
  }
  const kinds = (m: {
    installable?: number;
    installableScripts?: number;
    installableMaps?: number;
    installableReplaces?: number;
  }) =>
    (m.installable ?? 0) +
    (m.installableScripts ?? 0) +
    (m.installableMaps ?? 0) +
    (m.installableReplaces ?? 0);
  return perMod ? picked.reduce((n, m) => n + kinds(m), 0) : kinds(report);
}

function SummaryBar({
  report,
  busy,
  onCancel,
  onInstall,
  chosen,
  packName,
  depCount,
}: {
  /** M7a: an open mod pack's name; the report belongs to it. */
  packName?: string | null;
  report: BatchReport;
  busy: boolean;
  onCancel: () => void;
  /** `mods`: the ticked mods have something to install. */
  onInstall: (mods: boolean) => void;
  /** Ticked dependency downloads. */
  depCount: number;
  /** Mod ids the user ticked (M3.5). */
  chosen: Set<string>;
}) {
  const { t } = useTranslation();
  const picked = report.mods.filter((m) => chosen.has(m.analysis.modId));
  const warnings = picked.reduce((n, m) => n + modWarnings(m, report.conflicts), 0);
  // Per-mod counts when the backend gives them, else the batch totals.
  const perMod = report.mods.every((m) => m.installable !== undefined);
  const cars = perMod ? picked.reduce((n, m) => n + (m.installable ?? 0), 0) : report.installable;
  const scripts = perMod
    ? picked.reduce((n, m) => n + (m.installableScripts ?? 0), 0)
    : report.installableScripts;
  const mapsAll = perMod
    ? picked.reduce((n, m) => n + (m.installableMaps ?? 0), 0)
    : (report.installableMaps ?? 0);
  const replaces = perMod
    ? picked.reduce((n, m) => n + (m.installableReplaces ?? 0), 0)
    : (report.installableReplaces ?? 0);
  // Every installable part, whatever its kind (one count from the backend).
  const parts = installableParts(report, picked, perMod);
  const presets = picked.reduce(
    (n, m) =>
      n + m.analysis.claims.filter((c) => c.detail.type === "reShade" && c.blocker === null).length,
    0,
  );
  const oivs = picked.reduce(
    (n, m) =>
      n + m.analysis.claims.filter((c) => c.detail.type === "oiv" && c.blocker === null).length,
    0,
  );
  // A105: add-on peds are map-shaped packs in the backend count.
  const pedClaims = picked.flatMap((m) =>
    m.analysis.claims.filter((c) => c.kind === "pedAddon" && c.blocker === null),
  );
  const peds = pedClaims.filter((c) => c.question === null && !isOff(c)).length;
  // Outfits that wait for the female / male answer: counted, not installable yet.
  const pedsPending = pedClaims.filter((c) => c.question !== null && !isOff(c)).length;
  // M6: add-on weapon packs too.
  const weapons = picked.reduce(
    (n, m) =>
      n +
      m.analysis.claims.filter(
        (c) => c.kind === "weaponAddon" && c.blocker === null && c.question === null,
      ).length,
    0,
  );
  // A115: add-on sound packs, map-shaped in the backend count too.
  const sounds = picked.reduce(
    (n, m) =>
      n +
      m.analysis.claims.filter(
        (c) => c.kind === "soundAddon" && c.blocker === null && c.question === null,
      ).length,
    0,
  );
  // A114: saved Menyoo outfits are a placement part in the backend count,
  // not a map (owner, Lara).
  const outfitClaims = picked.flatMap((m) =>
    m.analysis.claims.filter((c) => outfitCount(c) > 0 && c.blocker === null && !isOff(c)),
  );
  const outfits = outfitClaims.reduce((n, c) => n + outfitCount(c), 0);
  const maps = mapsAll - peds - weapons - sounds - outfitClaims.length;
  const others =
    outfits + scripts + maps + peds + pedsPending + weapons + sounds + replaces + presets + oivs;
  const files = report.mapped;
  // A mod whose part waits for an answer is not "nothing" (owner, A144).
  const waiting = picked.filter((m) =>
    m.analysis.claims.some((c) => c.question !== null && c.blocker === null),
  ).length;
  return (
    <div
      className="sticky top-0 z-10 -mx-1 flex items-center justify-between gap-4 rounded-md bg-background/90 px-1 py-3 backdrop-blur"
      data-testid="summary-bar"
    >
      <p className="text-sm">
        {packName && (
          <span className="font-medium" data-testid="summary-pack">
            {t("pack.summary", { name: packName, count: picked.length })}
            {" · "}
          </span>
        )}
        <span className="font-medium">
          {[
            cars > 0 ? t("summary.cars", { count: cars }) : null,
            scripts > 0 ? t("summary.scripts", { count: scripts }) : null,
            maps > 0 ? t("summary.maps", { count: maps }) : null,
            peds + pedsPending > 0 ? t("summary.peds", { count: peds + pedsPending }) : null,
            pedsPending > 0 ? t("summary.choiceNeeded") : null,
            weapons > 0 ? t("summary.weapons", { count: weapons }) : null,
            sounds > 0 ? t("summary.sounds", { count: sounds }) : null,
            outfits > 0 ? t("summary.outfits", { count: outfits }) : null,
            replaces > 0 ? t("summary.replaces", { count: replaces }) : null,
            presets > 0 ? t("summary.presets", { count: presets }) : null,
            oivs > 0 ? t("summary.oiv", { count: oivs }) : null,
            // Nothing installable: say so, not "0 cars" (owner, Lara).
            waiting > 0 ? t("summary.waitingChoice", { count: waiting }) : null,
            depCount > 0 ? t("summary.deps", { count: depCount }) : null,
            cars + others + files + waiting + depCount === 0 ? t("summary.nothing") : null,
          ]
            .filter((p): p is string => p !== null)
            .join(" · ")}
        </span>
        <span className="text-muted-foreground">
          {" · "}
          {t("summary.conflicts", { count: conflictTotal(report) })}
          {report.conflicts.length > 0 &&
            allResolved(report.conflicts) &&
            ` · ${t("summary.allResolved")}`}
          {" · "}
        </span>
        <span className={warnings > 0 ? "text-warning" : "text-muted-foreground"}>
          {t("summary.warnings", { count: warnings })}
        </span>
        {files > 0 && (
          <span className="text-muted-foreground">
            {" · "}
            {t("summary.mapped", { count: files })}
          </span>
        )}
        {report.installBytes !== undefined && (
          <span className="block text-xs text-muted-foreground" data-testid="install-total">
            {t("summary.total", {
              size: formatBytes(picked.reduce((n, m) => n + (m.installBytes ?? 0), 0)),
            })}
            {report.freeBytes != null &&
              ` · ${t("summary.free", { size: formatBytes(report.freeBytes) })}`}
          </span>
        )}
      </p>
      <div className="flex items-center gap-2">
        <ExportMenu report={report} />
        <Button variant="ghost" disabled={busy} onClick={onCancel}>
          {t("common.cancel")}
        </Button>
        <Button
          disabled={busy || (parts === 0 && files === 0 && depCount === 0)}
          onClick={() => {
            onInstall(parts > 0 || files > 0);
          }}
        >
          {parts === 0 && files === 0 && depCount > 0
            ? t("install.installDeps", { count: depCount })
            : cars > 0 && cars === parts
              ? t("install.installCars", { count: cars })
              : peds > 0 && peds === parts
                ? t("install.installPeds", { count: peds })
                : parts === 0 && pedsPending > 0
                  ? t("install.choiceFirst")
                  : parts > 0
                    ? t("install.installParts", { count: parts })
                    : files > 0
                      ? t("install.installFiles", { count: files })
                      : t("install.nothing")}
        </Button>
      </div>
    </div>
  );
}

/** The limit advisor's verdict for installed + planned cars (A24). */
function LimitNotes({
  advice,
  managed,
  gameconfigComing,
}: {
  advice: LimitAdvice;
  managed: boolean;
  /** The gameconfig package is in the same drop and ticked. */
  gameconfigComing: boolean;
}) {
  const { t } = useTranslation();
  const params = {
    current: advice.chandlingobject ?? "—",
    needed: advice.chandlingobjectNeeded ?? "—",
    items: advice.handlingInstalled + advice.handlingNew,
    estimate: advice.archivesEstimate ?? 0,
    limit: advice.archiveLimit ?? 0,
  };
  const h = advice.handlingStatus;
  const a = advice.archiveStatus;
  return (
    <div className="mb-3 space-y-2" data-testid="limit-notes">
      {!managed && h !== "ok" && !(h === "noGameconfig" && gameconfigComing) && (
        <NoteBox
          level={h === "raiseNeeded" || h === "noGameconfig" ? "warning" : "info"}
          action={
            h === "noGameconfig" && (
              <Button
                size="sm"
                variant="secondary"
                onClick={() => {
                  void api.depsOpenPage("gameconfig-lml").catch(() => undefined);
                }}
              >
                {t("deps.actions.openPage")}
              </Button>
            )
          }
        >
          {t(`limits.handling.${h}`, params)}
        </NoteBox>
      )}
      {(a === "near" || a === "over") && (
        <NoteBox level="warning">{t(`limits.archives.${a}`, params)}</NoteBox>
      )}
    </div>
  );
}

/** After the shutter opens: the new cars switch their headlights on, one by one. */
function InstalledCards({
  mods,
  conflicts,
  outcome,
  pack,
}: {
  mods: ModReport[];
  conflicts: Conflict[];
  outcome: ModsInstallOutcome;
  pack?: { name: string; installed: number; total: number } | undefined;
}) {
  const { t } = useTranslation();
  const note = useNote();
  const off = useMotionOff();
  const shown = mods.filter((m) => !modBlocked(m));
  // A part left out on purpose says why (T1: it looked like an error).
  const leftOutClaim = (s: string) => {
    for (const m of mods) {
      for (const c of m.analysis.claims) {
        if (
          `${m.analysis.modName}: ${c.title}` === s &&
          (c.blocker !== null || c.question !== null)
        )
          return c;
      }
    }
    return null;
  };
  const leftOutWhy = (s: string) => {
    const c = leftOutClaim(s);
    if (c?.blocker) return note("blocker", c.blocker);
    // An unanswered question: listed in the Garage's details (owner, 2026-12-19).
    return c?.question ? note("blocker", { code: "part_unanswered", args: [] }) : null;
  };
  // A package's own ReShade build is the package's choice box, not a part
  // left out: it is never listed here (owner, T3+T4).
  // An outfit the user unticked is a choice, not an error: not listed here
  // (owner, M6); the Garage's details name it.
  const unticked = (s: string) =>
    mods.some((m) =>
      m.analysis.claims.some(
        (c) => `${m.analysis.modName}: ${c.title}` === s && c.kind === "pedAddon" && isOff(c),
      ),
    );
  const skipped = outcome.skipped.filter(
    (s) => leftOutClaim(s)?.blocker?.code !== "oiv_reshade_build" && !unticked(s),
  );
  // M6a: the optional add-ons installed with an OIV package.
  const addons = shown.flatMap((m) =>
    m.analysis.claims.flatMap((c) =>
      c.detail.type === "oiv" && c.blocker === null
        ? (c.detail.addons ?? []).filter((a) => a.selected).map((a) => a.title)
        : [],
    ),
  );
  // A127: an ELS car's light settings are not a script; the car counts.
  const isEls = (c: ModReport["analysis"]["claims"][number]) =>
    c.evidence.some((n) => n.code === "els_vcf");
  const isScript = (m: ModReport) =>
    m.analysis.claims.some((c) => c.detail.type === "script" && c.blocker === null && !isEls(c));
  const isMap = (m: ModReport) =>
    m.analysis.claims.some(
      (c) => (c.detail.type === "map" || c.detail.type === "placement") && c.blocker === null,
    );
  const isCar = (m: ModReport) =>
    m.analysis.claims.some((c) => c.detail.type === "vehicle" && c.blocker === null);
  const isReplace = (m: ModReport) =>
    m.analysis.claims.some((c) => c.detail.type === "replace" && c.blocker === null);
  const isPreset = (m: ModReport) =>
    m.analysis.claims.some((c) => c.detail.type === "reShade" && c.blocker === null);
  // M6a: OIV install packages (NVE) are counted as packages, never cars.
  const isOiv = (m: ModReport) =>
    m.analysis.claims.some((c) => c.detail.type === "oiv" && c.blocker === null);
  const maps = shown.filter(isMap).length;
  const scripts = shown.filter((m) => !isMap(m) && isScript(m)).length;
  // M5a: replace-only mods are not cars (no pack, no plate to spawn).
  const replaces = shown.filter(
    (m) => !isMap(m) && !isScript(m) && !isCar(m) && isReplace(m),
  ).length;
  // M5c: preset-only mods are not cars either.
  const presets = shown.filter(
    (m) => !isMap(m) && !isScript(m) && !isCar(m) && !isReplace(m) && isPreset(m),
  ).length;
  const oivMods = shown.filter(isOiv);
  const cars = shown.length - scripts - maps - replaces - presets - oivMods.length;
  // Parts, like the report: a map mod's collision replacements count too
  // (owner, M5d loose Pink Cage test).
  const countParts = (pred: (c: ModReport["analysis"]["claims"][number]) => boolean) =>
    shown.reduce(
      (n, m) => n + m.analysis.claims.filter((c) => c.blocker === null && pred(c)).length,
      0,
    );
  const mapParts = countParts(
    (c) =>
      (c.detail.type === "map" || c.detail.type === "placement") &&
      c.kind !== "pedAddon" &&
      c.kind !== "weaponAddon" &&
      c.kind !== "soundAddon" &&
      outfitCount(c) === 0,
  );
  const outfits = shown.reduce(
    (n, m) =>
      n +
      m.analysis.claims
        .filter((c) => c.blocker === null && !isOff(c))
        .reduce((k, c) => k + outfitCount(c), 0),
    0,
  );
  const weaponParts = countParts((c) => c.kind === "weaponAddon");
  const soundParts = countParts((c) => c.kind === "soundAddon");
  const pedParts = countParts((c) => c.kind === "pedAddon" && !isOff(c));
  const replaceParts = countParts((c) => c.detail.type === "replace");
  const oivParts = countParts((c) => c.detail.type === "oiv");
  const elsCars = shown.reduce(
    (n, m) =>
      n +
      m.analysis.claims
        .filter((c) => c.blocker === null && isEls(c))
        .reduce((k, c) => k + c.files.length, 0),
    0,
  );
  const parts = [
    cars === 0
      ? null
      : scripts === 0
        ? t("install.doneTitle", { count: cars, packs: outcome.packs.length })
        : t("install.doneMixed", { cars, packs: outcome.packs.length, scripts }),
    cars === 0 && scripts > 0 ? t("install.doneScripts", { count: scripts }) : null,
    mapParts > 0 ? t("install.doneMaps", { count: mapParts }) : null,
    pedParts > 0 ? t("install.donePeds", { count: pedParts }) : null,
    weaponParts > 0 ? t("install.doneWeapons", { count: weaponParts }) : null,
    soundParts > 0 ? t("install.doneSounds", { count: soundParts }) : null,
    outfits > 0 ? t("install.doneOutfits", { count: outfits }) : null,
    replaceParts > 0 ? t("install.doneReplaces", { count: replaceParts }) : null,
    presets > 0 ? t("install.donePresets", { count: presets }) : null,
    oivParts > 0 ? t("install.doneOiv", { count: oivParts }) : null,
    addons.length > 0 ? t("install.doneAddons", { count: addons.length }) : null,
    elsCars > 0 ? t("install.doneEls", { count: elsCars }) : null,
  ].filter((p): p is string => p !== null);
  // Several kinds: the number of mods first (owner, M5d app test), then each
  // kind in short.
  const kinds = [
    cars > 0 ? t("install.doneShort.cars", { count: cars, packs: outcome.packs.length }) : null,
    scripts > 0 ? t("install.doneShort.scripts", { count: scripts }) : null,
    mapParts > 0 ? t("install.doneShort.maps", { count: mapParts }) : null,
    pedParts > 0 ? t("install.doneShort.peds", { count: pedParts }) : null,
    weaponParts > 0 ? t("install.doneShort.weapons", { count: weaponParts }) : null,
    soundParts > 0 ? t("install.doneShort.sounds", { count: soundParts }) : null,
    outfits > 0 ? t("install.doneShort.outfits", { count: outfits }) : null,
    replaceParts > 0 ? t("install.doneShort.replaces", { count: replaceParts }) : null,
    presets > 0 ? t("install.doneShort.presets", { count: presets }) : null,
    oivParts > 0 ? t("install.doneShort.oiv", { count: oivParts }) : null,
    addons.length > 0 ? t("install.doneShort.addons", { count: addons.length }) : null,
  ].filter((p): p is string => p !== null);
  const title = pack
    ? t("pack.doneTitle", { name: pack.name, installed: pack.installed, total: pack.total })
    : kinds.length > 1
      ? t("install.doneMods", { count: shown.length, kinds: kinds.join(", ") })
      : parts.join(" · ");
  return (
    <section className="mt-4 space-y-4" data-testid="install-done">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <p className="font-display text-lg text-success">{title}</p>
        <Button asChild variant="secondary" size="sm">
          <Link to="/installed">{t("install.toInstalled")}</Link>
        </Button>
      </div>
      {cars > 0 && <p className="text-sm text-muted-foreground">{t("install.testHint")}</p>}
      {scripts > 0 && (
        <p className="text-sm text-muted-foreground">{t("install.testHintScripts")}</p>
      )}
      {presets > 0 && kinds.length > 1 && (
        <p className="text-sm text-muted-foreground">{t("install.testHintPresets")}</p>
      )}
      {outcome.msaaWas && (
        <p className="text-sm text-muted-foreground" data-testid="msaa-was">
          {t("install.msaaWas", { was: outcome.msaaWas.replace(",", " / ") })}
        </p>
      )}
      {shown.some((m) =>
        m.analysis.claims.some((c) =>
          c.infos.some((n) => n.code === "oiv_heavy_graphics_upscaler"),
        ),
      ) && (
        <p className="text-sm text-muted-foreground" data-testid="upscaler-tip">
          {t("install.upscalerTip")}
        </p>
      )}
      {(outcome.restored ?? []).length > 0 && (
        <p className="text-sm text-muted-foreground" data-testid="restored">
          {t("install.restored", { files: (outcome.restored ?? []).join(", ") })}
        </p>
      )}
      {outcome.kept.map((k) => (
        <p key={k} className="text-sm text-muted-foreground" data-testid="kept">
          {t("install.kept", { name: k.replace(/\.(asi|dll)$/i, "") })}
        </p>
      ))}
      {addons.length > 0 && (
        <p className="text-sm text-muted-foreground" data-testid="done-addons">
          {t("install.doneAddonList", { names: addons.join(", ") })}
        </p>
      )}
      {/* Parts left out on purpose (with a reason) are in the Garage's
          details only (owner, 2026-12-18); a part skipped without one is
          still named here. */}
      {skipped
        .filter((s) => leftOutWhy(s) === null)
        .map((s) => (
          <p key={s} className="text-sm text-warning">
            {t("install.skippedPart", { part: s })}
          </p>
        ))}
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-3">
        {shown.map((m, i) => {
          const models = vehicleModels(m, conflicts);
          const title = m.displayName ?? m.cleanName;
          return (
            <motion.li
              key={m.analysis.modId}
              className="relative overflow-hidden rounded-lg bg-card"
              initial={off ? false : { opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.25, delay: 0.3 + i * 0.06 }}
            >
              <ModThumb
                src={m.thumbnail}
                kind={
                  models.length > 0
                    ? "vehicle"
                    : m.analysis.claims.some((c) => c.kind === "pedAddon")
                      ? "ped"
                      : "other"
                }
                title={title}
                models={models.map((x) => x.name)}
                vehicleClass={models[0]?.vehicleClass}
              />
              <div className="px-3 py-2.5">
                <p className="font-car truncate">{title}</p>
                <Renamed pairs={models} />
              </div>
              {!off && (
                // headlight beam sweeping over the new card
                <motion.span
                  aria-hidden
                  className="pointer-events-none absolute inset-0 bg-gradient-to-l from-white/45 via-white/10 to-transparent"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: [0, 1, 0] }}
                  transition={{ duration: 0.35, delay: 0.35 + i * 0.06 }}
                />
              )}
            </motion.li>
          );
        })}
      </ul>
    </section>
  );
}

export function InstallPage() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  // The batch's state lives in a store, not in the page: an analysis or
  // install that ends while another page is shown is not lost (T1).
  const session = useInstallSession();
  const { report, done, items, runs, elapsed, pending, picks, installProgress } = session;
  const put = session.put;
  const setReport = (v: Parameters<typeof put<"report">>[1]) => {
    put("report", v);
  };
  const setPending = (v: string[]) => {
    put("pending", v);
  };
  const setPicks = (v: Parameters<typeof put<"picks">>[1]) => {
    put("picks", v);
  };
  const [dragging, setDragging] = useState(false);
  const [drops, setDrops] = useState(0);
  const chosen = new Set(
    (report?.mods ?? [])
      // An archive already installed starts unticked (owner, M6).
      .filter(
        (m) =>
          picks[m.analysis.modId] ?? (m.installedAs ? false : (m.compat?.defaultInstall ?? true)),
      )
      .map((m) => m.analysis.modId),
  );

  // The analysed batch lives in the backend too: after a restart, offer the
  // last analysis again.
  useEffect(() => {
    const run = { gone: false };
    const st = useInstallSession.getState();
    if (st.analyzing || st.installing) return;
    Promise.resolve()
      .then(() => api.modsCurrent())
      .then((current) => {
        if (run.gone) return [];
        if (current) {
          useInstallSession.getState().put("report", (r) => r ?? current);
          return [];
        }
        return api.modsPending();
      })
      .then((left) => {
        if (!run.gone && left.length > 0) useInstallSession.getState().put("pending", left);
      })
      .catch(() => undefined);
    return () => {
      run.gone = true;
    };
  }, []);

  const analyze = useMutation({
    mutationFn: (a: { paths: string[]; confirmed?: string[] }) =>
      api.modsAnalyze(a.paths, a.confirmed ?? []),
    // These callbacks run even when the page is gone: they write the store.
    onMutate: () => {
      const st = useInstallSession.getState();
      useInstallSession.setState({
        done: null,
        report: null,
        items: [],
        depPicks: {},
        elapsed: null,
        runs: st.runs + 1,
        startedAt: Date.now(),
        analyzing: true,
        analyzeError: null,
        // A new drop starts clean: the last install's error belongs to it.
        installError: null,
      });
    },
    onSuccess: (r) => {
      useInstallSession.setState({ report: r });
    },
    onError: (e) => {
      useInstallSession.setState({ analyzeError: e });
    },
    onSettled: () => {
      const st = useInstallSession.getState();
      useInstallSession.setState({ analyzing: false, elapsed: Date.now() - st.startedAt });
    },
  });
  const install = useMutation({
    // Ticked mods that are already installed are installed again.
    // Dependencies of the drop go first (LML before the mods it loads).
    mutationFn: async ({ exclude, mods }: { exclude: string[]; mods: boolean }) => {
      const st = useInstallSession.getState();
      const picks = depsToInstall(st.report, st.depPicks);
      let deps: DepDone[] = [];
      if (picks.length > 0) {
        deps = await api.depsInstallDropped(picks);
        const ids = deps.map((d) => d.id);
        // If the mods fail now, the report no longer offers these.
        put("report", (r) =>
          r
            ? {
                ...r,
                deps: (r.deps ?? []).filter((d) => !ids.includes(d.depId)),
                lmlMissing: r.lmlMissing === true && !ids.includes("lml"),
              }
            : r,
        );
      }
      if (!mods) return { outcome: null, deps };
      const again = (useInstallSession.getState().report?.mods ?? [])
        .filter((m) => m.installedAs && !exclude.includes(m.analysis.modId))
        .map((m) => m.analysis.modId);
      const outcome = await (again.length > 0
        ? api.modsInstall(exclude, again)
        : api.modsInstall(exclude));
      return { outcome, deps };
    },
    onMutate: () => {
      useInstallSession.setState({ installProgress: null, installing: true, installError: null });
    },
    onSuccess: ({ outcome, deps }, { exclude: left, mods }) => {
      // Only what was installed: unticked mods stay out of the result (M3.5).
      const st = useInstallSession.getState();
      const exclude = mods ? left : (st.report?.mods ?? []).map((m) => m.analysis.modId);
      // M7a: installed pack mods show as installed in the pack list.
      const doneIds = new Set(
        (st.report?.mods ?? [])
          .filter((m) => !exclude.includes(m.analysis.modId))
          .map((m) => m.analysis.modId.toLowerCase()),
      );
      const pack = st.pack && {
        ...st.pack,
        mods: st.pack.mods.map((m) => (doneIds.has(m.id) ? { ...m, installed: true } : m)),
      };
      // The pack's own result; its panel closes (owner, M7a test).
      useInstallSession.setState({
        pack: null,
        packPaths: [],
        done: {
          outcome,
          deps,
          mods: (st.report?.mods ?? []).filter((m) => !exclude.includes(m.analysis.modId)),
          conflicts: st.report?.conflicts ?? [],
          ...(pack
            ? {
                pack: {
                  name: pack.name,
                  installed: pack.mods.filter((m) => m.installed).length,
                  total: pack.mods.length,
                },
              }
            : {}),
        },
        report: null,
        items: [],
      });
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
    onError: (e) => {
      useInstallSession.setState({ installError: e });
    },
    onSettled: () => {
      for (const key of [QK.deps, QK.doctor, QK.firstRun])
        void qc.invalidateQueries({ queryKey: key });
      useInstallSession.setState({ installing: false });
    },
  });
  // Sizes first (A44): mods above 2 GB are only unpacked after a yes.
  const [large, setLarge] = useState<{ paths: string[]; check: Precheck } | null>(null);
  const precheck = useMutation({
    mutationFn: (paths: string[]) => api.modsPrecheck(paths),
    // A new batch: the last finish screen goes at once.
    onMutate: () => {
      useInstallSession.setState({ done: null });
    },
    onSuccess: (check, paths) => {
      if (check.items.some((i) => i.needsConfirm) || !check.enoughSpace) {
        setLarge({ paths, check });
      } else {
        analyze.mutate({ paths });
      }
    },
    // The backend checks again during the analysis; nothing is lost.
    onError: (_e, paths) => {
      analyze.mutate({ paths });
    },
  });
  // M7a: a dropped `.gfpack` opens the pack; with a pack open, every drop
  // is analysed together with the archives dropped for it before.
  const openPack = useMutation({
    mutationFn: (path: string) => api.packOpen(path),
    onSuccess: (p) => {
      useInstallSession.setState({ pack: p, packPaths: [] });
    },
  });
  const start = (all: string[]) => {
    const packs = all.filter((p) => p.toLowerCase().endsWith(".gfpack"));
    const first = packs[0];
    if (first) openPack.mutate(first);
    let paths = all.filter((p) => !p.toLowerCase().endsWith(".gfpack"));
    if (paths.length === 0) return;
    const st = useInstallSession.getState();
    if (st.pack && !first) {
      paths = [...st.packPaths, ...paths.filter((p) => !st.packPaths.includes(p))];
      useInstallSession.setState({ packPaths: paths });
    }
    // A new analysis replaces the one left from an earlier run: its offer
    // must not come back once this batch is installed (owner, Mai test).
    setPending([]);
    precheck.mutate(paths);
  };
  const pick = useMutation({
    mutationFn: (folder: boolean) => (folder ? api.modsPickFolder() : api.modsPickFiles()),
    onSuccess: (paths) => {
      if (paths.length > 0) start(paths);
    },
  });
  const pickPack = useMutation({
    mutationFn: () => api.packPick(),
    onSuccess: (path) => {
      if (path) start([path]);
    },
  });
  const cancel = useMutation({ mutationFn: () => api.modsCancel() });
  const map = useMutation({
    mutationFn: (a: { modId: string; rel: string; target: string }) =>
      api.modsMapFile(a.modId, a.rel, a.target),
    onSuccess: (r) => {
      setReport((old) => (old ? { ...r, failures: old.failures } : r));
    },
  });
  const choose = useMutation({
    mutationFn: (a: { modId: string; kind: string; value: string; choice: string }) =>
      api.modsChooseConflict(a.modId, a.kind, a.value, a.choice),
    onSuccess: (r) => {
      setReport((old) => (old ? { ...r, failures: old.failures } : r));
    },
  });
  const [patchAsk, setPatchAsk] = useState<{ ids: string[]; mods: ModReport[] } | null>(null);
  const answer = useMutation({
    mutationFn: (a: { modId: string; key: string; value: string }) =>
      api.modsAnswer(a.modId, a.key, a.value),
    onSuccess: (r) => {
      setReport((old) => (old ? { ...r, failures: old.failures } : r));
    },
  });

  const depPicks = depsToInstall(report, session.depPicks);
  const depCount = depPicks.length;
  const failedItems = items.filter((it) => it.stage === "failed");
  const analyzing = session.analyzing;
  const installing = session.installing;
  const busy = analyzing || installing || pick.isPending || precheck.isPending || !!large;
  const busyRef = useRef(busy);
  const analyzeRef = useRef(start);
  useEffect(() => {
    busyRef.current = busy;
    analyzeRef.current = start;
  });

  // Files dropped on the window (Tauri gives real paths).
  useEffect(() => {
    if (!inTauri()) return;
    // The listener is registered asynchronously: if the page is gone (or
    // React re-runs the effect) before it is ready, remove it at once, or
    // every drop would start one analysis per leaked listener.
    let un: (() => void) | undefined;
    let gone = false;
    void import("@tauri-apps/api/webview").then(({ getCurrentWebview }) =>
      getCurrentWebview()
        .onDragDropEvent((ev) => {
          if (ev.payload.type === "over" || ev.payload.type === "enter") setDragging(true);
          else if (ev.payload.type === "leave") setDragging(false);
          else {
            setDragging(false);
            if (ev.payload.paths.length > 0 && !busyRef.current) {
              setDrops((n) => n + 1);
              analyzeRef.current(ev.payload.paths);
            }
          }
        })
        .then((f) => {
          if (gone) f();
          else un = f;
        }),
    );
    return () => {
      gone = true;
      un?.();
    };
  }, []);

  // A second analysis request while one runs is refused by the backend and
  // is not an error for the user.
  const analyzeError =
    (session.analyzeError as { code?: string } | null)?.code === "E_ANALYSIS_BUSY"
      ? null
      : (session.analyzeError as Error | null);
  const error =
    // A refused name is shown next to its input, not here.
    analyzeError ??
    (session.installError as Error | null) ??
    pick.error ??
    answer.error ??
    map.error;
  // Finished items are shown at once, before the whole batch is done.
  const early: ModReport[] = report
    ? []
    : items.flatMap((it) => (it.stage === "done" && it.report ? [it.report] : []));

  return (
    <>
      <PageHeader title={t("install.title")} description={t("install.description")} />
      <Dropzone
        dragging={dragging}
        busy={busy}
        drops={drops}
        onPickFiles={() => {
          pick.mutate(false);
        }}
        onPickFolder={() => {
          pick.mutate(true);
        }}
        onPickPack={() => {
          pickPack.mutate();
        }}
      />
      {openPack.error && <NoteBox level="blocker">{errorText(openPack.error)}</NoteBox>}
      {session.pack && (
        <PackPanel
          pack={session.pack}
          report={report}
          onClose={() => {
            useInstallSession.setState({ pack: null, packPaths: [] });
          }}
          onUntick={(id) => {
            setPicks((p) => ({ ...p, [id]: false }));
          }}
        />
      )}

      {pending.length > 0 && !report && !analyzing && (
        <NoteBox
          level="info"
          action={
            <span className="flex gap-2">
              <Button
                size="sm"
                variant="secondary"
                onClick={() => {
                  const paths = pending;
                  setPending([]);
                  start(paths);
                }}
              >
                {t("install.pendingResume")}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  setPending([]);
                  void api.modsDiscard().catch(() => undefined);
                }}
              >
                {t("common.cancel")}
              </Button>
            </span>
          }
        >
          <span data-testid="pending-analysis">
            {t("install.pending", { count: pending.length })}
          </span>
        </NoteBox>
      )}

      {items.length > 0 && (
        <AnalysisStrip
          key={runs}
          items={items}
          running={analyzing}
          elapsedMs={elapsed}
          cancelling={cancel.isPending}
          onCancel={() => {
            cancel.mutate();
          }}
        />
      )}

      {failedItems.length > 0 && (
        <div className="mt-4 space-y-2">
          {failedItems.map((it) => (
            <FailedRow key={it.index} item={it} />
          ))}
        </div>
      )}

      {error && (
        <p role="alert" className="mt-3 text-sm text-destructive">
          {errorText(error)}
        </p>
      )}

      {done && (
        <>
          {(done.deps ?? []).length > 0 && (
            <p className="mt-4 text-success" data-testid="deps-done">
              {t("install.deps.done", {
                names: (done.deps ?? []).map((d) => d.name).join(", "),
              })}
            </p>
          )}
          {done.outcome && (
            <InstalledCards
              mods={done.mods}
              conflicts={done.conflicts}
              outcome={done.outcome}
              pack={done.pack}
            />
          )}
        </>
      )}

      {early.length > 0 && (
        <ul className="mt-4 space-y-2">
          {early.map((m, i) => (
            <ManifestRow key={m.analysis.modId} mod={m} conflicts={[]} index={i} />
          ))}
        </ul>
      )}

      {report && (
        <div className="relative mt-4">
          <SummaryBar
            packName={session.pack?.name ?? null}
            report={report}
            chosen={chosen}
            depCount={depCount}
            busy={busy}
            onCancel={() => {
              setReport(null);
              put("items", []);
              void api.modsDiscard().catch(() => undefined);
            }}
            onInstall={(mods) => {
              // The mods left out (not ticked).
              const ids = report.mods.map((m) => m.analysis.modId).filter((id) => !chosen.has(id));
              // A patch offered and not chosen: ask once, plainly.
              const unpatched = report.mods.filter(
                (m) =>
                  chosen.has(m.analysis.modId) && patchesNotChosen(m.analysis.claims).length > 0,
              );
              if (mods && unpatched.length > 0) setPatchAsk({ ids, mods: unpatched });
              else install.mutate({ exclude: ids, mods });
            }}
          />
          <DroppedDeps
            report={report}
            picks={session.depPicks}
            busy={busy}
            onPick={(id, pick: DepPick) => {
              put("depPicks", (p) => ({ ...p, [id]: pick }));
            }}
          />
          {report.limits && report.mods.length > 0 && (
            <LimitNotes
              advice={report.limits}
              managed={report.limitsManaged}
              gameconfigComing={depPicks.some((d) => d.id === "gameconfig-lml")}
            />
          )}
          <ScriptNeeds needs={report.scriptNeeds} />
          <ReplaceConflicts
            conflicts={report.replaceConflicts ?? []}
            busy={answer.isPending}
            onChoose={(c, value) => {
              void (async () => {
                for (const p of c.newParts) {
                  await answer.mutateAsync({ modId: p.modId, key: c.answerKey, value });
                }
              })().catch(() => undefined);
            }}
          />
          {session.pack && (
            <p className="text-sm font-medium text-primary" data-testid="pack-part-of">
              {t("pack.partOf", { name: session.pack.name })}
            </p>
          )}
          <ul
            className={session.pack ? "space-y-2 border-l-2 border-primary/40 pl-3" : "space-y-2"}
          >
            {report.mods.map((m, i) => (
              <ManifestRow
                key={m.analysis.modId}
                mod={m}
                conflicts={report.conflicts}
                replaceConflicts={report.replaceConflicts ?? []}
                index={i}
                busy={answer.isPending || choose.isPending || map.isPending}
                onMap={(rel, target) => {
                  map.mutate({ modId: m.analysis.modId, rel, target });
                }}
                onAnswer={(key, value) => {
                  answer.mutate({ modId: m.analysis.modId, key, value });
                }}
                onChoose={(kind, value, choice) =>
                  choose.mutateAsync({ modId: m.analysis.modId, kind, value, choice })
                }
                selected={chosen.has(m.analysis.modId)}
                onSelect={(on) => {
                  setPicks((p) => ({ ...p, [m.analysis.modId]: on }));
                }}
              />
            ))}
          </ul>
          <AnimatePresence>{installing && <Shutter progress={installProgress} />}</AnimatePresence>
        </div>
      )}

      <Dialog
        open={patchAsk !== null}
        title={t("install.patchAsk.title")}
        onClose={() => {
          setPatchAsk(null);
        }}
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                const ids = patchAsk?.ids ?? [];
                setPatchAsk(null);
                install.mutate({ exclude: ids, mods: true });
              }}
            >
              {t("install.patchAsk.without")}
            </Button>
            <Button
              onClick={() => {
                const ask = patchAsk;
                setPatchAsk(null);
                if (!ask) return;
                void (async () => {
                  for (const m of ask.mods) {
                    for (const p of patchesNotChosen(m.analysis.claims)) {
                      await answer.mutateAsync({
                        modId: m.analysis.modId,
                        key: compatPatchKey(p.target),
                        value: "yes",
                      });
                    }
                  }
                  install.mutate({ exclude: ask.ids, mods: true });
                })().catch(() => undefined);
              }}
            >
              {t("install.patchAsk.apply")}
            </Button>
          </>
        }
      >
        <div className="space-y-2" data-testid="patch-ask">
          <p>{t("install.patchAsk.text")}</p>
          <ul className="list-disc pl-5 font-mono text-sm">
            {patchAsk?.mods.flatMap((m) =>
              patchesNotChosen(m.analysis.claims).map((p) => <li key={p.target}>{p.file}</li>),
            )}
          </ul>
        </div>
      </Dialog>
      <LargeModDialog
        check={large?.check ?? null}
        onClose={() => {
          setLarge(null);
        }}
        onConfirm={(confirmed) => {
          const paths = large?.paths ?? [];
          setLarge(null);
          analyze.mutate({ paths, confirmed });
        }}
      />
    </>
  );
}
