import { fireEvent, render, screen } from "@testing-library/react";
import { vi } from "vitest";
import "@/i18n";
import { PackPanel } from "@/components/PackPanel";
import type { BatchReport, PackView } from "@/lib/api";
import { packStates } from "@/lib/packs";

vi.mock("@/lib/api", async (orig) => {
  const real = await orig<typeof import("@/lib/api")>();
  return { ...real, api: { ...real.api, packOpenLink: vi.fn(() => Promise.resolve(null)) } };
});

const id = (c: string) => c.repeat(64);

const pack: PackView = {
  name: "Co-op",
  edition: "legacy",
  build: 3889,
  buildDiffers: false,
  mods: [
    {
      id: id("a"),
      title: "Car A",
      archive: "a.zip",
      version: null,
      link: null,
      installed: true,
      models: [],
    },
    {
      id: id("b"),
      title: "Car B",
      archive: "b.zip",
      version: "1.2",
      link: "https://example.com/b",
      installed: false,
      models: ["jdcar"],
    },
    {
      id: id("c"),
      title: "Map C",
      archive: "c.zip",
      version: null,
      link: null,
      installed: false,
      models: [],
    },
  ],
};

const dropped = (mods: { id: string; name: string }[]) =>
  ({
    mods: mods.map((m) => ({ analysis: { modId: m.id, modName: m.name } })),
  }) as unknown as BatchReport;

describe("mod packs (M7a)", () => {
  it("knows each mod by its fingerprint and flags another version by name", () => {
    const s = packStates(
      pack,
      dropped([
        { id: id("b"), name: "b.zip" },
        { id: id("e"), name: "C.ZIP" },
      ]),
    );
    expect(s.map((x) => x.state)).toEqual(["installed", "ready", "otherVersion"]);
    expect(s[2]?.dropped).toBe(id("e"));
    expect(packStates(pack, null).map((x) => x.state)).toEqual(["installed", "waiting", "waiting"]);
  });

  it("lists what is missing with links, and says ready once everything is here", () => {
    const { rerender } = render(
      <PackPanel pack={pack} report={null} onClose={vi.fn()} onUntick={vi.fn()} />,
    );
    expect(screen.getByText(/2 mod eksik/)).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /Sayfayı aç/ })).toHaveLength(1);
    expect(screen.getByText(/Bu mod için link yok/)).toBeInTheDocument();
    expect(screen.queryByTestId("pack-ready")).toBeNull();

    // C comes in another version: asked, then accepted.
    const untick = vi.fn();
    rerender(
      <PackPanel
        pack={pack}
        report={dropped([
          { id: id("b"), name: "b.zip" },
          { id: id("e"), name: "c.zip" },
        ])}
        onClose={vi.fn()}
        onUntick={untick}
      />,
    );
    expect(screen.getByText(/parmak izi tutmuyor/)).toBeInTheDocument();
    expect(screen.queryByTestId("pack-ready")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Yine de kur" }));
    expect(screen.getByTestId("pack-ready")).toHaveTextContent("aynı seçimlerle");
    expect(screen.getByText("Mod paketi kurulmaya hazır.")).toBeInTheDocument();
    expect(untick).not.toHaveBeenCalled();
  });

  it("leaves another version out when the user says so", () => {
    const untick = vi.fn();
    render(
      <PackPanel
        pack={pack}
        report={dropped([{ id: id("e"), name: "c.zip" }])}
        onClose={vi.fn()}
        onUntick={untick}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Kurma" }));
    expect(untick).toHaveBeenCalledWith(id("e"));
  });
});
