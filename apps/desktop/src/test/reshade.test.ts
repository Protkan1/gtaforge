import tr from "@/i18n/locales/tr.json";
import type { Claim } from "@/lib/api";
import { claimKindKey, claimWarnings } from "@/lib/report";

const preset: Claim = {
  handler: "reshade",
  kind: "reShadePreset",
  title: "Chromatix 2.0",
  files: ["Chromatix 2.0.ini"],
  ignored: [{ rel: "dxgi.dll", reason: { code: "reshade_binary", args: ["dxgi.dll"] } }],
  score: 90,
  evidence: [{ code: "reshade_techniques", args: ["7"] }],
  warnings: [
    { code: "reshade_heavy", args: ["Zenteon_TurboGI.fx"] },
    { code: "reshade_missing_shaders", args: ["Colourfulness.fx"] },
  ],
  infos: [],
  needs: [],
  question: null,
  blocker: null,
  detail: {
    type: "reShade",
    rel: "Chromatix 2.0.ini",
    target: "Chromatix 2.0.ini",
    techniques: ["ZenTurboGI@Zenteon_TurboGI.fx"],
    heavy: ["Zenteon_TurboGI.fx"],
    missing: ["Colourfulness.fx"],
  },
};

describe("ReShade presets (M5c)", () => {
  it("has a kind label and texts for every note it can carry", () => {
    expect(claimKindKey(preset)).toBe("reShadePreset");
    expect(tr.report.kind.reShadePreset).toBeTruthy();
    expect(claimWarnings(preset)).toBe(2);
    for (const code of ["reshade_heavy", "reshade_missing_shaders", "reshade_not_installed"])
      expect(tr.report.warning).toHaveProperty(code);
    expect(tr.report.blocker).toHaveProperty("reshade_preset_exists");
    expect(tr.report.ignored).toHaveProperty("reshade_binary");
    expect(tr.report.evidence).toHaveProperty("reshade_techniques");
  });
});
