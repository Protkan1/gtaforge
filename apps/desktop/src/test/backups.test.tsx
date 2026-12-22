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
  which: "backups",
};

const storeInfo: BackupInfo = {
  path: "C:\\Users\\JDoe\\AppData\\Roaming\\app.gtaforge.desktop\\store",
  custom: false,
  files: 40,
  bytes: 5 * GB,
  free: 9 * GB,
  suggestion: null,
  moving: false,
  which: "store",
};

const plan: BackupMovePlan = {
  from: defaultInfo.path,
  to: "D:\\GTAForge Backups",
  files: 12,
  bytes: 3 * 1024 * 1024,
  free: 400 * GB,
  which: "backups",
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
  backupCleanupPlan: vi.fn(),
  backupCleanupRun: vi.fn(),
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
  api.backupInfo.mockImplementation((which?: string) =>
    Promise.resolve(which === "store" ? storeInfo : defaultInfo),
  );
});

async function backupsCard() {
  return within(await screen.findByTestId("backups-card"));
}

describe("game checks while loading", () => {
  it("shows a skeleton while the checks run, then the error if they fail", async () => {
    let fail: (e: unknown) => void = () => undefined;
    api.doctorRun.mockReturnValue(
      new Promise((_, reject) => {
        fail = reject;
      }),
    );
    renderAt("/doctor");
    expect(await screen.findByTestId("checks-loading")).toHaveTextContent(
      "Oyun kontrolleri yapılıyor…",
    );
    fail({ code: "E_INTERNAL", message: "boom" });
    await waitFor(() => {
      expect(screen.queryByTestId("checks-loading")).not.toBeInTheDocument();
    });
    expect(await screen.findByRole("alert")).toBeInTheDocument();
  });
});

describe("old backups (release blocker 38)", () => {
  const p = { files: 5300, bytes: 39 * GB, keptFiles: 46, keptBytes: 35 * 1024 * 1024 };

  it("says what goes, how much and that it is final before anything is deleted", async () => {
    api.backupCleanupPlan.mockResolvedValue(p);
    api.backupCleanupRun.mockResolvedValue(p);
    renderAt("/doctor");
    await screen.findByTestId("backups-path");
    fireEvent.click(await screen.findByRole("button", { name: "Eski yedekleri temizle…" }));
    const text = await screen.findByTestId("cleanup-dialog");
    expect(text).toHaveTextContent("5300 dosya silinecek, 39 GB yer açılacak");
    expect(text).toHaveTextContent("Kalacaklar: 46 dosya (35 MB)");
    expect(text).toHaveTextContent("geri alınamaz");
    fireEvent.click(screen.getByRole("button", { name: "Vazgeç" }));
    expect(screen.queryByTestId("cleanup-dialog")).toBeNull();
    expect(api.backupCleanupRun).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Eski yedekleri temizle…" }));
    fireEvent.click(await screen.findByRole("button", { name: "39 GB sil" }));
    expect(await screen.findByText("5300 eski yedek silindi, 39 GB yer açıldı.")).toBeVisible();
    expect(api.backupCleanupRun).toHaveBeenCalledWith(5300, 39 * GB);
  });

  it("asks nothing when there is nothing to delete", async () => {
    api.backupCleanupPlan.mockResolvedValue({ ...p, files: 0, bytes: 0 });
    renderAt("/settings");
    await screen.findByTestId("backups-path");
    fireEvent.click(screen.getByRole("button", { name: "Eski yedekleri temizle…" }));
    expect(await screen.findByText("Silinecek eski yedek yok.")).toBeInTheDocument();
    expect(screen.queryByTestId("cleanup-dialog")).toBeNull();
  });
});

describe("backup location", () => {
  it("shows where the backups are, their size and the free space", async () => {
    renderAt("/settings");
    expect(await screen.findByTestId("backups-path")).toHaveTextContent(defaultInfo.path);
    const card = await backupsCard();
    expect(card.getByText("(varsayılan)")).toBeInTheDocument();
    expect(card.getByText("3.0 MB (12 dosya)")).toBeInTheDocument();
    expect(card.getByText("3.0 GB")).toBeInTheDocument();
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
      expect(api.backupPlanMove).toHaveBeenCalledWith("D:\\GTAForge Backups", "backups");
    });
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/12 dosya \(3\.0 MB\)/)).toBeInTheDocument();
    expect(within(dialog).getByText(plan.from)).toBeInTheDocument();
    expect(within(dialog).getByText(/kurma ve kaldırma kilitlidir/)).toBeInTheDocument();
    expect(api.backupMove).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Taşı" }));
    await waitFor(() => {
      expect(api.backupMove).toHaveBeenCalledWith(plan.to, "backups");
    });
    expect(await screen.findByText(`Yedekler taşındı: ${plan.to}`)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByTestId("backups-path")).toHaveTextContent(plan.to);
  });

  it("a picked folder is checked first; a refusal moves nothing", async () => {
    api.backupInfo.mockImplementation((which?: string) =>
      Promise.resolve(
        which === "store" ? storeInfo : { ...defaultInfo, suggestion: null, free: 80 * GB },
      ),
    );
    api.backupPickFolder.mockRejectedValue({ code: "E_BACKUP_NO_SPACE", message: "E:\\" });
    renderAt("/settings");
    await screen.findByTestId("backups-path");
    fireEvent.click((await backupsCard()).getByRole("button", { name: "Konumu değiştir…" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Seçilen diskte yeterli yer yok");
    expect(api.backupMove).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("cancelling the folder picker changes nothing", async () => {
    api.backupPickFolder.mockResolvedValue(null);
    renderAt("/settings");
    await screen.findByTestId("backups-path");
    fireEvent.click((await backupsCard()).getByRole("button", { name: "Konumu değiştir…" }));
    await waitFor(() => {
      expect(api.backupPickFolder).toHaveBeenCalledWith("Yedekler için klasör seç", "backups");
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
    expect(await screen.findByTestId("backups-path")).toBeInTheDocument();
    expect(await screen.findByTestId("store-path")).toBeInTheDocument();
  });

  it("an interrupted move is shown and the change button is locked", async () => {
    api.backupInfo.mockImplementation((which?: string) =>
      Promise.resolve(which === "store" ? storeInfo : { ...defaultInfo, moving: true }),
    );
    renderAt("/settings");
    expect(await screen.findByText(/Yarım kalmış bir taşıma var/)).toBeInTheDocument();
    expect((await backupsCard()).getByRole("button", { name: "Konumu değiştir…" })).toBeDisabled();
  });
});

describe("store location", () => {
  it("shows the mod store and moves it like the backups", async () => {
    const storePlan: BackupMovePlan = {
      from: storeInfo.path,
      to: "D:\\GTAForge Mods",
      files: 40,
      bytes: 5 * GB,
      free: 400 * GB,
      which: "store",
    };
    api.backupPickFolder.mockResolvedValue(storePlan);
    api.backupMove.mockResolvedValue({ ...storeInfo, path: storePlan.to, custom: true });
    renderAt("/settings");
    expect(await screen.findByTestId("store-path")).toHaveTextContent(storeInfo.path);
    const card = within(screen.getByTestId("store-card"));
    expect(card.getByText("Mod deposu konumu")).toBeInTheDocument();
    expect(card.getByText("5.0 GB (40 dosya)")).toBeInTheDocument();
    fireEvent.click(card.getByRole("button", { name: "Konumu değiştir…" }));
    await waitFor(() => {
      expect(api.backupPickFolder).toHaveBeenCalledWith("Depo için klasör seç", "store");
    });
    expect(await screen.findByTestId("store-move-dialog")).toBeInTheDocument();
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).getByText(/40 dosya \(5\.0 GB\)/)).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "Taşı" }));
    await waitFor(() => {
      expect(api.backupMove).toHaveBeenCalledWith(storePlan.to, "store");
    });
    expect(await screen.findByText(`Depo taşındı: ${storePlan.to}`)).toBeInTheDocument();
    expect(screen.getByTestId("store-path")).toHaveTextContent(storePlan.to);
    expect(screen.getByTestId("backups-path")).toHaveTextContent(defaultInfo.path);
  });

  it("the Doctor offers to move the store when its disk is tight", async () => {
    api.doctorRun.mockResolvedValue({
      game: null,
      checks: [
        {
          id: "store",
          code: "tight",
          severity: "warning",
          params: { path: "C:\\S", size: "5 GB", freeGb: "9" },
          fix: "changeStoreLocation",
        },
      ],
    });
    renderAt("/doctor");
    expect(await screen.findByText(/Depo diskinde yer az \(9 GB boş\)/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Depo konumunu değiştir" })).toBeInTheDocument();
  });
});
