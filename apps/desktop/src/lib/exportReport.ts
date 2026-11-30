import type { TFunction } from "i18next";
import type { BatchReport, Note } from "@/lib/api";
import { confidenceOf } from "@/lib/confidence";
import { claimKindKey, conflictsFor } from "@/lib/report";

type NoteText = (kind: string, n: Note) => string;

/** Only the file name of a path (no machine-specific folders in exports). */
function baseName(p: string): string {
  return p.split(/[\\/]/).pop() ?? p;
}

/** The report as JSON, without the (large) thumbnails and with archive
 * names instead of full paths. */
export function reportJson(report: BatchReport, now: Date): string {
  return JSON.stringify(
    {
      generator: "GTAForge",
      created: now.toISOString(),
      ...report,
      mods: report.mods.map((m) => ({ ...m, thumbnail: null })),
      failures: report.failures.map((f) => ({ ...f, path: baseName(f.path) })),
    },
    null,
    2,
  );
}

function esc(s: string | number): string {
  return String(s)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

/** A self-contained HTML page (no scripts, no external files). */
export function reportHtml(
  report: BatchReport,
  t: TFunction,
  note: NoteText,
  now: Date,
  lang: string,
): string {
  const li = (cls: string, text: string) => `<li class="${cls}">${esc(text)}</li>`;
  const mods = report.mods
    .map((m) => {
      const a = m.analysis;
      const title = m.displayName ?? m.cleanName;
      const items: string[] = [];
      if (m.compat) {
        const why = m.compat.reasons.map((n) => note("compatReason", n)).join(" ");
        items.push(
          li(
            m.compat.label === "compatible" || m.compat.label === "unknown" ? "info" : "warning",
            `${t(`report.compat.${m.compat.label}`)}${why ? ` — ${why}` : ""}`,
          ),
        );
      }
      for (const c of a.claims) {
        const models =
          c.detail.type === "vehicle" ? c.detail.models.map((x) => x.modelName).join(", ") : "";
        items.push(
          li(
            "part",
            `${c.title}${models ? ` (${models})` : ""} — ${t(`report.confidence.${confidenceOf(c.score)}`, { kind: t(`report.kind.${claimKindKey(c)}`) })} · ${t("report.score", { score: c.score })}`,
          ),
        );
        if (c.blocker) items.push(li("blocker", note("blocker", c.blocker)));
        if (c.question) items.push(li("warning", t(`report.question.${c.question.code}`)));
        for (const w of c.warnings) items.push(li("warning", note("warning", w)));
        for (const i of c.infos) items.push(li("info", note("info", i)));
        for (const e of c.evidence) items.push(li("evidence", note("evidence", e)));
        if (c.ignored.length > 0)
          items.push(li("info", t("report.ignoredSummary", { count: c.ignored.length })));
      }
      for (const c of conflictsFor(a.modId, report.conflicts))
        items.push(li("warning", t(`report.conflict.${c.kind}`, { value: c.value })));
      if (a.unclaimed.length > 0)
        items.push(
          li(
            "warning",
            `${t("report.unclaimed", { count: a.unclaimed.length })} ${a.unclaimed.join(", ")}`,
          ),
        );
      const readmes = m.readmes
        .map(
          (r) =>
            `<details><summary>${esc(t("report.readme", { file: r.rel }))}</summary><pre>${esc(r.text)}</pre></details>`,
        )
        .join("");
      return `<section><h2>${esc(title)}</h2><p class="file">${esc(a.modName)}</p><ul>${items.join("")}</ul>${readmes}</section>`;
    })
    .join("\n");
  const failures = report.failures
    .map((f) => `<li class="blocker">${esc(baseName(f.path))}: ${esc(f.code)}</li>`)
    .join("");
  const summary = `${t("summary.cars", { count: report.installable })} · ${t("summary.conflicts", { count: report.conflicts.length })}`;
  return `<!doctype html>
<html lang="${esc(lang)}"><head><meta charset="utf-8"><title>${esc(t("export.title"))}</title>
<style>
body{font-family:system-ui,sans-serif;background:#1a1d23;color:#e8eaed;max-width:60rem;margin:2rem auto;padding:0 1rem}
section{background:#23272f;border-radius:6px;padding:1rem 1.25rem;margin:1rem 0}
h1{font-size:1.6rem}h2{font-size:1.1rem;margin:0}.file,.muted{color:#8b919c;font-size:.85rem}
li{margin:.2rem 0}.warning{color:#d2bc7e}.blocker{color:#e5605a}.info,.evidence{color:#8b919c}
pre{white-space:pre-wrap;background:#1a1d23;padding:.75rem;border-radius:6px}
</style></head><body>
<h1>${esc(t("export.title"))}</h1>
<p class="muted">${esc(t("export.created", { date: now.toLocaleString(lang) }))} · ${esc(summary)}</p>
${failures ? `<section><h2>${esc(t("export.failures"))}</h2><ul>${failures}</ul></section>` : ""}
${mods}
</body></html>
`;
}
