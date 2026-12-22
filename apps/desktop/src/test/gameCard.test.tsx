import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { GameCard } from "@/components/GameCard";
import type { GameInstall, GameSearch } from "@/lib/api";
import { makeQueryClient } from "@/lib/queryClient";

const api = vi.hoisted(() => ({
  systemInfo: vi.fn(),
  detectGames: vi.fn(),
  cancelDetectGames: vi.fn(),
  selectGame: vi.fn(),
  pickGameFolder: vi.fn(),
}));
vi.mock("@/lib/api", async (original) => ({
  ...(await original<typeof import("@/lib/api")>()),
  api,
}));

const nothing: GameSearch = { games: [], offline: [], slow: [], cancelled: false };
const game = (root: string, over: Partial<GameInstall> = {}): GameInstall => ({
  root,
  edition: "legacy",
  sources: ["epic"],
  exeVersion: null,
  build: 3889,
  ...over,
});

function show() {
  render(
    <QueryClientProvider client={makeQueryClient()}>
      <GameCard />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  api.systemInfo.mockResolvedValue({ game: null, unreachableGame: null });
  api.pickGameFolder.mockResolvedValue(null);
  api.selectGame.mockResolvedValue(null);
  api.cancelDetectGames.mockResolvedValue(null);
});

it("lists several installs with their store; only Legacy can be chosen", async () => {
  api.detectGames.mockResolvedValue({
    ...nothing,
    games: [
      game("X:\\Epic Games\\GTAV"),
      game("Y:\\Steam\\GTA", { sources: ["steam"] }),
      game("Y:\\Steam\\GTAE", { sources: ["steam"], edition: "enhanced", build: 1158 }),
    ],
  });
  show();
  fireEvent.click(await screen.findByRole("button", { name: "Kurulumları bul" }));
  expect(await screen.findByText("Epic Games")).toBeInTheDocument();
  const use = screen.getAllByRole("button", { name: "Bunu kullan" });
  expect(use).toHaveLength(3);
  expect(use[2]).toBeDisabled();
  if (use[1]) fireEvent.click(use[1]);
  await waitFor(() => {
    expect(api.selectGame).toHaveBeenCalledWith("Y:\\Steam\\GTA");
  });
});

it("a search can be cancelled and says when nothing was found", async () => {
  let end: (r: GameSearch) => void = () => undefined;
  api.detectGames.mockImplementation(
    () =>
      new Promise<GameSearch>((r) => {
        end = r;
      }),
  );
  show();
  fireEvent.click(await screen.findByRole("button", { name: "Kurulumları bul" }));
  fireEvent.click(await screen.findByRole("button", { name: "İptal" }));
  expect(api.cancelDetectGames).toHaveBeenCalled();
  end({ ...nothing, cancelled: true });
  expect(await screen.findByText("Arama iptal edildi.")).toBeInTheDocument();

  api.detectGames.mockResolvedValue({
    ...nothing,
    offline: [{ root: "Z:\\GTAV", source: "epic" }],
    slow: ["Y:\\"],
  });
  fireEvent.click(screen.getByRole("button", { name: "Kurulumları bul" }));
  expect(await screen.findByText("Oyunu bulamadım, klasörü sen seç.")).toBeInTheDocument();
  expect(screen.getByTestId("game-search")).toHaveTextContent("o disk takılı değil: Z:\\GTAV");
  expect(screen.getByTestId("game-search")).toHaveTextContent("zamanında cevap vermedi: Y:\\");
  const picks = screen.getAllByRole("button", { name: "Klasör seç…" });
  if (picks[1]) fireEvent.click(picks[1]);
  await waitFor(() => {
    expect(api.pickGameFolder).toHaveBeenCalled();
  });
});

it("a missing game disk is said plainly and can be tried again", async () => {
  api.systemInfo.mockResolvedValue({
    game: null,
    unreachableGame: { root: "Z:\\GTAV", diskMissing: true },
  });
  show();
  const box = await screen.findByTestId("game-unreachable");
  expect(box).toHaveTextContent("Oyunun diski takılı değil, takıp yeniden dene.");
  api.systemInfo.mockResolvedValue({ game: game("Z:\\GTAV"), unreachableGame: null });
  fireEvent.click(screen.getByRole("button", { name: "Yeniden dene" }));
  expect(await screen.findByText("Build 3889")).toBeInTheDocument();
  expect(screen.queryByTestId("game-unreachable")).toBeNull();
});
