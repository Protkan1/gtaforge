import { QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import type { DepStatus, Preview } from "@/lib/api";
import { makeQueryClient } from "@/lib/queryClient";
import { routes } from "@/router";

const base: Omit<DepStatus, "id" | "name" | "requirement" | "state"> = {
  requirementNote: "",
  officialPage: "https://example.invalid",
  installKind: "copyFiles",
  reasons: [],
  detectedFiles: [],
  installedVersion: null,
  installedByGtaforge: false,
  latestVersion: "1.0",
  canDownload: false,
  canInstallFromFile: false,
  canUninstall: false,
  manualGuide: false,
  privacyNote: false,
};

const statuses: DepStatus[] = [
  {
    ...base,
    id: "asi-loader",
    name: "Ultimate ASI Loader",
    requirement: "required",
    state: "missing",
    canDownload: true,
  },
  {
    ...base,
    id: "packfile-limit-adjuster",
    name: "Packfile Limit Adjuster",
    requirement: "required",
    state: "unverified",
    reasons: ["buildNotListed"],
    detectedFiles: ["PackfileLimitAdjuster.asi"],
    canInstallFromFile: true,
  },
  {
    ...base,
    id: "shvdn",
    name: "ScriptHookVDotNet",
    requirement: "optional",
    state: "incompatible",
    reasons: ["shvdnTooOld"],
  },
];

const preview: Preview = {
  depId: "asi-loader",
  version: "10.0.5",
  sha256: "0".repeat(64),
  items: [{ path: "dinput8.dll", replaces: true }],
  runsInstaller: false,
};

const api = vi.hoisted(() => ({
  systemInfo: vi.fn(),
  firstRunCheck: vi.fn(),
  depsStatus: vi.fn(),
  depsDownload: vi.fn(),
  depsConfirmInstall: vi.fn(),
  depsCancel: vi.fn(),
  depsOpenPage: vi.fn(),
  openGameFolder: vi.fn(),
  depsPickFile: vi.fn(),
  depsUninstall: vi.fn(),
  dismissDepsPrompt: vi.fn(),
  modsAnalyze: vi.fn(),
  depsInstallDropped: vi.fn(),
  doctorRun: vi.fn(),
  doctorOrphans: vi.fn(),
  doctorCleanOrphans: vi.fn(),
  limitsSetting: vi.fn(),
  limitsSetManaged: vi.fn(),
  detectGames: vi.fn(),
  ackBuildChange: vi.fn(),
  reshadeMoveToAsi: vi.fn(),
  enhancedLoaderAside: vi.fn(),
  gameconfigFixPreview: vi.fn(),
  gameconfigFix: vi.fn(),
  gameconfigFixUndo: vi.fn(),
  runtimeOpenPage: vi.fn(),
  enhancedLoaderRestore: vi.fn(),
  reshadeAutoFix: vi.fn(),
  reshadeAutoSetting: vi.fn(),
  reshadeSetAuto: vi.fn(),
  onDownloadProgress: vi.fn(() => Promise.resolve(() => undefined)),
  onInstallProgress: vi.fn<(h: unknown) => Promise<() => void>>(() =>
    Promise.resolve(() => undefined),
  ),
  onModsProgress: vi.fn<(h: unknown) => Promise<() => void>>(() =>
    Promise.resolve(() => undefined),
  ),
  modsCancel: vi.fn(),
  modsCurrent: vi.fn(() => Promise.resolve(null)),
  modsPending: vi.fn(() => Promise.resolve([])),
}));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return { ...actual, api };
});

const drop = vi.hoisted(() => ({ on: vi.fn<(paths: string[]) => void>() }));
vi.mock("@/lib/useFileDrop", () => ({
  useFileDrop: (on: (p: string[]) => void) => {
    drop.on = vi.fn(on);
    return { dragging: false, drops: 0 };
  },
}));

function renderAt(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <QueryClientProvider client={makeQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return router;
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
    game: {
      root: "C:\\Games\\GTAV",
      edition: "legacy",
      sources: ["steam"],
      exeVersion: null,
      build: 3889,
    },
    buildChange: null,
  });
  api.firstRunCheck.mockResolvedValue({
    hasGame: true,
    missingRequired: [],
    showDependencies: false,
  });
  api.depsStatus.mockResolvedValue(statuses);
  api.doctorRun.mockResolvedValue({ game: null, checks: [] });
});

describe("dependencies tab", () => {
  it("lists every dependency with purpose, requirement and state", async () => {
    renderAt("/doctor?tab=deps");
    const row = await screen.findByText("Ultimate ASI Loader");
    const li = row.closest("li");
    expect(li).not.toBeNull();
    const scope = within(li as HTMLElement);
    expect(scope.getByText("Zorunlu")).toBeInTheDocument();
    expect(scope.getByText("Eksik")).toBeInTheDocument();
    expect(scope.getByText(/\.asi eklentilerinin/)).toBeInTheDocument();
    expect(screen.getByText("Bu build ile uyumsuz")).toBeInTheDocument();
    expect(screen.getByText("Doğrulanamadı")).toBeInTheDocument();
    expect(screen.getByText(/desteklenen sürümler arasında listelemiyor/)).toBeInTheDocument();
  });

  it("only offers Download where allowed, and always offers the official page", async () => {
    renderAt("/doctor?tab=deps");
    await screen.findByText("Ultimate ASI Loader");
    expect(screen.getAllByRole("button", { name: "İndir" })).toHaveLength(1);
    expect(screen.getAllByRole("button", { name: "Resmî sayfayı aç" })).toHaveLength(3);
    // The only dependency that could take a file is already installed.
    expect(
      screen.queryByRole("button", { name: "İndirdiğim dosyayı seç…" }),
    ).not.toBeInTheDocument();
  });

  it("an installed, current dependency offers no download or file button", async () => {
    api.depsStatus.mockResolvedValue(
      statuses.map((d) =>
        d.id === "asi-loader" ? { ...d, state: "installed" as const, canUninstall: true } : d,
      ),
    );
    renderAt("/doctor?tab=deps");
    const row = (await screen.findByText("Ultimate ASI Loader")).closest("li");
    if (!row) throw new Error("row");
    expect(within(row).queryByRole("button", { name: "İndir" })).not.toBeInTheDocument();
    expect(
      within(row).queryByRole("button", { name: "İndirdiğim dosyayı seç…" }),
    ).not.toBeInTheDocument();
    expect(within(row).getByRole("button", { name: "Kaldır" })).toBeInTheDocument();
  });

  it("download → verified preview → confirm installs", async () => {
    api.depsDownload.mockResolvedValue(preview);
    api.depsConfirmInstall.mockResolvedValue({ txId: "tx1", launchedInstaller: false });
    renderAt("/doctor?tab=deps");
    fireEvent.click(await screen.findByRole("button", { name: "İndir" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("dinput8.dll")).toBeInTheDocument();
    expect(within(dialog).getByText(/değiştirilecek/)).toBeInTheDocument();
    expect(within(dialog).getByText(/hash'i resmî sürümle eşleşti/)).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "Kur" }));
    await waitFor(() => {
      expect(api.depsConfirmInstall).toHaveBeenCalledWith("asi-loader");
    });
    expect(await screen.findByText("Ultimate ASI Loader kuruldu.")).toBeInTheDocument();
  });

  it("a refused direct download falls back to the official page", async () => {
    api.depsDownload.mockRejectedValue({ code: "E_DL_HOTLINK", message: "html" });
    api.depsOpenPage.mockResolvedValue(null);
    renderAt("/doctor?tab=deps");
    fireEvent.click(await screen.findByRole("button", { name: "İndir" }));
    await waitFor(() => {
      expect(api.depsOpenPage).toHaveBeenCalledWith("asi-loader");
    });
    expect(await screen.findByRole("alert")).toHaveTextContent("Resmî sayfayı aç");
  });

  it("a hash mismatch is shown and nothing is installed", async () => {
    api.depsPickFile.mockRejectedValue({ code: "E_HASH_MISMATCH", message: "x" });
    api.depsStatus.mockResolvedValue(
      statuses.map((d) =>
        d.id === "packfile-limit-adjuster" ? { ...d, state: "missing" as const } : d,
      ),
    );
    renderAt("/doctor?tab=deps");
    fireEvent.click(await screen.findByRole("button", { name: "İndirdiğim dosyayı seç…" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("hash farklı");
    expect(api.depsConfirmInstall).not.toHaveBeenCalled();
  });
});

describe("LML (dropped on the Install screen)", () => {
  const lml: DepStatus = {
    ...base,
    id: "lml",
    name: "Lenny's Mod Loader (LML)",
    requirement: "required",
    state: "missing",
    installKind: "pageOnly",
    dropInstall: true,
    manualGuide: true,
    privacyNote: true,
  };

  it("shows the drop guide, the privacy note and an open-folder button, but no download", async () => {
    api.depsStatus.mockResolvedValue([lml]);
    api.openGameFolder.mockResolvedValue(null);
    renderAt("/doctor?tab=deps");
    const guide = await screen.findByTestId("guide-lml");
    expect(within(guide).getAllByRole("listitem")).toHaveLength(4);
    expect(within(guide).getByText(/zip'i açmadan Kurulum ekranına bırak/)).toBeInTheDocument();
    expect(screen.getByTestId("privacy-lml")).toHaveTextContent(
      "LML, lisans doğrulaması için sistem verisi gönderebilir (LML lisansına göre).",
    );
    expect(screen.queryByRole("button", { name: "İndir" })).toBeNull();
    expect(screen.queryByRole("button", { name: "İndirdiğim dosyayı seç…" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Oyun klasörünü aç" }));
    await waitFor(() => {
      expect(api.openGameFolder).toHaveBeenCalled();
    });
  });

  it("hides the guide once LML is installed but keeps the privacy note", async () => {
    api.depsStatus.mockResolvedValue([{ ...lml, state: "installed", detectedFiles: ["vfs.dll"] }]);
    renderAt("/doctor?tab=deps");
    expect(await screen.findByTestId("privacy-lml")).toBeInTheDocument();
    expect(screen.queryByTestId("guide-lml")).toBeNull();
  });
});

describe("RAGE Plugin Hook, LSPDFR, ELS (A120, A124)", () => {
  const page = (id: string, name: string): DepStatus => ({
    ...base,
    id,
    name,
    requirement: "optional",
    state: "missing",
    installKind: "pageOnly",
  });

  it("shows the BattlEye note on RPH and LSPDFR only, and never a download", async () => {
    api.depsStatus.mockResolvedValue([
      page("ragepluginhook", "RAGE Plugin Hook"),
      page("lspdfr", "LSPD First Response (LSPDFR)"),
      page("els", "Emergency Lighting System (ELS)"),
    ]);
    renderAt("/doctor?tab=deps");
    expect(await screen.findByTestId("battleye-lspdfr")).toHaveTextContent(
      "BattlEye açıkken çalışmaz",
    );
    expect(screen.getByTestId("battleye-ragepluginhook")).toBeInTheDocument();
    expect(screen.queryByTestId("battleye-els")).toBeNull();
    expect(screen.getByTestId("els-note")).toHaveTextContent("ışıkları yakamıyor");
    expect(screen.getByText(/Callout paketleri bunu ister/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "İndir" })).toBeNull();
  });
});

describe("first run", () => {
  it("opens the guide when required dependencies are missing", async () => {
    api.firstRunCheck.mockResolvedValue({
      hasGame: true,
      missingRequired: ["lml"],
      showDependencies: true,
    });
    const router = renderAt("/");
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/setup");
    });
    expect(await screen.findByTestId("setup-game")).toBeInTheDocument();
    // "Skip" does not ask again.
    api.dismissDepsPrompt.mockResolvedValue(null);
    fireEvent.click(screen.getByRole("button", { name: "Şimdilik atla" }));
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/");
    });
    expect(api.dismissDepsPrompt).toHaveBeenCalled();
  });

  it("without a game, the guide waits at the first step", async () => {
    api.systemInfo.mockResolvedValue({ game: null, buildChange: null });
    renderAt("/setup");
    await screen.findByTestId("setup-game");
    expect(screen.getByRole("button", { name: "Devam" })).toBeDisabled();
    expect(api.depsStatus).not.toHaveBeenCalled();
  });

  it("goes through the missing dependencies one by one, and takes the dropped zip", async () => {
    const dep = (id: string, state: DepStatus["state"], more: Partial<DepStatus> = {}) => ({
      ...base,
      id,
      name: id.toUpperCase(),
      requirement: "required" as const,
      state,
      ...more,
    });
    const lml = dep("lml", "missing", { dropInstall: true });
    const gc = dep("gameconfig-lml", "missing", { canDownload: true });
    api.depsStatus.mockResolvedValue([lml, gc, dep("heap-adjuster", "installed")]);
    renderAt("/setup");
    await screen.findByText("C:\\Games\\GTAV");
    fireEvent.click(screen.getByRole("button", { name: "Devam" }));
    await screen.findByTestId("setup-checks");
    fireEvent.click(screen.getByRole("button", { name: "Devam" }));

    expect(await screen.findByTestId("setup-progress")).toHaveTextContent("3 gereklinin 1 tanesi");
    expect(await screen.findByText("LML")).toBeInTheDocument();
    expect(screen.queryByText("GAMECONFIG-LML")).toBeNull();
    expect(screen.getByTestId("setup-how")).toHaveTextContent("zip'i açmadan bu pencereye bırak");

    // The dropped zip is recognised, shown and installed on a click.
    const dropped = {
      mods: [],
      deps: [
        {
          depId: "lml",
          name: "LML",
          version: "0.4",
          known: true,
          state: "new",
          canInstall: true,
          items: [],
          options: [],
          leftOut: [],
          notes: [],
        },
      ],
    };
    api.modsAnalyze.mockResolvedValue(dropped);
    api.depsInstallDropped.mockResolvedValue([]);
    act(() => {
      drop.on(["x:/lml.zip"]);
    });
    const box = await screen.findByTestId("setup-dropped");
    expect(api.depsInstallDropped).not.toHaveBeenCalled();
    api.depsStatus.mockResolvedValue([{ ...lml, state: "installed" }, gc]);
    fireEvent.click(within(box).getByRole("button", { name: "Kur" }));
    expect(await screen.findByText("GAMECONFIG-LML")).toBeInTheDocument();
    expect(api.depsInstallDropped).toHaveBeenCalledWith([
      { id: "lml", choices: { args: true, trainer: false } },
    ]);
    expect(screen.getByRole("button", { name: "İndir" })).toBeInTheDocument();

    // Left for later: said so, and the guide can still end.
    fireEvent.click(screen.getByRole("button", { name: "Bunu sonra kuracağım" }));
    expect(await screen.findByText(/Sonraya bıraktıkların: GAMECONFIG-LML/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Devam" }));
    expect(await screen.findByTestId("setup-done")).toHaveTextContent("GTA Online'a girme");
  });

  it("stays put when nothing is missing", async () => {
    const router = renderAt("/");
    await act(async () => {
      await Promise.resolve();
    });
    expect(router.state.location.pathname).toBe("/");
  });

  it("shows the build-change banner until acknowledged", async () => {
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
      buildChange: { from: 3788, to: 3889 },
    });
    api.ackBuildChange.mockResolvedValue(null);
    renderAt("/");
    const banner = await screen.findByRole("status", { name: "build-change" });
    expect(banner).toHaveTextContent("3788 → 3889");
    fireEvent.click(within(banner).getByRole("button", { name: "Anladım" }));
    await waitFor(() => {
      expect(api.ackBuildChange).toHaveBeenCalled();
    });
  });
});

describe("doctor clean-up of GTAForge folders", () => {
  const game = {
    root: "C:\\Games\\GTAV",
    edition: "legacy",
    sources: ["steam"],
    exeVersion: null,
    build: 3889,
  };

  it("lists empty folders and deletes them after confirmation", async () => {
    api.doctorRun.mockResolvedValue({
      game,
      checks: [
        {
          id: "gtaforgeLeftovers",
          code: "emptyLeftovers",
          severity: "info",
          params: { folders: "lml/gtaforge_gfveh001" },
          fix: "cleanEmptyFolders",
        },
        {
          id: "gtaforgeFolders",
          code: "orphans",
          severity: "warning",
          params: { folders: "lml/gtaforge_old" },
          fix: "removeOrphanFolders",
        },
      ],
    });
    api.doctorOrphans.mockResolvedValue([
      { folder: "lml/gtaforge_gfveh001", empty: true, files: 0, bytes: 0 },
      { folder: "lml/gtaforge_old", empty: false, files: 2, bytes: 2 * 1024 * 1024 },
    ]);
    api.doctorCleanOrphans.mockResolvedValue("tx9");
    renderAt("/doctor");

    fireEvent.click(await screen.findByRole("button", { name: "Temizle" }));
    let dialog = await screen.findByRole("dialog", { name: "Boş klasörler silinsin mi?" });
    expect(within(dialog).getByTestId("orphan-list")).toHaveTextContent("lml/gtaforge_gfveh001");
    expect(within(dialog).getByTestId("orphan-list")).not.toHaveTextContent("gtaforge_old");
    expect(api.doctorCleanOrphans).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Temizle" }));
    await waitFor(() => {
      expect(api.doctorCleanOrphans).toHaveBeenCalledWith(["lml/gtaforge_gfveh001"]);
    });

    fireEvent.click(await screen.findByRole("button", { name: "Kaldır" }));
    dialog = await screen.findByRole("dialog", { name: /Sahipsiz GTAForge klasörleri/ });
    expect(within(dialog).getByTestId("orphan-list")).toHaveTextContent("2 dosya · 2.0 MB");
    fireEvent.click(within(dialog).getByRole("button", { name: "Kaldır" }));
    await waitFor(() => {
      expect(api.doctorCleanOrphans).toHaveBeenLastCalledWith(["lml/gtaforge_old"]);
    });
  });

  it("tells the user when ReShade was fixed by itself (A75)", async () => {
    api.reshadeAutoFix.mockResolvedValue(true);
    api.doctorRun.mockResolvedValue({ game, checks: [], reshadeFixed: false });
    renderAt("/doctor");
    expect(
      await screen.findByText("ReShade düzeltildi: artık oyunda çalışıyor (menü: End)"),
    ).toBeInTheDocument();
  });

  it("shows the notice when a Doctor run fixed ReShade", async () => {
    api.reshadeAutoFix.mockResolvedValue(false);
    api.doctorRun.mockResolvedValue({ game, checks: [], reshadeFixed: true });
    renderAt("/doctor");
    expect(await screen.findByText(/ReShade düzeltildi/)).toBeInTheDocument();
  });

  it("moves ReShade to an ASI with one click", async () => {
    api.doctorRun.mockResolvedValue({
      game,
      checks: [
        {
          id: "reshade",
          code: "proxyIgnored",
          severity: "warning",
          params: { files: "dxgi.dll" },
          fix: "moveReShadeToAsi",
        },
      ],
    });
    api.reshadeMoveToAsi.mockResolvedValue("tx7");
    renderAt("/doctor");
    expect(await screen.findByText(/ReShade yüklenmiyor/)).toHaveTextContent("dxgi.dll");
    fireEvent.click(await screen.findByRole("button", { name: "ASI olarak taşı" }));
    await waitFor(() => {
      expect(api.reshadeMoveToAsi).toHaveBeenCalled();
    });
  });

  it("shows managed game limits as one plain line with the details in a tooltip", async () => {
    api.doctorRun.mockResolvedValue({
      game,
      checks: [
        {
          id: "limits",
          code: "managed",
          severity: "info",
          params: { value: "3000", items: "10", disabled: "Gameconfig 3889" },
          fix: null,
        },
      ],
    });
    renderAt("/doctor");
    const line = await screen.findByText("Oyun limitleri: GTAForge tarafından yönetiliyor.");
    expect(line).toHaveAttribute("title", expect.stringContaining("chandlingobject 3000"));
    expect(line).toHaveAttribute(
      "title",
      expect.stringContaining("Devre dışı bırakılan: Gameconfig 3889"),
    );
    expect(screen.queryByRole("button", { name: /Gameconfig/ })).not.toBeInTheDocument();
  });
});

describe("the Enhanced ASI loader in a Legacy folder", () => {
  const check = (code: "found" | "aside") => ({
    game: null,
    checks: [
      {
        id: "enhancedAsiLoader",
        code,
        severity: code === "found" ? "warning" : "info",
        params: { files: "xinput1_4.dll" },
        fix: code === "found" ? "putEnhancedLoaderAside" : "restoreEnhancedLoader",
      },
    ],
  });

  it("is put aside with one click", async () => {
    api.doctorRun.mockResolvedValue(check("found"));
    api.enhancedLoaderAside.mockResolvedValue(null);
    renderAt("/doctor");
    fireEvent.click(await screen.findByRole("button", { name: "Kenara al" }));
    await waitFor(() => {
      expect(api.enhancedLoaderAside).toHaveBeenCalledTimes(1);
    });
    expect(api.enhancedLoaderRestore).not.toHaveBeenCalled();
  });

  it("can be put back, and a refusal is shown", async () => {
    api.doctorRun.mockResolvedValue(check("aside"));
    api.enhancedLoaderRestore.mockRejectedValue({ code: "E_GAME_RUNNING", message: "x" });
    renderAt("/doctor");
    fireEvent.click(await screen.findByRole("button", { name: "Geri koy" }));
    expect(await screen.findByText(/Önce oyunu kapat/)).toHaveAttribute("role", "alert");
    expect(api.enhancedLoaderAside).not.toHaveBeenCalled();
  });
});

describe("extra or broken gameconfigs (release-blockers 52)", () => {
  const line = (id: string, code: string, fix: string | null) => ({
    id,
    code,
    severity: "warning",
    params: { paths: "lml/a, lml/b" },
    fix,
  });

  it("shows what moves before anything happens, then a failure or the result", async () => {
    api.doctorRun.mockResolvedValue({
      game: null,
      checks: [
        line("gameconfigSeveral", "found", "fixGameconfig"),
        line("gameconfigBroken", "found", null),
      ],
    });
    api.gameconfigFixPreview.mockResolvedValue({
      aside: [
        { path: "lml/a", fault: "extra" },
        { path: "lml/b", fault: "broken" },
      ],
      keep: null,
      install: "community",
    });
    api.gameconfigFix.mockRejectedValueOnce({ code: "E_GAME_RUNNING", message: "x" });
    renderAt("/doctor");
    expect(await screen.findByText(/birden fazla gameconfig var: lml\/a, lml\/b/)).toBeVisible();
    const open = screen.getAllByRole("button", { name: "Kenara al ve doğrusunu kur" });
    expect(open).toHaveLength(1);
    if (open[0]) fireEvent.click(open[0]);
    const list = await screen.findByTestId("gameconfig-aside");
    expect(list).toHaveTextContent("lml/a");
    expect(list).toHaveTextContent("bozuk");
    expect(screen.getByText(/topluluk gameconfig'i kurulacak/)).toBeInTheDocument();
    expect(api.gameconfigFix).not.toHaveBeenCalled();
    const confirm = () => {
      const all = screen.getAllByRole("button", { name: "Kenara al ve doğrusunu kur" });
      const last = all[all.length - 1];
      if (last) fireEvent.click(last);
    };
    confirm();
    expect(await screen.findByText(/Önce oyunu kapat/)).toHaveAttribute("role", "alert");
    api.gameconfigFix.mockResolvedValue({ aside: [], keep: null, install: null });
    confirm();
    await waitFor(() => {
      expect(screen.queryByTestId("gameconfig-aside")).not.toBeInTheDocument();
    });
  });

  it("the ones put aside can be put back", async () => {
    api.doctorRun.mockResolvedValue({
      game: null,
      checks: [line("gameconfigAside", "aside", "restoreGameconfig")],
    });
    api.gameconfigFixUndo.mockResolvedValue(["lml/a"]);
    renderAt("/doctor");
    fireEvent.click(await screen.findByRole("button", { name: "Geri koy" }));
    await waitFor(() => {
      expect(api.gameconfigFixUndo).toHaveBeenCalledTimes(1);
    });
    expect(api.gameconfigFixPreview).not.toHaveBeenCalled();
  });
});

describe("Windows runtimes (release-blockers 36)", () => {
  it("a missing one opens Microsoft's page", async () => {
    api.runtimeOpenPage.mockResolvedValue(null);
    api.doctorRun.mockResolvedValue({
      game: null,
      checks: [
        {
          id: "vcRedist",
          code: "ok",
          severity: "ok",
          params: { version: "14.40.1.00" },
          fix: null,
        },
        {
          id: "dotnet48",
          code: "missing",
          severity: "warning",
          params: {},
          fix: "openDotnetPage",
        },
      ],
    });
    renderAt("/doctor");
    expect(await screen.findByText(/Visual C\+\+ 2015–2022 \(x64\) kurulu/)).toBeInTheDocument();
    expect(screen.getByText(/\.NET Framework 4\.8 kurulu değil/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Resmî sayfayı aç" }));
    await waitFor(() => {
      expect(api.runtimeOpenPage.mock.calls[0]?.[0]).toBe("dotnet48");
    });
  });
});
