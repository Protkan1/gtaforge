import i18n from "@/i18n";
import type { BatchReport } from "@/lib/api";
import { reportHtml, reportJson } from "@/lib/exportReport";

const report: BatchReport = {
  mods: [
    {
      analysis: {
        modId: "m1",
        modName: "46759b-<b>Car</b>.zip",
        claims: [
          {
            handler: "vehicle",
            kind: "vehicleAddon",
            title: "m3car",
            files: [],
            ignored: [],
            score: 95,
            evidence: [],
            warnings: [{ code: "lod_hi_missing", args: ["m3car"] }],
            infos: [{ code: "audio_reused", args: ["m3car", "ADDER"] }],
            needs: [],
            question: null,
            blocker: null,
            detail: {
              type: "vehicle",
              models: [{ modelName: "m3car", gameName: "", makeName: "", vehicleClass: "" }],
              dlcName: null,
              largeResources: [],
              handlingItems: 2,
            },
          },
        ],
        overlaps: [],
        unclaimed: ["x.bin"],
        readmes: [],
        extras: [],
        infos: [],
      },
      readmes: [{ rel: "readme.txt", text: "<script>alert(1)</script>" }],
      cleanName: "<b>Car</b>",
      displayName: null,
      thumbnail: "data:image/jpeg;base64,AAAA",
      mapped: {},
    },
  ],
  conflicts: [],
  failures: [
    { path: "C:\\Users\\JDoe\\Downloads\\bad.7z", code: "E_INTAKE_ENCRYPTED", message: "x" },
  ],
  installable: 1,
  installableScripts: 0,
  mapped: 0,
  limits: null,
  limitsManaged: false,
  scriptNeeds: [],
};

const note = (kind: string, n: { code: string; args: string[] }) =>
  i18n.t(
    `report.${kind}.${n.code}`,
    Object.fromEntries(n.args.map((a, i) => [`a${String(i)}`, a])),
  );

describe("report export", () => {
  const now = new Date("2026-11-29T12:00:00Z");

  it("JSON drops thumbnails and folders of failed archives", () => {
    const j = JSON.parse(reportJson(report, now)) as BatchReport & { generator: string };
    expect(j.generator).toBe("GTAForge");
    expect(j.mods[0]?.thumbnail).toBeNull();
    expect(j.failures[0]?.path).toBe("bad.7z");
  });

  it("HTML is self-contained, escaped and readable", () => {
    const h = reportHtml(report, i18n.t.bind(i18n), note, now, "tr");
    expect(h).toContain("GTAForge kurulum raporu");
    expect(h).toContain("Add-on araç olarak tanındı");
    expect(h).toContain("&lt;b&gt;Car&lt;/b&gt;");
    expect(h).toContain("&lt;script&gt;");
    expect(h).not.toContain("<script");
    expect(h).not.toContain("JDoe");
    expect(h).toContain("bad.7z");
    expect(h).toContain('class="info"');
  });
});
