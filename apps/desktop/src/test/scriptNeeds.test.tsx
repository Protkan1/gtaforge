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
