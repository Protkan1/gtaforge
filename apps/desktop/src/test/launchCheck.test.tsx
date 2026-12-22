import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { LaunchCheckBanner } from "@/components/LaunchCheckBanner";
import { LaunchCheckCard } from "@/components/LaunchCheckCard";
import type { LaunchCheck } from "@/lib/api";
import { makeQueryClient } from "@/lib/queryClient";

const api = vi.hoisted(() => ({
  launchCheckState: vi.fn(),
  launchCheckNext: vi.fn(),
  launchCheckOpened: vi.fn(),
  launchCheckStop: vi.fn(),
}));
vi.mock("@/lib/api", async (original) => ({
  ...(await original<typeof import("@/lib/api")>()),
  api,
}));

const idle: LaunchCheck = { off: [], outcome: null, waiting: false, error: null };
const shvdn = { layer: "shvdn" as const, files: ["ScriptHookVDotNet.asi"] };
const asi = { layer: "asi" as const, files: ["Menyoo.asi"] };

function show() {
  render(
    <QueryClientProvider client={makeQueryClient()}>
      <MemoryRouter>
        <LaunchCheckBanner />
        <LaunchCheckCard />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}
const click = async (name: string) => {
  fireEvent.click(await screen.findByRole("button", { name }));
};

beforeEach(() => {
  vi.clearAllMocks();
  api.launchCheckState.mockResolvedValue(idle);
});

it("asks after each group and names the one that was off last", async () => {
  show();
  expect(await screen.findByRole("button", { name: "Başla" })).toBeInTheDocument();
  expect(screen.queryByTestId("launch-check-banner")).toBeNull();
  api.launchCheckNext.mockResolvedValueOnce({ ...idle, off: [shvdn] });
  await click("Başla");
  expect(
    await screen.findByText("Geçici olarak kapatıldı: ScriptHookVDotNet."),
  ).toBeInTheDocument();
  expect(screen.getByTestId("launch-check-banner")).toBeInTheDocument();

  api.launchCheckNext.mockRejectedValueOnce({ code: "E_GAME_RUNNING", message: "x" });
  await click("Hayır, açılmadı");
  expect(await screen.findByText(/Önce oyunu kapat/)).toHaveAttribute("role", "alert");
  api.launchCheckNext.mockResolvedValueOnce({ ...idle, off: [shvdn, asi] });
  await click("Hayır, açılmadı");
  expect(await screen.findByText(/kapatıldı: diğer ASI eklentileri/)).toBeInTheDocument();

  api.launchCheckOpened.mockResolvedValueOnce({
    ...idle,
    outcome: { culprit: asi },
    waiting: true,
  });
  await click("Evet, açıldı");
  expect(await screen.findByText(/burada: diğer ASI eklentileri/)).toBeInTheDocument();
  expect(screen.getByText("Menyoo.asi")).toBeInTheDocument();
  expect(screen.queryByText(/Her şey eski hâline döndü/)).toBeNull();
  expect(screen.queryByRole("button", { name: "Yeniden dene" })).toBeNull();

  api.launchCheckStop.mockResolvedValueOnce(idle);
  await click("Tamam");
  expect(await screen.findByRole("button", { name: "Başla" })).toBeInTheDocument();
});

it("says so when no group is to blame, and when putting back failed", async () => {
  api.launchCheckState.mockResolvedValue({ ...idle, outcome: { culprit: null } });
  show();
  expect(await screen.findByText(/Hepsi kapalıyken de/)).toBeInTheDocument();
  expect(screen.getByText(/Her şey eski hâline döndü/)).toBeInTheDocument();
});

it("tools left off by a closed program are said and put back later", async () => {
  api.launchCheckState.mockResolvedValue({ ...idle, waiting: true, error: "E_IO" });
  show();
  expect(await screen.findByTestId("launch-check-banner")).toHaveTextContent("Oyunu kapatınca");
  expect(screen.getByRole("alert")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Başla" })).toBeNull();
  api.launchCheckState.mockResolvedValue(idle);
  await waitFor(
    () => {
      expect(screen.queryByTestId("launch-check-banner")).toBeNull();
    },
    { timeout: 5000 },
  );
});
