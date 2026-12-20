import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { ScriptNeeds } from "@/components/ScriptNeeds";
import type { ScriptNeed } from "@/lib/api";

const need = (id: string, state: ScriptNeed["state"]): ScriptNeed => ({
  id,
  name: id,
  state,
  needed: null,
  present: null,
  mods: ["Hammer"],
  action: "none",
});

describe("ScriptNeeds: JulioNIB note (owner, 2026-12-19)", () => {
  it("says JulioNIB mods may close the game on the first start", () => {
    render(
      <MemoryRouter>
        <ScriptNeeds needs={[need("nibshdotnet", "ok")]} />
      </MemoryRouter>,
    );
    expect(screen.getByTestId("nib-note")).toHaveTextContent(
      "JulioNIB modları ara sıra ilk açılışta oyunu kapatabilir; tekrar açınca düzelir.",
    );
  });

  it("says nothing for other scripts", () => {
    render(
      <MemoryRouter>
        <ScriptNeeds needs={[need("shvdn", "ok")]} />
      </MemoryRouter>,
    );
    expect(screen.queryByTestId("nib-note")).toBeNull();
  });
});

describe("ScriptNeeds: RAGE Plugin Hook / LSPDFR (A122)", () => {
  it("tells to drop the official LSPDFR archive when it is missing", () => {
    render(
      <MemoryRouter>
        <ScriptNeeds
          needs={[{ ...need("lspdfr", "missing"), name: "LSPD First Response (LSPDFR)" }]}
        />
      </MemoryRouter>,
    );
    expect(screen.getByTestId("script-needs")).toHaveTextContent(
      "LSPD First Response (LSPDFR) kurulu değil (Hammer için gerekli). Resmî sayfasından indir ve arşivi bu partiye bırak",
    );
  });

  it("counts LSPDFR of the same batch as ready", () => {
    render(
      <MemoryRouter>
        <ScriptNeeds needs={[need("lspdfr", "inBatch")]} />
      </MemoryRouter>,
    );
    expect(screen.getByTestId("script-needs")).toHaveTextContent("Hazır: lspdfr (bu partide).");
  });
});

describe("ScriptNeeds: LSPDFR and JulioNIB (A126)", () => {
  it("warns that they freeze the game together", () => {
    render(
      <MemoryRouter>
        <ScriptNeeds needs={[need("conflict:lspdfr-nib", "conflict")]} />
      </MemoryRouter>,
    );
    expect(screen.getByTestId("script-needs")).toHaveTextContent("göreve çıkarken oyun donuyor");
  });
});

describe("ScriptNeeds: ELS and ELS V2 (A130)", () => {
  it("says to turn the old ELS off in the Garage", () => {
    render(
      <MemoryRouter>
        <ScriptNeeds needs={[need("conflict:els-elsv2", "conflict")]} />
      </MemoryRouter>,
    );
    expect(screen.getByTestId("script-needs")).toHaveTextContent(
      "Garaj'da eski ELS'i devre dışı bırak",
    );
  });
});

describe("ScriptNeeds: a shared key has its own box (owner, 2026-12-20)", () => {
  it("is not listed under the scripts' needs", () => {
    const key = { ...need("conflict:key-elsv2-mapeditor", "conflict"), present: "F7" };
    render(
      <MemoryRouter>
        <ScriptNeeds needs={[key]} />
      </MemoryRouter>,
    );
    expect(screen.getByTestId("key-conflicts")).toHaveTextContent("Tuş çakışması");
    expect(screen.getByTestId("key-conflicts")).toHaveTextContent("F7");
    expect(screen.queryByText("Script'lerin ihtiyaçları", { exact: false })).toBeNull();
  });
});
