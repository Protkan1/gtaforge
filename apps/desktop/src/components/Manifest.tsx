import { ChevronDown, CircleAlert, CircleCheck, CircleHelp, Loader2, OctagonX } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ModThumb } from "@/components/ModThumb";
import { Renamed } from "@/components/Renamed";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { NoteBox } from "@/components/ui/note";
import { Plate } from "@/components/Plate";
import {
  compatPatchKey,
  isOff,
  oivMoviesKey,
  oivShadersKey,
  pedAltKey,
  pedPartKey,
  type PedPart,
  pedGenderKey,
  pedKey,
  pedOffKey,
  oivAddonKey,
  oivMsaaKey,
  oivPresetKey,
  oivReShadeBuildKey,
  type Claim,
  type Question,
  type Compat,
  type Conflict,
  type ModReport,
  type ReplaceConflict,
} from "@/lib/api";
import { OivAddons } from "@/components/OivAddons";
import { confidenceOf, type ConfidenceLevel } from "@/lib/confidence";
import {
  claimKindKey,
  soundNames,
  conflictsFor,
  modBlocked,
  modWarnings,
  replaceConflictsFor,
  vehicleModels,
} from "@/lib/report";
import { useErrorText } from "@/lib/useErrorText";
import { useNote } from "@/lib/useNote";
import { formatBytes } from "@/lib/format";
import { coordsText } from "@/lib/garage";
import { cn } from "@/lib/utils";

const LEVEL_STYLE: Record<ConfidenceLevel, string> = {
  high: "text-success",
  medium: "text-warning",
  low: "text-destructive",
};
const LEVEL_ICON = { high: CircleCheck, medium: CircleHelp, low: OctagonX } as const;

/** "Add-on araç olarak tanındı" etc.; the score itself only on hover. */
/** "… olarak tanındı" for every part of the mod (script + map pack, …);
 * the level is the weakest part's. */
/** Note codes of mod kinds that are known but not supported yet. */
const UNSUPPORTED_KINDS = new Set([
  "sound_unsupported",
  "sound_encrypted",
  "oiv_package_unsupported",
]);

/** The parts the header names: those that install. Parts left out on
 * purpose (blocked) are listed with their reason below, not here (T1). */
function headerClaims(claims: Claim[]): Claim[] {
  const open = claims.filter((c) => c.blocker === null);
  return open.length > 0 ? open : claims;
}

function ConfidenceLabel({ claims }: { claims: Claim[] }) {
  const { t } = useTranslation();
  const weakest = claims.reduce((a, b) => (b.score < a.score ? b : a));
  const level = confidenceOf(weakest.score);
  const kind = [...new Set(claims.map((c) => t(`report.kind.${claimKindKey(c)}`)))].join(" + ");
  const claim = weakest;
  const Icon = LEVEL_ICON[level];
  // A115: an engine sound says what it is and its sound name.
  const sounds = claims.flatMap(soundNames);
  const label =
    level === "high" && sounds.length > 0 && claims.every((c) => soundNames(c).length > 0)
      ? t("report.engineSound", { names: sounds.join(", ") })
      : t(`report.confidence.${level}`, { kind });
  return (
    <span
      className={cn("inline-flex items-center gap-1.5 text-sm", LEVEL_STYLE[level])}
      title={t("report.scoreHint", { score: claim.score })}
      data-testid="confidence"
      data-level={level}
    >
      <Icon className="size-4" aria-hidden />
      {label}
    </span>
  );
}

export type ChooseFn = (kind: string, value: string, choice: string) => Promise<unknown>;
export type MapFn = (rel: string, target: string) => void;

const MAP_TARGETS = ["skip", "root", "scripts"] as const;

/** Unrecognised files by folder, folders sorted. */
function groupByFolder(rels: string[]): [string, string[]][] {
  const by = new Map<string, string[]>();
  for (const rel of rels) {
    const i = rel.lastIndexOf("/");
    const folder = i < 0 ? "" : rel.slice(0, i);
    const list = by.get(folder);
    if (list) list.push(rel);
    else by.set(folder, [rel]);
  }
  return [...by.entries()].sort(([a], [b]) => a.localeCompare(b));
}

/** Unrecognised files: never installed unless the user maps them here. */
function MappingDialog({
  mod,
  onMap,
  busy,
  onClose,
}: {
  mod: ModReport;
  onMap: MapFn;
  busy: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog
      open
      title={t("mapping.title", { name: mod.displayName ?? mod.cleanName })}
      onClose={onClose}
      className="max-w-2xl"
      footer={<Button onClick={onClose}>{t("common.close")}</Button>}
    >
      <p className="text-sm text-muted-foreground">{t("mapping.intro")}</p>
      <p className="mt-2 text-sm text-warning">{t("mapping.codeWarning")}</p>
      <ul className="mt-4 max-h-[50vh] space-y-2 overflow-auto" data-testid="mapping-list">
        {groupByFolder(mod.analysis.unclaimed).map(([folder, rels]) => {
          // One choice per folder (owner, Lara: 178 files, one list each
          // was unusable); a folder whose files differ shows no value.
          const targets = new Set(rels.map((rel) => mod.mapped[rel] ?? "skip"));
          const current = targets.size === 1 ? [...targets][0] : "";
          const label = folder === "" ? t("mapping.topFolder") : folder;
          return (
            <li
              key={folder}
              className="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-3 rounded-md bg-card px-3 py-2"
              data-testid="mapping-group"
            >
              <div className="min-w-0">
                <span className="block font-mono text-xs font-medium break-all">
                  {label} ({t("mapping.files", { count: rels.length })})
                </span>
                <span className="block text-xs break-all text-muted-foreground">
                  {rels.map((rel) => rel.slice(folder === "" ? 0 : folder.length + 1)).join(", ")}
                </span>
              </div>
              <select
                aria-label={t("mapping.targetFor", { file: label })}
                className="h-8 w-40 rounded-md border border-input bg-background px-2 text-sm"
                value={current}
                disabled={busy}
                onChange={(e) => {
                  for (const rel of rels) onMap(rel, e.target.value);
                }}
              >
                {current === "" && <option value="">{t("mapping.mixed")}</option>}
                {MAP_TARGETS.map((target) => (
                  <option key={target} value={target}>
                    {t(`mapping.target.${target}`)}
                  </option>
                ))}
              </select>
            </li>
          );
        })}
      </ul>
    </Dialog>
  );
}

/** A conflict for this mod's part: the planned fix and the user's options. */
function ConflictNote({
  c,
  modId,
  onChoose,
  busy,
}: {
  c: Conflict;
  modId: string;
  onChoose: ChooseFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const [name, setName] = useState("");
  const [nameError, setNameError] = useState<string | null>(null);
  const mine = c.suggestions.find((s) => s.part.startsWith(`${modId}#`));
  // What happens to the other car(s) of this conflict.
  const others = c.suggestions
    .filter((s) => !s.part.startsWith(`${modId}#`))
    .map((s) =>
      s.type === "rename"
        ? t("report.fix.otherRename", { from: s.from, to: s.to })
        : s.type === "reassignId"
          ? t("report.fix.otherReassign", { from: s.from, to: s.to })
          : t("report.fix.otherSkip"),
    );
  const fix =
    mine === undefined
      ? ""
      : mine.type === "rename"
        ? t("report.fix.rename", { from: mine.from, to: mine.to })
        : mine.type === "reassignId"
          ? t("report.fix.reassignId", { from: mine.from, to: mine.to })
          : t("report.fix.skip");
  const own = mine !== undefined && c.chosen.includes(mine.part);
  const choose = (choice: string) => {
    setNameError(null);
    void onChoose?.(c.kind, c.value, choice).catch(() => undefined);
  };
  const tryName = (raw: string) => {
    const n = raw.trim();
    setNameError(null);
    if (!/^[A-Za-z][A-Za-z0-9_]{0,10}$/.test(n)) {
      setNameError(t("report.fix.nameError.E_NAME_INVALID", { name: n }));
      return;
    }
    onChoose?.(c.kind, c.value, `rename:${n}`)
      .then(() => {
        setName("");
      })
      .catch((e: unknown) => {
        const code = (e as { code?: string } | null)?.code ?? "";
        setNameError(
          code.startsWith("E_NAME_")
            ? t(`report.fix.nameError.${code}`, { name: n.toLowerCase() })
            : errorText(e),
        );
      });
  };
  return (
    <NoteBox level="warning">
      <div data-testid="conflict">
        {t(`report.conflict.${c.kind}`, { value: c.value })}
        {c.vanilla && ` ${t("report.conflict.vanilla")}`}
        {c.installed.length > 0 &&
          ` ${t("report.conflict.installed", { mods: c.installed.join(", ") })}`}
        {fix && (
          <span className="block text-muted-foreground">
            {fix}
            {own && ` ${t("report.fix.yours")}`}
          </span>
        )}
        {others.map((o) => (
          <span key={o} className="block text-muted-foreground" data-testid="conflict-other">
            {o}
          </span>
        ))}
      </div>
      {mine && onChoose && (
        <div className="mt-2 flex flex-wrap items-center gap-2" data-testid="conflict-choices">
          {own && (
            <Button
              size="sm"
              variant="secondary"
              disabled={busy}
              onClick={() => {
                choose("suggested");
              }}
            >
              {t("report.fix.useSuggestion")}
            </Button>
          )}
          {mine.type !== "skip" && (
            <Button
              size="sm"
              variant="ghost"
              disabled={busy}
              onClick={() => {
                choose("skip");
              }}
            >
              {t("report.fix.skipThis")}
            </Button>
          )}
          {mine.type === "rename" && (
            <form
              className="flex items-center gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                if (name.trim()) tryName(name);
              }}
            >
              <div className="flex flex-col gap-1">
                <div className="flex items-center gap-2">
                  <input
                    value={name}
                    onChange={(e) => {
                      setName(e.target.value);
                      setNameError(null);
                    }}
                    placeholder={mine.to}
                    aria-label={t("report.fix.newName")}
                    aria-invalid={nameError !== null}
                    aria-describedby={nameError ? `name-error-${c.kind}-${c.value}` : undefined}
                    className={cn(
                      "h-8 w-36 rounded-md border bg-background px-2 font-mono text-xs text-foreground",
                      nameError ? "border-destructive" : "border-input",
                    )}
                    maxLength={32}
                  />
                  <Button
                    size="sm"
                    variant="secondary"
                    type="submit"
                    disabled={busy || !name.trim()}
                  >
                    {t("report.fix.useName")}
                  </Button>
                </div>
                {nameError && (
                  <p
                    id={`name-error-${c.kind}-${c.value}`}
                    role="alert"
                    className="text-xs text-destructive"
                  >
                    {nameError}
                  </p>
                )}
              </div>
            </form>
          )}
        </div>
      )}
    </NoteBox>
  );
}

/** A note with a list that opens on demand (ignored or unrecognised files). */
function FileListNote({
  level,
  text,
  files,
}: {
  level: "warning" | "info";
  text: string;
  files: { rel: string; why?: string }[];
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <NoteBox
      level={level}
      action={
        <button
          type="button"
          className="shrink-0 text-xs underline-offset-2 hover:underline"
          aria-expanded={open}
          onClick={() => {
            setOpen(!open);
          }}
        >
          {open ? t("report.hide") : t("report.show")}
        </button>
      }
    >
      {text}
      {open && (
        <ul className="mt-2 max-h-48 space-y-0.5 overflow-auto">
          {files.map((f) => (
            <li key={f.rel}>
              <span className="font-mono text-xs break-all">{f.rel}</span>
              {f.why && <span className="text-xs"> — {f.why}</span>}
            </li>
          ))}
        </ul>
      )}
    </NoteBox>
  );
}

export type AnswerFn = (key: string, value: string) => void;

/** The user picks one of the equal variants; GTAForge re-analyses the mod. */
function QuestionBox({
  claim,
  onAnswer,
  busy,
}: {
  claim: Claim;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t, i18n } = useTranslation();
  // A144: a remembered answer is shown as picked; "change" opens the options.
  const [changing, setChanging] = useState(false);
  const answered = claim.question ? undefined : claim.answered;
  const q = claim.question ?? (changing ? answered?.question : undefined);
  const label = (o: Question["options"][number]): React.ReactNode =>
    i18n.exists(`report.choice.${o.label.code}`) ? (
      t(
        `report.choice.${o.label.code}`,
        Object.fromEntries(o.label.args.map((a, i) => [`a${String(i)}`, a])),
      )
    ) : (
      <span className="font-mono text-xs">{o.id}</span>
    );
  if (answered && !changing) {
    const picked = answered.question.options.find((o) => o.id === answered.chosen);
    return (
      <p className="text-sm" data-testid="answered-choice">
        {t("report.question.chosen")} {picked ? label(picked) : answered.chosen}
        {onAnswer && (
          <>
            {" · "}
            <button
              type="button"
              className="underline underline-offset-2"
              disabled={busy}
              onClick={() => {
                setChanging(true);
              }}
            >
              {t("report.question.change")}
            </button>
          </>
        )}
      </p>
    );
  }
  // Add-on peds: one question on the mod's card instead (PedGenderBox).
  if (!q || q.code === LAYOUT_QUESTION || q.code === "ped_gender") return null;
  return (
    <NoteBox level="warning">
      <p>{t(`report.question.${q.code}`)}</p>
      <div
        className="mt-2 flex flex-wrap gap-2"
        role="group"
        aria-label={t(`report.question.${q.code}`)}
      >
        {q.options.map((o) => (
          <Button
            key={o.id}
            size="sm"
            variant="secondary"
            disabled={!onAnswer || busy}
            onClick={() => {
              setChanging(false);
              onAnswer?.(q.key, o.id);
            }}
          >
            {label(o)}
          </Button>
        ))}
      </div>
      {!onAnswer && <p className="mt-1 text-xs">{t("report.question.afterAnalysis")}</p>}
    </NoteBox>
  );
}

const LAYOUT_QUESTION = "oiv_choose_variant";

/**
 * M4.5b: the mod comes in several layouts (one main package each); the
 * user picks one. Before the choice every layout carries the same
 * question: only the first part shows it.
 */
function OivLayoutBox({
  claim,
  onAnswer,
  busy,
}: {
  claim: Claim;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  // The layout clicked, shown at once while the app analyses the mod
  // again (a large mod takes seconds; owner, M4.5b test 1).
  const [pending, setPending] = useState<string | null>(null);
  let key: string;
  let options: { id: string; title: string }[];
  let chosen: string | null = null;
  if (claim.question?.code === LAYOUT_QUESTION) {
    key = claim.question.key;
    options = claim.question.options.map((o) => ({ id: o.id, title: o.label.args[0] ?? o.id }));
  } else if (
    claim.detail.type === "oiv" &&
    claim.detail.variantKey &&
    (claim.detail.variants ?? []).length > 0
  ) {
    key = `variant:${claim.detail.variantKey}`;
    options = (claim.detail.variants ?? []).map((v) => ({ id: v.dir, title: v.title }));
    chosen = claim.detail.dir;
  } else {
    return null;
  }
  const waiting = pending !== null && pending !== chosen && busy;
  const shown = waiting ? pending : chosen;
  return (
    <NoteBox level={shown === null ? "warning" : "info"}>
      <fieldset data-testid="oiv-layout">
        <legend>{t("report.oivLayout")}</legend>
        <div className="mt-2 space-y-1">
          {options.map((o) => (
            <label key={o.id} className="flex items-center gap-2">
              <input
                type="radio"
                name={key}
                checked={o.id === shown}
                disabled={!onAnswer || waiting}
                onChange={() => {
                  setPending(o.id);
                  onAnswer?.(key, o.id);
                }}
              />
              <span>{o.title}</span>
            </label>
          ))}
        </div>
        {waiting && (
          <p className="text-muted-foreground mt-2 flex items-center gap-2 text-xs" role="status">
            <Loader2 className="size-3 animate-spin" />
            {t("report.oivLayoutWait")}
          </p>
        )}
      </fieldset>
    </NoteBox>
  );
}

/** The parts whose choices are shown: one per layout question (M4.5b). */
function choiceClaims(claims: Claim[]): Claim[] {
  return claims.filter(
    (c, i) =>
      c.question?.code !== LAYOUT_QUESTION ||
      claims.findIndex((x) => x.question?.key === c.question?.key) === i,
  );
}

/** Whether a part has a choice for the user (shown above the details). */
function hasChoice(c: Claim): boolean {
  if (c.question !== null) return true;
  if (c.detail.type === "script" && (c.detail.compatPatch ?? []).length > 0) return true;
  if (c.detail.type !== "oiv") return false;
  return (
    (c.detail.variants ?? []).length > 0 ||
    c.detail.movies.length > 0 ||
    c.detail.shaders != null ||
    c.detail.reshadeBuild != null ||
    c.detail.msaaOff != null ||
    (c.detail.addons ?? []).length > 0
  );
}

/** The choices of a part (owner, T3+T4: the report shows the decisions
 * first; every other line is under "Ayrıntılar"). */
function ClaimChoices({
  claim,
  onAnswer,
  busy,
  titled,
}: {
  claim: Claim;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
  titled: boolean;
}) {
  const note = useNote();
  const blocker = claim.blocker && !CALM_BLOCKERS.includes(claim.blocker.code);
  if (!blocker && !hasChoice(claim)) return null;
  return (
    <div className="space-y-2" data-testid="claim-choices">
      {titled && <p className="font-medium">{claim.title}</p>}
      {claim.blocker && blocker && (
        <NoteBox level="blocker">{note("blocker", claim.blocker)}</NoteBox>
      )}
      <OivLayoutBox claim={claim} onAnswer={onAnswer} busy={busy} />
      <QuestionBox claim={claim} onAnswer={onAnswer} busy={busy} />
      <CompatPatchBox claim={claim} onAnswer={onAnswer} busy={busy} />
      <OivMovieBox claim={claim} onAnswer={onAnswer} busy={busy} />
      <OivShaderBox claim={claim} onAnswer={onAnswer} busy={busy} />
      <OivReShadeBuildBox claim={claim} onAnswer={onAnswer} busy={busy} />
      <OivMsaaBox claim={claim} onAnswer={onAnswer} busy={busy} />
      <OivPresetBox claim={claim} onAnswer={onAnswer} busy={busy} />
      {claim.detail.type === "oiv" && (claim.detail.addons ?? []).length > 0 && (
        <NoteBox level="info">
          <OivAddons
            addons={claim.detail.addons ?? []}
            busy={busy}
            testId="oiv-addons"
            onToggle={
              onAnswer
                ? (a, on) => {
                    onAnswer(oivAddonKey(a.dir), on ? "on" : "off");
                  }
                : undefined
            }
          />
        </NoteBox>
      )}
    </div>
  );
}

/** Blockers that are no problem: the user's own file kept, a file another
 * installed mod already brought (A140). Shown as information. */
const CALM_BLOCKERS = ["foreign_kept", "same_as_installed"];

/** Everything else about a part: notes, files left out, why it was
 * recognised. */
function ClaimDetails({ claim }: { claim: Claim }) {
  const { t } = useTranslation();
  const note = useNote();
  return (
    <div className="space-y-2" data-testid="claim">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span className="font-medium">{claim.title}</span>
        <ConfidenceLabel claims={[claim]} />
      </div>
      {claim.blocker && CALM_BLOCKERS.includes(claim.blocker.code) && (
        <NoteBox level="info">{note("blocker", claim.blocker)}</NoteBox>
      )}
      {claim.detail.type === "script" && <ScriptFiles claim={claim} />}
      {claim.warnings.map((n, i) => (
        <NoteBox key={`w${String(i)}`} level="warning">
          {note("warning", n)}
        </NoteBox>
      ))}
      {claim.infos.map((n, i) => (
        <NoteBox key={`i${String(i)}`} level="info">
          {note("info", n)}
        </NoteBox>
      ))}
      {claim.ignored.length > 0 && (
        <FileListNote
          level="info"
          text={
            claim.detail.type === "oiv"
              ? t("report.ignoredSummaryOiv", {
                  count: claim.ignored.length,
                  optional: claim.ignored.filter((i) => i.reason.code === "oiv_optional_file")
                    .length,
                  uninstall: claim.ignored.filter((i) => i.reason.code === "oiv_uninstall_file")
                    .length,
                })
              : t("report.ignoredSummary", { count: claim.ignored.length })
          }
          files={claim.ignored.map((i) => ({ rel: i.rel, why: note("ignored", i.reason) }))}
        />
      )}
      <details className="text-sm text-muted-foreground">
        <summary className="cursor-pointer select-none hover:text-foreground">
          {t("report.why")}
        </summary>
        <ul className="mt-1.5 space-y-0.5 pl-4">
          <li>{t("report.score", { score: claim.score })}</li>
          {claim.evidence.map((n, i) => (
            <li key={`e${String(i)}`}>{note("evidence", n)}</li>
          ))}
        </ul>
      </details>
    </div>
  );
}

/**
 * A42: the compatibility patch of a legacy SHVDN v2 DLL. Not a blocking
 * question: "Hayır" (the original) is the default and needs no click.
 */
/** The package's shader files: off by default unless the package is known
 * to work; installed either way, switched in the Garage. */
function OivShaderBox({
  claim,
  onAnswer,
  busy,
}: {
  claim: Claim;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  if (claim.detail.type !== "oiv" || claim.detail.shaders == null) return null;
  const { on, knownWorks } = claim.detail.shaders;
  const key = oivShadersKey(claim.detail.dir);
  return (
    <NoteBox level={knownWorks ? "info" : "warning"}>
      <label className="flex items-start gap-2" data-testid="oiv-shaders">
        <input
          type="checkbox"
          className="mt-1"
          checked={on}
          disabled={!onAnswer || busy}
          onChange={() => {
            onAnswer?.(key, on ? "skip" : "install");
          }}
        />
        <span>{t(knownWorks ? "report.oivShadersKnown" : "report.oivShaders")}</span>
      </label>
    </NoteBox>
  );
}

/** A89: a package's start-up movie that is not Bink 2, off by default. */
function OivMovieBox({
  claim,
  onAnswer,
  busy,
}: {
  claim: Claim;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  if (claim.detail.type !== "oiv" || claim.detail.movies.length === 0) return null;
  const on = claim.detail.movies.every((m) => m.installed);
  const key = oivMoviesKey(claim.detail.dir);
  const files = claim.detail.movies.map((m) => m.shown.split("/").pop() ?? m.shown).join(", ");
  return (
    <NoteBox level="warning">
      <label className="flex items-start gap-2" data-testid="oiv-movies">
        <input
          type="checkbox"
          className="mt-1"
          checked={on}
          disabled={!onAnswer || busy}
          onChange={() => {
            onAnswer?.(key, on ? "skip" : "install");
          }}
        />
        <span>{t("report.oivMovies", { files })}</span>
      </label>
    </NoteBox>
  );
}

/** A92: the package's own ReShade build in place of the user's, off by
 * default; the user's ReShade is backed up and comes back on removal. */
function OivReShadeBuildBox({
  claim,
  onAnswer,
  busy,
}: {
  claim: Claim;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  if (claim.detail.type !== "oiv" || !claim.detail.reshadeBuild) return null;
  const on = claim.detail.reshadeBuild.used;
  const key = oivReShadeBuildKey(claim.detail.dir);
  const file = claim.detail.reshadeBuild.source.split("/").pop() ?? "";
  return (
    <NoteBox level="info">
      <label className="flex items-start gap-2" data-testid="oiv-reshade-build">
        <input
          type="checkbox"
          className="mt-1"
          checked={on}
          disabled={!onAnswer || busy}
          onChange={() => {
            onAnswer?.(key, on ? "keep" : "use");
          }}
        />
        <span>{t(on ? "report.oivReShadeBuildOn" : "report.oivReShadeBuild", { file })}</span>
      </label>
    </NoteBox>
  );
}

/** A94: in-game MSAA off for a mod whose documents ask for it, on by
 * default; `settings.xml` is backed up and the values come back on removal. */
/** A135: which of the package's ReShade presets ReShade starts with. */
function OivPresetBox({
  claim,
  onAnswer,
  busy,
}: {
  claim: Claim;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  if (claim.detail.type !== "oiv" || !claim.detail.reshadePreset) return null;
  const { options, chosen } = claim.detail.reshadePreset;
  const key = oivPresetKey(claim.detail.dir);
  return (
    <NoteBox level="info">
      <label className="flex flex-wrap items-center gap-2" data-testid="oiv-preset">
        <span>{t("report.oivPreset")}</span>
        <select
          className="rounded border bg-background px-1 py-0.5"
          value={chosen}
          disabled={!onAnswer || busy}
          onChange={(e) => {
            onAnswer?.(key, e.target.value === "" ? "keep" : e.target.value);
          }}
        >
          {options.map((o) => (
            <option key={o} value={o}>
              {o.replace(/\.ini$/i, "")}
            </option>
          ))}
          <option value="">{t("report.oivPresetKeep")}</option>
        </select>
      </label>
    </NoteBox>
  );
}

function OivMsaaBox({
  claim,
  onAnswer,
  busy,
}: {
  claim: Claim;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  if (claim.detail.type !== "oiv" || !claim.detail.msaaOff) return null;
  const on = claim.detail.msaaOff.turnOff;
  const key = oivMsaaKey(claim.detail.dir);
  const document = claim.detail.msaaOff.document.split("/").pop() ?? "";
  return (
    <NoteBox level="info">
      <label className="flex items-start gap-2" data-testid="oiv-msaa">
        <input
          type="checkbox"
          className="mt-1"
          checked={on}
          disabled={!onAnswer || busy}
          onChange={() => {
            onAnswer?.(key, on ? "keep" : "off");
          }}
        />
        <span>{t(on ? "report.oivMsaaOn" : "report.oivMsaa", { document })}</span>
      </label>
    </NoteBox>
  );
}

/** One female / male question for all outfits of a mod, on its card
 * (owner, M6): the answer applies to every outfit; an outfit's own
 * "değiştir" makes an exception. */
function PedGenderBox({
  claims,
  onAnswer,
  busy,
}: {
  claims: Claim[];
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  // Outfits whose female / male comes from the user (not the ReadMe).
  const peds = claims.filter((c) => c.kind === "pedAddon" && c.blocker === null && !pedSettled(c));
  if (peds.length === 0) return null;
  const asked = peds.some((c) => c.question?.code === "ped_gender");
  const males = peds.map((c) => (c.detail.type === "map" ? c.detail.pedMale : undefined));
  const current = asked
    ? null
    : males.every((m) => m === true)
      ? "male"
      : males.every((m) => m === false)
        ? "female"
        : "mixed";
  return (
    <div className="px-3 pb-3" data-testid="ped-gender">
      <NoteBox level={asked ? "warning" : "info"}>
        <p className="font-medium">
          {current === null
            ? t("report.pedGenderAsk")
            : t("report.pedGenderNow", { kind: t(`report.pedGender.${current}`) })}
        </p>
        <div className="mt-2 flex gap-2" role="group" aria-label={t("report.pedGenderAsk")}>
          {(["male", "female"] as const).map((g) => (
            <Button
              key={g}
              variant={current === g ? "default" : "secondary"}
              aria-pressed={current === g}
              disabled={!onAnswer || busy}
              onClick={() => {
                // One answer: the app also drops each outfit's own
                // exception, so no in-between "mixed" report is shown.
                onAnswer?.(pedGenderKey, g);
              }}
            >
              {t(`report.pedGender.${g}`)}
            </Button>
          ))}
        </div>
      </NoteBox>
    </div>
  );
}

/** Female / male comes with the mod: its ReadMe, or a ready pack's own
 * `peds.meta`. */
const pedSettled = (c: Claim) =>
  c.evidence.some((n) => n.code === "ped_readme_settings" || n.code === "ped_pack_found");

/** One tick box per add-on ped (A105, owner: each outfit chosen on its
 * own), on the closed card. */
function PedTicks({
  claims,
  pictures,
  onAnswer,
  busy,
}: {
  claims: Claim[];
  pictures: Record<string, string> | undefined;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  // A114: the mod's folder name, in plain words where known.
  const partName = (p: PedPart) => {
    const name = t(`report.pedPartNames.${p.label}`, { defaultValue: p.label });
    return p.texture ? t("report.pedPartTexture", { name }) : name;
  };
  const note = useNote();
  const peds = claims.filter((c) => c.kind === "pedAddon");
  if (peds.length === 0) return null;
  return (
    <div className="space-y-1 px-3 pb-3" data-testid="ped-ticks">
      {peds.map((c) => {
        const on = c.blocker === null && !isOff(c);
        const label = c.detail.type === "map" ? (c.detail.pedLabel ?? null) : null;
        const picture = pictures?.[c.title];
        const alt = c.detail.type === "map" ? (c.detail.pedAlt ?? null) : null;
        const parts = c.detail.type === "map" ? (c.detail.pedParts ?? []) : [];
        const altOn = c.infos.some((n) => n.code === "ped_alt_on");
        // A ready pack may hold several peds.
        const peds = c.detail.type === "map" ? (c.detail.peds ?? []) : [];
        const spawn = peds.length > 1 ? peds.join(", ") : c.title;
        // Female / male chosen by the user (not the ReadMe): changeable here.
        const male = c.detail.type === "map" ? c.detail.pedMale : undefined;
        const changeable = c.question === null && !pedSettled(c) && male !== undefined;
        return (
          <div key={c.title}>
            <label
              className="flex items-center gap-3 rounded-sm px-2 py-1 text-sm"
              data-testid="ped-tick"
            >
              <input
                type="checkbox"
                className="size-4 accent-primary"
                checked={on}
                disabled={busy || !onAnswer || c.blocker !== null}
                onChange={(e) => {
                  onAnswer?.(pedOffKey(c.title), e.target.checked ? "install" : "skip");
                }}
              />
              {picture && (
                <img
                  src={picture}
                  alt=""
                  className="size-10 shrink-0 rounded-sm object-cover"
                  data-testid="ped-picture"
                />
              )}
              <span className="min-w-0">
                <span className="block truncate">{label ?? c.title}</span>
                <span className="block text-xs text-muted-foreground">
                  {t("report.pedSpawn", { name: spawn })}
                  {changeable && (
                    <>
                      {" · "}
                      {t(male ? "report.pedGender.male" : "report.pedGender.female")}{" "}
                      <button
                        type="button"
                        className="underline underline-offset-2"
                        disabled={busy || !onAnswer}
                        data-testid="ped-gender-change"
                        onClick={(e) => {
                          e.preventDefault();
                          onAnswer?.(pedKey(c.title), male ? "female" : "male");
                        }}
                      >
                        {t("report.pedGenderChange")}
                      </button>
                    </>
                  )}
                </span>
              </span>
            </label>
            {c.warnings
              .filter((n) => n.code === "ped_known_issue")
              .map((n) => (
                <p key={n.code} className="ml-9 text-xs text-warning" data-testid="ped-known-issue">
                  {note("warning", n)}
                </p>
              ))}
            {parts.length > 0 && on && (
              <div className="ml-9 px-2 pb-1" data-testid="ped-parts">
                <p className="text-xs font-medium">{t("report.pedParts")}</p>
                {parts.map((p) => (
                  <label
                    key={p.key}
                    className="flex items-center gap-2 text-xs text-muted-foreground"
                    data-testid="ped-part"
                  >
                    <input
                      type="checkbox"
                      className="size-3.5 accent-primary"
                      checked={p.on}
                      disabled={busy || !onAnswer}
                      onChange={(e) => {
                        // Sets that replace the same files: only one on.
                        if (e.target.checked)
                          for (const x of p.excludes) onAnswer?.(pedPartKey(c.title, x), "off");
                        onAnswer?.(pedPartKey(c.title, p.key), e.target.checked ? "on" : "off");
                      }}
                    />
                    {partName(p)}
                  </label>
                ))}
              </div>
            )}
            {alt && on && (
              <label
                className="ml-9 flex items-center gap-2 px-2 pb-1 text-xs text-muted-foreground"
                data-testid="ped-alt"
              >
                <input
                  type="checkbox"
                  className="size-3.5 accent-primary"
                  checked={altOn}
                  disabled={busy || !onAnswer}
                  onChange={(e) => {
                    onAnswer?.(pedAltKey(c.title), e.target.checked ? "on" : "off");
                  }}
                />
                {t("report.pedAlt", { name: alt })}
              </label>
            )}
          </div>
        );
      })}
    </div>
  );
}

/** Spawn names of an add-on weapon pack as plates that copy them (M6). */
function WeaponPlates({ claims }: { claims: Claim[] }) {
  const { t } = useTranslation();
  const names = claims.flatMap((c) =>
    c.kind === "weaponAddon" && c.detail.type === "map" ? (c.detail.weapons ?? []) : [],
  );
  if (names.length === 0) return null;
  return (
    <div className="flex flex-wrap items-center gap-2 px-3 pb-3" data-testid="weapon-plates">
      <span className="text-xs text-muted-foreground">{t("report.weaponSpawn")}</span>
      {names.map((n) => (
        <Plate key={n} name={n} size="sm" />
      ))}
    </div>
  );
}

/** The patch choice on the closed card too (owner: After Hours SP was
 * installed without it because only "2 uyarı" showed). */
function PatchTick({
  claims,
  onAnswer,
  busy,
}: {
  claims: Claim[];
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  const offered = claims.flatMap((c) =>
    c.detail.type === "script"
      ? (c.detail.compatPatch ?? []).filter((p) => p.state === "off" || p.state === "on")
      : [],
  );
  if (offered.length === 0) return null;
  return (
    <div className="space-y-1 px-3 pb-3" data-testid="patch-tick">
      {offered.map((p) => {
        const file = p.target.split("/").pop() ?? p.target;
        const on = p.state === "on";
        return (
          <label
            key={p.rel}
            className={cn(
              "flex items-center gap-2 rounded-sm px-2 py-1 text-sm",
              on ? "text-success" : "bg-warning/10 text-warning",
            )}
          >
            <input
              type="checkbox"
              className="size-4 accent-primary"
              checked={on}
              disabled={busy || !onAnswer}
              onChange={(e) => {
                onAnswer?.(compatPatchKey(p.target), e.target.checked ? "yes" : "no");
              }}
            />
            {t("report.compatPatch.tick", { file })}
          </label>
        );
      })}
    </div>
  );
}

function CompatPatchBox({
  claim,
  onAnswer,
  busy,
}: {
  claim: Claim;
  onAnswer: AnswerFn | undefined;
  busy: boolean;
}) {
  const { t } = useTranslation();
  if (claim.detail.type !== "script") return null;
  const offered = (claim.detail.compatPatch ?? []).filter(
    (p) => p.state === "off" || p.state === "on",
  );
  return offered.map((p) => {
    const file = p.target.split("/").pop() ?? p.target;
    const on = p.state === "on";
    return (
      <NoteBox key={p.rel} level="info">
        <div data-testid="compat-patch">
          <p className="font-medium">{t("report.compatPatch.title", { file })}</p>
          <p className="mt-1">
            {p.methods && p.methods.length > 0
              ? t("report.compatPatch.textMethods", { file, methods: p.methods.join("; ") })
              : t("report.compatPatch.text", { file, from: p.fromVersion, to: p.toVersion })}
          </p>
          <div
            className="mt-2 flex flex-wrap gap-2"
            role="group"
            aria-label={t("report.compatPatch.title", { file })}
          >
            <Button
              size="sm"
              variant={on ? "secondary" : "default"}
              aria-pressed={!on}
              disabled={!onAnswer || busy}
              onClick={() => {
                if (on) onAnswer?.(compatPatchKey(p.target), "no");
              }}
            >
              {t("report.compatPatch.no")}
            </Button>
            <Button
              size="sm"
              variant={on ? "default" : "secondary"}
              aria-pressed={on}
              disabled={!onAnswer || busy}
              onClick={() => {
                if (!on) onAnswer?.(compatPatchKey(p.target), "yes");
              }}
            >
              {t("report.compatPatch.yes")}
            </Button>
          </div>
          <p className="mt-1 text-xs" role="status">
            {on ? t("report.compatPatch.chosen") : t("report.compatPatch.notChosen")}
          </p>
        </div>
      </NoteBox>
    );
  });
}

/** Where each file of a script goes, what it runs on and needs. */
function ScriptFiles({ claim }: { claim: Claim }) {
  const { t } = useTranslation();
  if (claim.detail.type !== "script") return null;
  const d = claim.detail;
  return (
    <div className="space-y-2 text-sm" data-testid="script-files">
      <p className="text-muted-foreground">
        {t(`report.runtime.${d.runtime}`)}
        {d.libraries.length > 0 &&
          ` · ${t("report.libraries", { names: d.libraries.map((l) => l.name).join(", ") })}`}
      </p>
      <ul className="space-y-0.5">
        {d.files.map((f) => (
          <li key={f.rel} className="font-mono text-xs break-all">
            {f.rel} <span className="text-muted-foreground">→</span> {f.target.replace(/\//g, "\\")}
          </li>
        ))}
      </ul>
    </div>
  );
}

function Readme({ rel, text }: { rel: string; text: string }) {
  const { t } = useTranslation();
  return (
    <details className="text-sm">
      <summary className="cursor-pointer text-muted-foreground select-none hover:text-foreground">
        {t("report.readme", { file: rel })}
      </summary>
      <pre className="mt-1.5 max-h-56 overflow-auto rounded-md bg-background p-3 font-sans text-xs whitespace-pre-wrap">
        {text}
      </pre>
    </details>
  );
}

/** One mod as a manifest row; details open in place. */
/** "✓ Sürümünle uyumlu" etc.; the reasons and readme hints on hover. */
function CompatChip({ compat }: { compat: Compat }) {
  const { t } = useTranslation();
  const note = useNote();
  const style =
    compat.label === "compatible" || compat.label === "patched"
      ? "text-success"
      : compat.label === "unknown"
        ? "text-muted-foreground"
        : "text-warning";
  const detail = [
    ...compat.reasons.map((n) => note("compatReason", n)),
    ...compat.hints.map((n) => note("compatHint", n)),
  ].join(" · ");
  return (
    <span className={cn("block text-xs", style)} title={detail} data-testid="compat">
      {t(`report.compat.${compat.label}`)}
    </span>
  );
}

/** What a known problem is, in words, on the card itself (owner,
 * 2026-12-22): read before the install, without opening or hovering. */
const CARD_WARNINGS = new Set(["package_known_issue", "rage_known_issues", "els_no_lights"]);

function KnownProblems({ mod }: { mod: ModReport }) {
  const note = useNote();
  const texts = [
    ...(mod.compat?.label === "knownIssue"
      ? [
          ...mod.compat.reasons.map((n) => note("compatReason", n)),
          ...mod.compat.hints.map((n) => note("compatHint", n)),
        ]
      : []),
    ...mod.analysis.claims.flatMap((c) =>
      c.warnings.filter((n) => CARD_WARNINGS.has(n.code)).map((n) => note("warning", n)),
    ),
  ];
  if (texts.length === 0) return null;
  return (
    <div className="px-3 pb-3" data-testid="known-problems">
      <NoteBox level="warning">
        {[...new Set(texts)].map((x) => (
          <p key={x}>{x}</p>
        ))}
      </NoteBox>
    </div>
  );
}

export function ManifestRow({
  mod,
  conflicts,
  replaceConflicts = [],
  index = 0,
  onAnswer,
  onChoose,
  onMap,
  busy = false,
  selected,
  onSelect,
}: {
  mod: ModReport;
  conflicts: Conflict[];
  /** Replace conflicts of the batch (M5a), counted with the others. */
  replaceConflicts?: ReplaceConflict[];
  index?: number;
  /** "Kurulacak" tick box (M3.5); absent while analysing. */
  selected?: boolean | undefined;
  onSelect?: ((on: boolean) => void) | undefined;
  /** Set once the whole batch is analysed. */
  onAnswer?: AnswerFn | undefined;
  onChoose?: ChooseFn | undefined;
  onMap?: MapFn | undefined;
  busy?: boolean;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const note = useNote();
  const asks = mod.analysis.claims.some((c) => c.question !== null);
  const [mapping, setMapping] = useState(false);
  const mappedHere = mod.analysis.unclaimed.filter(
    (rel) => (mod.mapped[rel] ?? "skip") !== "skip",
  ).length;
  const a = mod.analysis;
  const models = vehicleModels(mod, conflicts);
  const mine = conflictsFor(a.modId, conflicts);
  const replaceClashes = replaceConflictsFor(a.modId, replaceConflicts);
  const warnings = modWarnings(mod, conflicts);
  const blocked = modBlocked(mod);
  // Every part stays out because the user keeps files already there.
  const keptOnly =
    a.claims.length > 0 && a.claims.every((c) => CALM_BLOCKERS.includes(c.blocker?.code ?? ""));
  const title = mod.displayName ?? mod.cleanName;
  const first = a.claims[0];
  // A known kind GTAForge cannot install yet (sound mods, A66): say so instead
  // of offering to map the files by hand.
  const unsupported = first ? undefined : a.infos.find((n) => UNSUPPORTED_KINDS.has(n.code));
  const detailWarnings = a.claims.reduce((n, c) => n + c.warnings.length, 0);
  return (
    <motion.li
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.2, delay: Math.min(index, 8) * 0.03 }}
      className={cn(
        "overflow-hidden rounded-md bg-card",
        open && "bg-raised/60",
        blocked && !keptOnly && "border-l-2 border-destructive",
      )}
      data-testid="mod-report"
    >
      <div className="flex items-center gap-4 p-3">
        {onSelect && (
          <input
            type="checkbox"
            className="size-4 shrink-0 accent-primary"
            checked={selected ?? false}
            disabled={blocked}
            aria-label={t("report.select", { name: title })}
            onChange={(e) => {
              onSelect(e.target.checked);
            }}
          />
        )}
        {/* Outside the toggle button: the plate on the picture is a button itself. */}
        <ModThumb
          src={mod.thumbnail}
          kind={
            models.length > 0
              ? "vehicle"
              : a.claims.some((c) => c.kind === "pedAddon")
                ? "ped"
                : "other"
          }
          title={title}
          models={models.map((m) => m.name)}
          vehicleClass={models[0]?.vehicleClass}
          size="sm"
          className="w-36"
        />
        <button
          type="button"
          className="flex min-w-0 flex-1 items-center gap-4 self-stretch text-left"
          aria-expanded={open}
          onClick={() => {
            setOpen(!open);
          }}
        >
          <div className="min-w-0 flex-1 space-y-0.5">
            <p className="font-car truncate text-[15px]">{title}</p>
            <p className="truncate text-xs text-muted-foreground">
              {mod.displayName ? mod.cleanName : a.modName}
              {(mod.installBytes ?? 0) > 0 && (
                <span data-testid="install-size">
                  {" · "}
                  {t("report.installSize", { size: formatBytes(mod.installBytes ?? 0) })}
                </span>
              )}
            </p>
            <Renamed pairs={models} />
            {mod.compat && <CompatChip compat={mod.compat} />}
            {first ? (
              <ConfidenceLabel claims={headerClaims(mod.analysis.claims)} />
            ) : unsupported ? (
              <span
                className="inline-flex items-center gap-1.5 text-sm text-warning"
                data-testid="unsupported-kind"
              >
                <CircleAlert className="size-4" aria-hidden />
                {t(`report.unsupportedKind.${unsupported.code}`)}
              </span>
            ) : (
              <span className="inline-flex items-center gap-1.5 text-sm text-destructive">
                <OctagonX className="size-4" aria-hidden />
                {t("report.confidence.low")}
              </span>
            )}
            {a.claims
              .filter((c) => c.question === null && c.answered !== undefined)
              .map((c, i) => (
                <QuestionBox
                  key={`answered-${String(i)}`}
                  claim={c}
                  onAnswer={onAnswer}
                  busy={busy}
                />
              ))}
          </div>
          <div className="shrink-0 text-right text-sm" data-testid="row-status">
            {blocked && keptOnly ? (
              <span className="text-muted-foreground">
                {a.claims.every((c) => c.blocker?.code === "same_as_installed")
                  ? t("report.status.alreadyInstalled")
                  : t("report.status.kept")}
              </span>
            ) : blocked ? (
              <span className="text-destructive">{t("report.status.blocked")}</span>
            ) : asks ? (
              <span className="inline-flex items-center gap-1 text-warning">
                <CircleAlert className="size-3.5" aria-hidden />
                {t("report.status.choose")}
              </span>
            ) : (
              <>
                <span
                  className={cn(
                    "inline-flex items-center gap-1",
                    warnings > 0 ? "text-warning" : "text-muted-foreground",
                  )}
                >
                  {warnings > 0 && <CircleAlert className="size-3.5" aria-hidden />}
                  {t("report.status.warnings", { count: warnings })}
                </span>
                <span className="block text-xs text-muted-foreground">
                  {t("report.status.conflicts", { count: mine.length + replaceClashes.length })}
                </span>
              </>
            )}
          </div>
          <ChevronDown
            className={cn(
              "size-4 shrink-0 text-muted-foreground transition-transform",
              open && "rotate-180",
            )}
            aria-hidden
          />
        </button>
      </div>
      <KnownProblems mod={mod} />
      {mod.installedAs && (
        <div className="px-3 pb-3" data-testid="already-installed">
          <NoteBox level="info">
            <p>
              {selected
                ? t("report.installAgain.on", { name: mod.installedAs })
                : t("report.installAgain.off", { name: mod.installedAs })}
            </p>
            {onSelect && (
              <Button
                className="mt-2"
                variant="secondary"
                disabled={busy}
                onClick={() => {
                  onSelect(!selected);
                }}
              >
                {selected ? t("report.installAgain.cancel") : t("report.installAgain.button")}
              </Button>
            )}
          </NoteBox>
        </div>
      )}
      {!open && <PatchTick claims={a.claims} onAnswer={onAnswer} busy={busy} />}
      {!open && <WeaponPlates claims={a.claims} />}
      {!open && <PedGenderBox claims={a.claims} onAnswer={onAnswer} busy={busy} />}
      {!open && (
        <PedTicks claims={a.claims} pictures={mod.pedPictures} onAnswer={onAnswer} busy={busy} />
      )}
      {!open && (mod.suitModels ?? []).length > 0 && (
        <div className="px-3 pb-3 text-sm" data-testid="suit-models">
          <p className="text-muted-foreground">{t("report.suits.title")}</p>
          <ul className="mt-1 space-y-0.5">
            {(mod.suitModels ?? []).map((s) => (
              <li key={s.suit} data-testid="suit-model">
                {s.suit} — <span className="font-mono">{s.model}</span>
                {" · "}
                <span className={s.installed === false ? "text-warning" : "text-muted-foreground"}>
                  {s.installed === null
                    ? t("report.suits.player")
                    : s.installed
                      ? t("report.suits.installed")
                      : t("report.suits.missing")}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            initial={{ opacity: 0, y: -4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.15 }}
            className="space-y-4 border-t border-border/60 px-4 py-4 pl-[11.5rem]"
          >
            {a.claims.length === 0 && !unsupported && (
              <NoteBox level="blocker">{t("report.nothingRecognised")}</NoteBox>
            )}
            {choiceClaims(a.claims).map((c, i) => (
              <ClaimChoices
                key={`${c.title}-${String(i)}`}
                claim={c}
                onAnswer={onAnswer}
                busy={busy}
                titled={
                  choiceClaims(a.claims).filter((x) => hasChoice(x) || x.blocker !== null).length >
                  1
                }
              />
            ))}
            {mine.map((c) => (
              <ConflictNote
                key={`${c.kind}:${c.value}`}
                c={c}
                modId={a.modId}
                onChoose={onChoose}
                busy={busy}
              />
            ))}
            {a.unclaimed.length > 0 && !unsupported && (
              <NoteBox
                level={mappedHere > 0 ? "info" : "warning"}
                action={
                  onMap && (
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => {
                        setMapping(true);
                      }}
                    >
                      {t("mapping.open")}
                    </Button>
                  )
                }
              >
                {t("report.unclaimed", { count: a.unclaimed.length })}
                {mappedHere > 0 && ` ${t("mapping.mapped", { count: mappedHere })}`}
              </NoteBox>
            )}
            {mapping && onMap && (
              <MappingDialog
                mod={mod}
                onMap={onMap}
                busy={busy}
                onClose={() => {
                  setMapping(false);
                }}
              />
            )}
            <details className="text-sm" data-testid="report-details">
              <summary className="cursor-pointer text-muted-foreground select-none hover:text-foreground">
                {t("report.details")}
                {detailWarnings > 0 && (
                  <span className="text-warning">
                    {" · "}
                    {t("report.detailsWarnings", { count: detailWarnings })}
                  </span>
                )}
              </summary>
              <div className="mt-3 space-y-4">
                {mod.location && (
                  <NoteBox level="info">
                    {t("report.location", { coords: coordsText(mod.location) })}
                  </NoteBox>
                )}
                {(mod.settings ?? []).map((s) => (
                  <NoteBox key={`${s.file}-${s.key}`} level="info">
                    {t("report.setting", {
                      key: s.key,
                      value: s.current ?? "?",
                      suggested: s.suggested,
                      about: t(`settingAbout.${s.about}`),
                    })}
                  </NoteBox>
                ))}
                {a.infos.map((n, i) => (
                  <NoteBox key={`mi${String(i)}`} level="info">
                    {note("info", n)}
                  </NoteBox>
                ))}
                {a.claims.map((c, i) => (
                  <ClaimDetails key={`${c.title}-${String(i)}`} claim={c} />
                ))}
                {mod.readmes.length === 1 && mod.readmes[0] && (
                  <Readme rel={mod.readmes[0].rel} text={mod.readmes[0].text} />
                )}
                {mod.readmes.length > 1 && (
                  <details className="text-sm" data-testid="readmes">
                    <summary className="cursor-pointer text-muted-foreground select-none hover:text-foreground">
                      {t("report.readmes", { count: mod.readmes.length })}
                    </summary>
                    <div className="mt-2 space-y-1 pl-4">
                      {mod.readmes.map((r) => (
                        <Readme key={r.rel} rel={r.rel} text={r.text} />
                      ))}
                    </div>
                  </details>
                )}
              </div>
            </details>
          </motion.div>
        )}
      </AnimatePresence>
    </motion.li>
  );
}
