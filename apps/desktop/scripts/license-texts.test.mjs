// @vitest-environment node
import { expect, it } from "vitest";
import { joinTexts, shipped } from "./license-texts.mjs";

it("writes each text once and never leaves a package out", () => {
  const out = joinTexts([
    { name: "b 1", license: "MIT", texts: ["same"] },
    { name: "a 1", license: "MIT", texts: ["same", "notice"] },
  ]);
  expect(out.match(/^same$/gm)).toHaveLength(1);
  expect(out).toContain("a 1 (MIT)\nb 1 (MIT)");
  for (const texts of [[], [""]]) {
    expect(() => joinTexts([{ name: "c 1", license: "MIT", texts }])).toThrow("c 1");
  }
});

it("lists what is compiled in, not build or test helpers", () => {
  const dep = (pkg, kind) => ({ pkg, dep_kinds: [{ kind }] });
  const meta = {
    workspace_members: ["app"],
    resolve: {
      nodes: [
        { id: "app", deps: [dep("lib", null), dep("builder", "build"), dep("tester", "dev")] },
        { id: "lib", deps: [dep("deep", null)] },
        ...["deep", "builder", "tester"].map((id) => ({ id, deps: [] })),
      ],
    },
    packages: ["app", "lib", "deep", "builder", "tester"].map((id) => ({
      id,
      source: id === "app" ? null : "registry",
    })),
  };
  expect(shipped(meta).map((p) => p.id)).toEqual(["lib", "deep"]);
});
