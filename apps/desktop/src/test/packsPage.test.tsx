import { QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { vi } from "vitest";
import "@/i18n";
import type { ListedPack, PackView } from "@/lib/api";
import { makeQueryClient } from "@/lib/queryClient";
import { PacksPage } from "@/pages/PacksPage";
import { useInstallSession } from "@/store/installSession";

const { api, drop } = vi.hoisted(() => ({
  api: {
    packsList: vi.fn(),
    packsForget: vi.fn(),
    packReveal: vi.fn(),
    packOpen: vi.fn(),
    packPick: vi.fn(),
  },
  drop: { on: vi.fn<(paths: string[]) => void>(), busy: false },
}));
vi.mock("@/lib/api", async (orig) => {
  const real = await orig<typeof import("@/lib/api")>();
  return { ...real, api: { ...real.api, ...api } };
});
vi.mock("@/lib/useFileDrop", () => ({
  useFileDrop: (on: (p: string[]) => void, busy: boolean) => {
    drop.on = vi.fn(on);
    drop.busy = busy;
    return { dragging: false, drops: 0 };
  },
}));

const row = (x: Partial<ListedPack>): ListedPack => ({
  path: "x:/packs/co-op.gfpack",
  name: "Co-op",
  mods: 5,
  installed: 3,
  created: true,
  at: 1_766_000_000,
  file: "ok",
  ...x,
});
const view: PackView = {
  name: "Co-op",
  edition: "legacy",
  build: 1,
  buildDiffers: false,
  mods: [],
};

function show() {
  const router = createMemoryRouter(
    [
      { path: "/packs", element: <PacksPage /> },
      { path: "/", element: <p>install page</p> },
    ],
    { initialEntries: ["/packs"] },
  );
  render(
    <QueryClientProvider client={makeQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  useInstallSession.getState().reset();
  api.packsList.mockResolvedValue([row({})]);
  api.packOpen.mockResolvedValue(view);
});

describe("Paketler page (release blocker 45)", () => {
  it("explains itself while empty, without the old label", async () => {
    api.packsList.mockResolvedValue([]);
    show();
    expect(await screen.findByTestId("packs-empty")).toHaveTextContent("Henüz paketin yok");
    expect(screen.queryByText(/ile gelecek/)).toBeNull();
    expect(screen.getByRole("button", { name: "Paket oluştur" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mod paketi aç…" })).toBeInTheDocument();
  });

  it("opens a listed pack on the Install page", async () => {
    show();
    const r = await screen.findByTestId("pack-row");
    expect(r).toHaveTextContent("5 mod · Oluşturuldu:");
    expect(r).toHaveTextContent("3 kurulu, 2 eksik");
    fireEvent.click(within(r).getByRole("button", { name: "Aç / Kur" }));
    expect(await screen.findByText("install page")).toBeInTheDocument();
    expect(api.packOpen).toHaveBeenCalledWith("x:/packs/co-op.gfpack");
    expect(useInstallSession.getState().pack).toEqual(view);
  });

  it("says when a file is gone, and taking it off the list only does that", async () => {
    api.packsList.mockResolvedValue([row({ file: "missing", installed: null })]);
    api.packsForget.mockResolvedValue(null);
    show();
    const r = await screen.findByTestId("pack-row");
    expect(r).toHaveTextContent("taşınmış ya da silinmiş");
    expect(within(r).queryByRole("button", { name: "Aç / Kur" })).toBeNull();
    expect(within(r).queryByRole("button", { name: "Klasörde göster" })).toBeNull();
    api.packsList.mockResolvedValue([]);
    fireEvent.click(within(r).getByRole("button", { name: "Listeden kaldır" }));
    expect(await screen.findByTestId("packs-empty")).toBeInTheDocument();
    expect(api.packsForget).toHaveBeenCalledWith("x:/packs/co-op.gfpack");
  });

  it("a dropped pack opens; other files are sent to the Install page", async () => {
    show();
    await screen.findByTestId("pack-row");
    act(() => {
      drop.on(["x:/car.zip"]);
    });
    expect(screen.getByText(/Mod dosyalarını Kurulum sayfasına bırak/)).toBeInTheDocument();
    expect(api.packOpen).not.toHaveBeenCalled();
    act(() => {
      drop.on(["x:/New.GFPACK"]);
    });
    expect(await screen.findByText("install page")).toBeInTheDocument();
    expect(api.packOpen).toHaveBeenCalledWith("x:/New.GFPACK");
  });

  it("an error is told in plain words, and a running install blocks opening", async () => {
    api.packOpen.mockRejectedValue({ code: "E_PACK_MISSING", message: "file not found" });
    show();
    const r = await screen.findByTestId("pack-row");
    fireEvent.click(within(r).getByRole("button", { name: "Aç / Kur" }));
    const text = await screen.findByText(/Paket dosyası bulunamadı/);
    expect(text).not.toHaveTextContent("E_PACK");
    act(() => {
      useInstallSession.setState({ installing: true });
    });
    await waitFor(() => {
      expect(within(r).getByRole("button", { name: "Aç / Kur" })).toBeDisabled();
    });
    expect(drop.busy).toBe(true);
  });
});
