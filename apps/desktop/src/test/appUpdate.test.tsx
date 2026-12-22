import { QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { makeQueryClient } from "@/lib/queryClient";
import { routes } from "@/router";
import { resetAppUpdate } from "@/store/appUpdate";
import { useInstallSession } from "@/store/installSession";

const api = vi.hoisted(() => ({
  appUpdateSettings: vi.fn(),
  appUpdateSetAuto: vi.fn(),
  appUpdateCheck: vi.fn(),
  appUpdateDownload: vi.fn(),
  appUpdateInstall: vi.fn(),
  firstRunCheck: vi.fn(),
  launchCheckState: vi.fn(),
}));
vi.mock("@/lib/api", async (orig) => {
  const real = await orig<typeof import("@/lib/api")>();
  return { ...real, api: { ...real.api, ...api } };
});

const found = {
  kind: "found",
  update: { version: "9.9.9", news: { tr: ["Daha hızlı"], en: ["Faster"] } },
};
const settings = { version: "0.1.5", supported: true, auto: true, checkedAt: null };
const idle = { off: [], outcome: null, waiting: false, error: null };
const WINDOW = "GTAForge 9.9.9 hazır";

function show(path = "/about") {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <QueryClientProvider client={makeQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return router;
}
const opened = () => screen.findByRole("dialog", { name: WINDOW }, { timeout: 3000 });
/** Longer than the window needs to come up. */
const pause = () => act(() => new Promise((r) => setTimeout(r, 1200)));
const press = (name: string) => {
  fireEvent.click(screen.getByRole("button", { name }));
};

beforeEach(() => {
  vi.resetAllMocks();
  resetAppUpdate();
  useInstallSession.getState().reset();
  api.appUpdateSettings.mockResolvedValue(settings);
  api.appUpdateCheck.mockResolvedValue(found);
  api.appUpdateDownload.mockResolvedValue(null);
  api.firstRunCheck.mockResolvedValue({ showDependencies: false, hasGame: true });
  api.launchCheckState.mockResolvedValue(idle);
});

it("shows the window once it is downloaded and installs only on the button", async () => {
  let done: (v: null) => void = () => undefined;
  api.appUpdateDownload.mockReturnValue(new Promise<null>((r) => (done = r)));
  api.appUpdateInstall.mockRejectedValue({ code: "E_GAME_RUNNING", message: "GTA5.exe" });
  show();
  await waitFor(() => {
    expect(api.appUpdateDownload).toHaveBeenCalledWith("9.9.9", "tr");
  });
  expect(api.appUpdateCheck).toHaveBeenCalledWith(false);
  await pause();
  expect(screen.queryByRole("dialog")).toBeNull();
  done(null);
  expect(await opened()).toHaveTextContent("Daha hızlı");
  expect(api.appUpdateInstall).not.toHaveBeenCalled();
  press("Güncelle ve yeniden başlat");
  expect(await screen.findByText("Oyun açık. Önce oyunu kapat.")).toBeInTheDocument();
  expect(api.appUpdateInstall.mock.calls[0]?.[0]).toBe("9.9.9");
});

it("stays closed after Sonra; the settings keep a mark and the way back", async () => {
  const router = show();
  await opened();
  press("Sonra");
  expect(screen.queryByRole("dialog")).toBeNull();
  await act(() => router.navigate("/settings"));
  await pause();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByRole("img", { name: "Yeni sürüm hazır" })).toBeInTheDocument();
  press("Güncelle…");
  await opened();
});

it.each(["off", "upToDate", "offline", "failed"])("says nothing by itself: %s", async (kind) => {
  api.appUpdateCheck.mockResolvedValue({ kind });
  show("/settings");
  await pause();
  expect(api.appUpdateDownload).not.toHaveBeenCalled();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.queryByText(/Güncelsin|ulaşılamadı|alınamadı/)).toBeNull();
});

it("waits for an install, the first-run guide, the start helper and other windows", async () => {
  useInstallSession.setState({ installing: true });
  const router = show();
  await pause();
  expect(screen.queryByRole("dialog")).toBeNull();
  await act(() => router.navigate("/setup"));
  act(() => {
    useInstallSession.setState({ installing: false });
  });
  await pause();
  expect(screen.queryByRole("dialog")).toBeNull();
  const other = document.createElement("div");
  other.setAttribute("role", "dialog");
  document.body.append(other);
  await act(() => router.navigate("/about"));
  await pause();
  expect(screen.queryByRole("dialog", { name: WINDOW })).toBeNull();
  other.remove();
  await opened();
});

it("waits while tools are off for the start helper", async () => {
  api.launchCheckState.mockResolvedValue({ ...idle, off: [{ layer: "asi", files: ["a.asi"] }] });
  show();
  await pause();
  expect(screen.queryByRole("dialog", { name: WINDOW })).toBeNull();
});

it("answers the button in the settings in plain words", async () => {
  api.appUpdateSettings.mockResolvedValue({ ...settings, auto: false, checkedAt: 1_700_000_000 });
  api.appUpdateCheck.mockResolvedValue({ kind: "off" });
  show("/settings");
  expect(await screen.findByText(/2023/)).toBeInTheDocument();
  expect(screen.getByRole("checkbox", { name: "Otomatik güncelleme" })).not.toBeChecked();
  for (const [kind, text] of [
    ["upToDate", "Güncelsin."],
    ["offline", /İnternete ulaşılamadı/],
    ["failed", /Güncelleme alınamadı/],
  ] as const) {
    api.appUpdateCheck.mockResolvedValue({ kind });
    press("Güncellemeleri denetle");
    expect(await screen.findByText(text)).toBeInTheDocument();
  }
  expect(api.appUpdateCheck).toHaveBeenLastCalledWith(true);
  // Automatic is off: the download waits for a second button.
  api.appUpdateCheck.mockResolvedValue(found);
  press("Güncellemeleri denetle");
  expect(await screen.findByText("Yeni sürüm var: 9.9.9")).toBeInTheDocument();
  expect(api.appUpdateDownload).not.toHaveBeenCalled();
  press("İndir");
  await opened();
});

it("saves the switch", async () => {
  api.appUpdateCheck.mockResolvedValue({ kind: "upToDate" });
  api.appUpdateSetAuto.mockResolvedValue({ ...settings, auto: false });
  show("/settings");
  const box = await screen.findByRole("checkbox", { name: "Otomatik güncelleme" });
  await waitFor(() => {
    expect(box).toBeEnabled();
  });
  expect(box).toBeChecked();
  fireEvent.click(box);
  await waitFor(() => {
    expect(box).not.toBeChecked();
  });
  expect(api.appUpdateSetAuto.mock.calls[0]?.[0]).toBe(false);
});
