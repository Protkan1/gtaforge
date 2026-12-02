import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import type { BackupInfo, BackupMovePlan } from "@/lib/api";
import { makeQueryClient } from "@/lib/queryClient";
import { routes } from "@/router";

const GB = 1024 * 1024 * 1024;

const defaultInfo: BackupInfo = {
  path: "C:\\Users\\JDoe\\AppData\\Roaming\\app.gtaforge.desktop\\backups",
  custom: false,
  files: 12,
  bytes: 3 * 1024 * 1024,
  free: 3 * GB,
  suggestion: "D:\\GTAForge Backups",
  moving: false,
};

const plan: BackupMovePlan = {
  from: defaultInfo.path,
  to: "D:\\GTAForge Backups",
  files: 12,
  bytes: 3 * 1024 * 1024,
  free: 400 * GB,
};

const api = vi.hoisted(() => ({
  systemInfo: vi.fn(),
  firstRunCheck: vi.fn(),
  doctorRun: vi.fn(),
  doctorOrphans: vi.fn(),
  detectGames: vi.fn(),
  depsStatus: vi.fn(),
  limitsSetting: vi.fn(),
  backupInfo: vi.fn(),
  backupPickFolder: vi.fn(),
  backupPlanMove: vi.fn(),
  backupMove: vi.fn(),
  onBackupProgress: vi.fn<(h: unknown) => Promise<() => void>>(() =>
    Promise.resolve(() => undefined),
  ),
  onModsProgress: vi.fn<(h: unknown) => Promise<() => void>>(() =>
    Promise.resolve(() => undefined),
  ),
  modsCurrent: vi.fn(() => Promise.resolve(null)),
  modsPending: vi.fn(() => Promise.resolve([])),
}));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return { ...actual, api };
});

function renderAt(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <QueryClientProvider client={makeQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  api.systemInfo.mockResolvedValue({
    appVersion: "0.1.0",
    coreVersion: "0.1.0",
    rpfVersion: "0.1.0",
    rpfCapabilities: {
      readOpen: false,
      writeOpen: false,
      readEncrypted: false,
      writeEncrypted: false,
    },
    game: null,
    buildChange: null,
  });
  api.firstRunCheck.mockResolvedValue({
    hasGame: true,
    missingRequired: [],
    showDependencies: false,
  });
  api.limitsSetting.mockResolvedValue({ managed: true });
  api.doctorRun.mockResolvedValue({ game: null, checks: [] });
  api.backupInfo.mockResolvedValue(defaultInfo);
});

describe("backup location", () => {
  it("shows where the backups are, their size and the free space", async () => {
    renderAt("/settings");
    expect(await screen.findByTestId("backup-path")).toHaveTextContent(defaultInfo.path);
    expect(screen.getByText("(varsayılan)")).toBeInTheDocument();
    expect(screen.getByText("3.0 MB (12 dosya)")).toBeInTheDocument();
    expect(screen.getByText("3.0 GB")).toBeInTheDocument();
  });

  it("suggests a roomier disk and moves there after confirmation", async () => {
    api.backupPlanMove.mockResolvedValue(plan);
    api.backupMove.mockResolvedValue({
      ...defaultInfo,
      path: plan.to,
      custom: true,
      free: 400 * GB,
      suggestion: null,
    });
    renderAt("/settings");
    expect(await screen.findByText(/Daha çok boş yeri olan bir disk var/)).toHaveTextContent(
      "D:\\GTAForge Backups",
    );
    fireEvent.click(screen.getByRole("button", { name: "Oraya taşı" }));
    await waitFor(() => {
      expect(api.backupPlanMove).toHaveBeenCalledWith("D:\\GTAForge Backups");
    });
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/12 dosya \(3\.0 MB\)/)).toBeInTheDocument();
    expect(within(dialog).getByText(plan.from)).toBeInTheDocument();
    expect(within(dialog).getByText(/kurma ve kaldırma kilitlidir/)).toBeInTheDocument();
    expect(api.backupMove).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Taşı" }));
    await waitFor(() => {
      expect(api.backupMove).toHaveBeenCalledWith(plan.to);
    });
    expect(await screen.findByText(`Yedekler taşındı: ${plan.to}`)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByTestId("backup-path")).toHaveTextContent(plan.to);
  });

  it("a picked folder is checked first; a refusal moves nothing", async () => {
    api.backupInfo.mockResolvedValue({ ...defaultInfo, suggestion: null, free: 80 * GB });
    api.backupPickFolder.mockRejectedValue({ code: "E_BACKUP_NO_SPACE", message: "E:\\" });
    renderAt("/settings");
    await screen.findByTestId("backup-path");
    fireEvent.click(screen.getByRole("button", { name: "Konumu değiştir…" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Seçilen diskte yeterli yer yok");
    expect(api.backupMove).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("cancelling the folder picker changes nothing", async () => {
    api.backupPickFolder.mockResolvedValue(null);
    renderAt("/settings");
    await screen.findByTestId("backup-path");
    fireEvent.click(screen.getByRole("button", { name: "Konumu değiştir…" }));
    await waitFor(() => {
      expect(api.backupPickFolder).toHaveBeenCalledWith("Yedekler için klasör seç");
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("the Doctor warns about the backup disk and offers the change", async () => {
    api.doctorRun.mockResolvedValue({
      game: null,
      checks: [
        {
          id: "backups",
          code: "tight",
          severity: "warning",
          params: { path: "D:\\B", size: "3 MB", freeGb: "5" },
          fix: "changeBackupLocation",
        },
      ],
    });
    renderAt("/doctor");
    expect(await screen.findByText(/Yedek diskinde yer az \(5 GB boş\)/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Yedek konumunu değiştir" })).toBeInTheDocument();
    // The card itself is on the Doctor page too.
    expect(await screen.findByTestId("backup-path")).toBeInTheDocument();
  });

  it("an interrupted move is shown and the change button is locked", async () => {
    api.backupInfo.mockResolvedValue({ ...defaultInfo, moving: true });
    renderAt("/settings");
    expect(await screen.findByText(/Yarım kalmış bir taşıma var/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Konumu değiştir…" })).toBeDisabled();
  });
});
