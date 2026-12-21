import { fireEvent, render, screen } from "@testing-library/react";
import { vi } from "vitest";
import "@/i18n";
import { PackExportButton } from "@/components/PackExport";
import { PackPanel } from "@/components/PackPanel";
import { makeQueryClient } from "@/lib/queryClient";
import { QueryClientProvider } from "@tanstack/react-query";
import type { BatchReport, PackView } from "@/lib/api";
import { packStates } from "@/lib/packs";

vi.mock("@/lib/api", async (orig) => {
  const real = await orig<typeof import("@/lib/api")>();
  return {
    ...real,
    api: {
      ...real.api,
      packOpenLink: vi.fn(() => Promise.resolve(null)),
      packSetLink: vi.fn(() => Promise.resolve(null)),
      packReveal: vi.fn(() => Promise.resolve(null)),
      packExport: vi.fn(() => Promise.resolve("C:\\x\\deneme.gfpack")),
      packPreview: vi.fn(() =>
        Promise.resolve([
          {
            id: "a".repeat(64),
            title: "Car A",
            archive: "a.zip",
            version: null,
            link: "https://example.com/a",
            enabled: true,
          },
          {
            id: "b".repeat(64),
            title: "Map B",
            archive: "b.zip",
            version: null,
            link: null,
            enabled: false,
          },
        ]),
      ),
    },
  };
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

  // Owner test 2026-12-21: the dialog showed no mods ("0 modu pakete
  // kaydet") while the Garage had 77.
  it("the export dialog lists the Garage's mods with tick boxes and links", async () => {
    render(
      <QueryClientProvider client={makeQueryClient()}>
        <PackExportButton />
      </QueryClientProvider>,
    );
    fireEvent.click(screen.getByTestId("pack-export-open"));
    expect(await screen.findByText("Car A")).toBeInTheDocument();
    expect(screen.getByText("Map B")).toBeInTheDocument();
    expect(screen.getAllByRole("checkbox")).toHaveLength(2);
    expect(screen.getByLabelText("Car A için indirme linki")).toHaveValue("https://example.com/a");
    // A disabled mod starts unpicked, with a note.
    expect(screen.getByTestId("pack-count")).toHaveTextContent("1 / 2 mod seçili");
    expect(screen.getByText("Devre dışı (seçili gelmez)")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Seçimi kaldır" }));
    expect(screen.getByTestId("pack-count")).toHaveTextContent("0 / 2 mod seçili");
    // Search, then "select all" picks only what is shown.
    fireEvent.change(screen.getByPlaceholderText("Mod ara…"), { target: { value: "map" } });
    expect(screen.queryByText("Car A")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Tümünü seç" }));
    expect(screen.getByTestId("pack-count")).toHaveTextContent("1 / 2 mod seçili");
    expect(screen.getByRole("button", { name: "1 modu pakete kaydet" })).toBeEnabled();
  });

  it("saving closes the dialog and leaves a notice with an open-folder button", async () => {
    render(
      <QueryClientProvider client={makeQueryClient()}>
        <PackExportButton />
      </QueryClientProvider>,
    );
    fireEvent.click(screen.getByTestId("pack-export-open"));
    await screen.findByText("Car A");
    fireEvent.click(screen.getByRole("button", { name: "1 modu pakete kaydet" }));
    expect(await screen.findByTestId("pack-saved")).toHaveTextContent(
      "Paket kaydedildi: deneme.gfpack",
    );
    expect(screen.queryByTestId("pack-export")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Klasörü aç" }));
  });
});
