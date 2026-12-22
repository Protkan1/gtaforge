import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { SupportReportButton } from "@/components/SupportReportButton";
import type { SupportReport } from "@/lib/api";
import { makeQueryClient } from "@/lib/queryClient";

const api = vi.hoisted(() => ({ supportReport: vi.fn() }));
vi.mock("@/lib/api", async (original) => ({
  ...(await original<typeof import("@/lib/api")>()),
  api,
}));

const report: SupportReport = {
  appVersion: "0.1.5",
  build: 3889,
  exeVersion: "1.0.3889.0",
  store: "epic",
  disk: "external",
  deps: [
    { name: "LML", state: "installed", version: "0.10" },
    { name: "Heap Adjuster", state: "missing", version: null },
  ],
  mods: [
    { name: "Audi A6", enabled: true },
    { name: "Old car", enabled: false },
  ],
};

it("copies the report and shows the same text", async () => {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.assign(navigator, { clipboard: { writeText } });
  api.supportReport.mockResolvedValue(report);
  render(
    <QueryClientProvider client={makeQueryClient()}>
      <SupportReportButton />
    </QueryClientProvider>,
  );
  const button = screen.getByRole("button", { name: "Sorun raporunu kopyala" });
  fireEvent.click(button);
  const want = [
    "GTAForge 0.1.5",
    "Oyun sürümü: 3889 (1.0.3889.0)",
    "Mağaza: Epic Games",
    "Oyunun diski: harici",
    "",
    "Bağımlılıklar:",
    "- LML: Kurulu (0.10)",
    "- Heap Adjuster: Eksik",
    "",
    "Açık modlar (1):",
    "- Audi A6",
    "",
    "Kapalı modlar (1):",
    "- Old car",
  ].join("\n");
  expect((await screen.findByTestId("support-report")).textContent).toBe(want);
  expect(writeText).toHaveBeenCalledWith(want);
  expect(screen.getByText(/Rapor panoya kopyalandı/)).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Tamam" }));
  writeText.mockRejectedValue(new Error("no"));
  api.supportReport.mockResolvedValue({ ...report, store: null, build: null, mods: [] });
  fireEvent.click(button);
  expect(await screen.findByText(/Panoya kopyalanamadı/)).toBeInTheDocument();
  expect(screen.getByTestId("support-report")).toHaveTextContent("Mağaza: bilinmiyor");
});
