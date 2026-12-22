import { QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { AppUpdateBanner } from "@/components/AppUpdateBanner";
import { makeQueryClient } from "@/lib/queryClient";
import { useInstallSession } from "@/store/installSession";
import "@/i18n";

const api = vi.hoisted(() => ({ appUpdateCheck: vi.fn(), appUpdateInstall: vi.fn() }));
vi.mock("@/lib/api", async (orig) => {
  const real = await orig<typeof import("@/lib/api")>();
  return { ...real, api: { ...real.api, ...api } };
});

function show() {
  render(
    <QueryClientProvider client={makeQueryClient()}>
      <AppUpdateBanner />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  useInstallSession.setState({ analyzing: false, installing: false });
});

it("installs only after the user agrees and shows why it could not", async () => {
  api.appUpdateCheck.mockResolvedValue({ version: "9.9.9", notes: null });
  api.appUpdateInstall.mockRejectedValue({ code: "E_GAME_RUNNING", message: "GTA5.exe" });
  show();
  expect(await screen.findByText(/9\.9\.9/)).toBeInTheDocument();
  expect(api.appUpdateInstall).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Güncelle" }));
  expect(await screen.findByText(/Oyun çalışıyor/)).toBeInTheDocument();
  expect(api.appUpdateInstall.mock.calls[0]?.[0]).toBe("9.9.9");
});

it("stays quiet offline and when nothing is new", async () => {
  for (const answer of [() => Promise.reject(new Error("offline")), () => Promise.resolve(null)]) {
    api.appUpdateCheck.mockReset().mockImplementation(answer);
    show();
    await waitFor(() => {
      expect(api.appUpdateCheck).toHaveBeenCalledTimes(1);
    });
    expect(screen.queryByRole("status")).toBeNull();
  }
});

it("waits while an analysis or install runs, and can be put off", async () => {
  api.appUpdateCheck.mockResolvedValue({ version: "9.9.9", notes: null });
  show();
  await screen.findByRole("status");
  act(() => {
    useInstallSession.setState({ installing: true });
  });
  expect(screen.queryByRole("status")).toBeNull();
  act(() => {
    useInstallSession.setState({ installing: false });
  });
  fireEvent.click(screen.getByRole("button", { name: "Sonra" }));
  expect(screen.queryByRole("status")).toBeNull();
});
