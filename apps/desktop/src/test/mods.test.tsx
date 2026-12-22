import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import type {
  ReplaceCategory,
  BatchReport,
  DiskUsage,
  DroppedDep,
  InstalledMod,
  ItemProgress,
  Precheck,
  SoundUndo,
} from "@/lib/api";
import { makeQueryClient } from "@/lib/queryClient";
import { routes } from "@/router";
import { useInstallSession } from "@/store/installSession";
import { useToasts } from "@/store/toast";

const api = vi.hoisted(() => ({
  systemInfo: vi.fn(),
  firstRunCheck: vi.fn(),
  modsAnalyze: vi.fn(),
  modsPrecheck: vi.fn(),
  modsInstall: vi.fn(),
  modsInstalled: vi.fn(),
  modsInstalledChecks: vi.fn(() => Promise.resolve({})),
  openGameFolder: vi.fn(),
  modsUninstall: vi.fn(),
  modsReplaced: vi.fn(),
  depsInstallDropped: vi.fn(),
  depsOpenPage: vi.fn(),
  depsDownload: vi.fn(),
  depsConfirmInstall: vi.fn(),
  modsReplaceWinner: vi.fn(),
  modsPickFiles: vi.fn(),
  modsPickFolder: vi.fn(),
  onDownloadProgress: vi.fn(() => Promise.resolve(() => undefined)),
  onInstallProgress: vi.fn<(h: unknown) => Promise<() => void>>(() =>
    Promise.resolve(() => undefined),
  ),
  onModsProgress: vi.fn<(h: unknown) => Promise<() => void>>(() =>
    Promise.resolve(() => undefined),
  ),
  onRemoveProgress: vi.fn<(h: unknown) => Promise<() => void>>(() =>
    Promise.resolve(() => undefined),
  ),
  modsCancel: vi.fn(),
  modsCurrent: vi.fn(),
  modsPending: vi.fn(),
  modsDiscard: vi.fn(),
  modsDisable: vi.fn(),
  modsEnable: vi.fn(),
  modsForgetDisabled: vi.fn(),
  modsSetSetting: vi.fn(),
  modsReshadeBuild: vi.fn(),
  modsMsaaOff: vi.fn(),
  modsReshadePreset: vi.fn(),
  modsOivAddon: vi.fn(),
  modsOivFileGroups: vi.fn(),
  modsOivFiles: vi.fn(),
  soundsList: vi.fn(),
  soundsSet: vi.fn(),
  soundsUndo: vi.fn(),
  modsSetImage: vi.fn(),
  modsAnswer: vi.fn(),
  modsChooseConflict: vi.fn(),
  modsMapFile: vi.fn(),
  rollbackPreview: vi.fn(),
  limitsSetting: vi.fn(),
  limitsSetManaged: vi.fn(),
  rollbackLast: vi.fn(),
  rollbackAll: vi.fn(),
  diskUsageCached: vi.fn(),
  diskUsageScan: vi.fn(),
  onDiskUsageProgress: vi.fn<(h: (n: number) => void) => Promise<() => void>>(() =>
    Promise.resolve(() => undefined),
  ),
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

const report: BatchReport = {
  mods: [
    {
      analysis: {
        modId: "m1",
        modName: "BMW M3 test",
        claims: [
          {
            handler: "vehicle-addon",
            kind: "vehicleAddon",
            title: "m3car",
            files: ["Add-On/m3car/dlc.rpf"],
            ignored: [
              {
                rel: "FiveM/m3car/stream/m3car.yft",
                reason: { code: "variant_fivem", args: ["FiveM"] },
              },
            ],
            score: 95,
            evidence: [{ code: "variant_chosen", args: ["Add-On/m3car"] }],
            warnings: [],
            infos: [{ code: "audio_reused", args: ["m3car", "CYPHER"] }],
            needs: ["lml"],
            question: null,
            blocker: null,
            detail: {
              type: "vehicle",
              models: [
                {
                  modelName: "m3car",
                  gameName: "m3car",
                  makeName: "MAKER",
                  vehicleClass: "VC_SPORT",
                },
              ],
              dlcName: "m3car",
              largeResources: [],
              handlingItems: 2,
            },
          },
        ],
        overlaps: [],
        unclaimed: [],
        readmes: ["Add-On/install_instructions.txt"],
        extras: [],
        infos: [],
      },
      readmes: [{ rel: "Add-On/install_instructions.txt", text: "Put it in dlcpacks" }],
      cleanName: "BMW M3 test",
      displayName: null,
      thumbnail: null,
      mapped: {},
    },
  ],
  conflicts: [
    {
      kind: "modelName",
      value: "sentinel",
      parts: ["m1#0"],
      vanilla: true,
      installed: [],
      suggestions: [{ type: "rename", part: "m1#0", from: "sentinel", to: "sentinel2" }],
      chosen: [],
    },
  ],
  failures: [],
  installable: 1,
  installableScripts: 0,
  mapped: 0,
  limits: {
    build: 3889,
    handlingInstalled: 10,
    handlingNew: 2,
    handlingStatus: "raiseAdvised",
    chandlingobject: 2500,
    chandlingobjectNeeded: 3000,
    gameconfigFile: "lml/gameconfig/versions/3889/gameconfig.xml",
    gameconfigKnown: true,
    archivesEstimate: 5500,
    archiveLimit: 6024,
    archiveStatus: "near",
  },
  limitsManaged: false,
  scriptNeeds: [],
};

const GB = 1024 * 1024 * 1024;

function smallCheck(paths: string[]): Precheck {
  return {
    items: paths.map((p) => ({
      path: p,
      name: p,
      parts: 1,
      packed: 1000,
      unpacked: 2000,
      needsConfirm: false,
      code: null,
      message: null,
    })),
    storeDir: "C:\\Users\\JDoe\\AppData\\Roaming\\app.gtaforge.desktop\\store",
    storeFree: 50 * GB,
    needed: 2000,
    enoughSpace: true,
    sameDiskSuggestion: null,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  useToasts.setState({ toasts: [] });
  // The Kurulum page state outlives a page; every test starts clean.
  useInstallSession.getState().reset();
  api.modsCurrent.mockResolvedValue(null);
  api.modsPrecheck.mockImplementation((paths: string[]) => Promise.resolve(smallCheck(paths)));
  api.modsPending.mockResolvedValue([]);
  api.modsReplaced.mockResolvedValue([]);
  api.soundsList.mockResolvedValue({ cars: [], sounds: [], lastBatch: null });
  api.modsDiscard.mockResolvedValue(null);
  api.limitsSetting.mockResolvedValue({ managed: true, installed: null });
  api.systemInfo.mockResolvedValue({
    appVersion: "0.1.0",
    coreVersion: "0.1.0",
    rpfVersion: "0.1.0",
    rpfCapabilities: {
      readOpen: true,
      writeOpen: true,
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
});

describe("install screen", () => {
  it("a ReShade preset is named as a preset, not a car (M5c)", async () => {
    api.modsPickFiles.mockResolvedValue(["chromatix.rar"]);
    api.modsAnalyze.mockResolvedValue({
      ...report,
      mods: [
        {
          analysis: {
            modId: "p1",
            modName: "Chromatix",
            claims: [
              {
                handler: "reshade",
                kind: "reShadePreset",
                title: "Chromatix 2.0",
                files: ["Chromatix 2.0.ini"],
                ignored: [],
                score: 90,
                evidence: [{ code: "reshade_techniques", args: ["7"] }],
                warnings: [],
                infos: [],
                needs: [],
                question: null,
                blocker: null,
                detail: {
                  type: "reShade",
                  rel: "Chromatix 2.0.ini",
                  target: "Chromatix 2.0.ini",
                  techniques: [],
                  heavy: [],
                  missing: [],
                },
              },
            ],
            overlaps: [],
            unclaimed: [],
            readmes: [],
            extras: [],
            infos: [],
          },
          readmes: [],
          cleanName: "Chromatix",
          displayName: null,
          thumbnail: null,
          mapped: {},
          installable: 0,
          installableScripts: 0,
          installableMaps: 0,
          installableReplaces: 0,
          installableParts: 1,
        },
      ],
      conflicts: [],
      installable: 0,
      installableScripts: 0,
      installableMaps: 0,
      installableReplaces: 0,
      replaceConflicts: [],
      limits: null,
    });
    api.modsInstall.mockResolvedValue({ txId: "tx1", packs: [], skipped: [], kept: [] });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const summary = await screen.findByTestId("summary-bar");
    expect(summary).toHaveTextContent("1 görsel preset");
    expect(summary).not.toHaveTextContent("araç");
    fireEvent.click(await screen.findByRole("button", { name: "1 parçayı kur" }));
    const done = await screen.findByTestId("install-done");
    expect(done).toHaveTextContent("1 görsel preset kuruldu — oyunda End ile ReShade menüsünü aç");
    expect(done).not.toHaveTextContent(/araç|plaka/);
  });

  it("a part left out for an unanswered choice is not listed on the done screen (owner, 2026-12-19)", async () => {
    api.modsPickFiles.mockResolvedValue(["chromatix.rar"]);
    api.modsAnalyze.mockResolvedValue({
      ...report,
      mods: [
        {
          analysis: {
            modId: "p1",
            modName: "Chromatix",
            claims: [
              {
                handler: "reshade",
                kind: "reShadePreset",
                title: "Chromatix 2.0",
                files: ["Chromatix 2.0.ini"],
                ignored: [],
                score: 90,
                evidence: [{ code: "reshade_techniques", args: ["7"] }],
                warnings: [],
                infos: [],
                needs: [],
                question: null,
                blocker: null,
                detail: {
                  type: "reShade",
                  rel: "Chromatix 2.0.ini",
                  target: "Chromatix 2.0.ini",
                  techniques: [],
                  heavy: [],
                  missing: [],
                },
              },
              {
                handler: "oiv",
                kind: "oivPackage",
                title: "Hammer props",
                files: ["a/assembly.xml"],
                ignored: [],
                score: 90,
                evidence: [],
                warnings: [],
                infos: [],
                needs: [],
                question: { key: "variant:oiv:layout:", code: "oiv_choose_variant", options: [] },
                blocker: null,
                detail: { type: "none" },
              },
            ],
            overlaps: [],
            unclaimed: [],
            readmes: [],
            extras: [],
            infos: [],
          },
          readmes: [],
          cleanName: "Chromatix",
          displayName: null,
          thumbnail: null,
          mapped: {},
          installable: 0,
          installableScripts: 0,
          installableMaps: 0,
          installableReplaces: 0,
          installableParts: 1,
        },
      ],
      conflicts: [],
      installable: 0,
      installableScripts: 0,
      installableMaps: 0,
      installableReplaces: 0,
      replaceConflicts: [],
      limits: null,
    });
    api.modsInstall.mockResolvedValue({
      txId: "tx1",
      packs: [],
      skipped: ["Chromatix: Hammer props"],
      kept: [],
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const summary = await screen.findByTestId("summary-bar");
    expect(summary).toHaveTextContent("1 görsel preset");
    expect(summary).toHaveTextContent("1 mod seçim bekliyor");
    expect(summary).not.toHaveTextContent("araç");
    fireEvent.click(await screen.findByRole("button", { name: "1 parçayı kur" }));
    await screen.findByTestId("install-done");
    expect(screen.queryByText(/Kurulmadı: Chromatix: Hammer props/)).toBeNull();
  });

  it("a remembered choice shows as picked and can be changed (A144)", async () => {
    const question = {
      key: "variant:replace:game:www_eyefind_info",
      code: "replace_choose_set",
      options: [
        { id: "dark", label: { code: "replace_set", args: ["dark"] } },
        { id: "light", label: { code: "replace_set", args: ["light"] } },
      ],
      suggested: null,
    };
    api.modsPickFiles.mockResolvedValue(["a.zip"]);
    api.modsAnalyze.mockResolvedValue({
      ...report,
      mods: [
        {
          analysis: {
            modId: "w1",
            modName: "web.zip",
            claims: [
              {
                handler: "replace",
                kind: "replace",
                title: "www_eyefind_info.gfx",
                files: ["light/www_eyefind_info.gfx"],
                ignored: [],
                score: 80,
                evidence: [],
                warnings: [],
                infos: [],
                needs: ["lml"],
                question: null,
                answered: { question, chosen: "light" },
                blocker: null,
                detail: {
                  type: "replace",
                  category: "game",
                  model: "www_eyefind_info",
                  files: [{ rel: "light/www_eyefind_info.gfx", target: "www_eyefind_info.gfx" }],
                  keepInstalled: false,
                },
              },
            ],
            overlaps: [],
            unclaimed: [],
            readmes: [],
            extras: [],
            infos: [],
          },
          readmes: [],
          cleanName: "web",
          displayName: null,
          thumbnail: null,
          mapped: {},
          installable: 0,
          installableScripts: 0,
          installableMaps: 0,
          installableReplaces: 1,
          installableParts: 1,
        },
      ],
      conflicts: [],
      installable: 0,
      installableScripts: 0,
      installableMaps: 0,
      installableReplaces: 1,
      replaceConflicts: [],
      limits: null,
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const picked = await screen.findByTestId("answered-choice");
    expect(picked).toHaveTextContent("Seçili:");
    expect(picked).toHaveTextContent("light");
    fireEvent.click(screen.getByRole("button", { name: "değiştir" }));
    expect(await screen.findByRole("button", { name: /dark/ })).toBeInTheDocument();
  });

  it("replace-only batches count every part: the button installs all three (M5a test 1)", async () => {
    const replaceMod = (id: string, model: string, category: string) => ({
      analysis: {
        modId: id,
        modName: `${model} mod`,
        claims: [
          {
            handler: "replace",
            kind: "replace",
            title: model,
            files: [`${model}.ytd`],
            ignored: [],
            score: 90,
            evidence: [{ code: "replace_name", args: [category, model] }],
            warnings: [],
            infos: [],
            needs: ["lml"],
            question: null,
            blocker: null,
            detail: {
              type: "replace",
              category,
              model,
              files: [{ rel: `${model}.ytd`, target: `${model}.ytd` }],
              keepInstalled: false,
            },
          },
        ],
        overlaps: [],
        unclaimed: [],
        readmes: [],
        extras: [],
        infos: [],
      },
      readmes: [],
      cleanName: `${model} mod`,
      displayName: null,
      thumbnail: null,
      mapped: {},
      installable: 0,
      installableScripts: 0,
      installableMaps: 0,
      installableReplaces: 1,
      installableParts: 1,
    });
    api.modsPickFiles.mockResolvedValue(["a.zip", "b.7z", "c.rar"]);
    api.modsAnalyze.mockResolvedValue({
      ...report,
      mods: [
        replaceMod("r1", "s_m_y_swat_01", "ped"),
        replaceMod("r2", "pony2", "vehicle"),
        replaceMod("r3", "w_sb_smgmk2", "weapon"),
      ],
      conflicts: [],
      installable: 0,
      installableScripts: 0,
      installableMaps: 0,
      installableReplaces: 3,
      replaceConflicts: [
        {
          model: "pony2",
          category: "vehicle",
          files: ["pony2.ytd"],
          newParts: [{ modId: "r2", modName: "pony2 mod", partIndex: 0 }],
          installed: [{ modId: "old", modName: "pony2replace", partIndex: 0 }],
          answerKey: "variant:replace:pony2:winner",
          keepInstalled: false,
        },
      ],
      limits: null,
    });
    api.modsInstall.mockResolvedValue({ txId: "tx1", packs: [], skipped: [], kept: [] });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const summary = await screen.findByTestId("summary-bar");
    expect(summary).toHaveTextContent("3 değiştirme");
    // M5a: replace conflicts are counted like the others.
    expect(summary).toHaveTextContent("1 çakışma");
    const rows = screen.getAllByTestId("mod-report");
    expect(rows[1]).toHaveTextContent("1 çakışma");
    expect(rows[0]).toHaveTextContent("Çakışma yok");
    const button = await screen.findByRole("button", { name: "3 parçayı kur" });
    expect(button).toBeEnabled();
    fireEvent.click(button);
    await waitFor(() => {
      // Nothing excluded: all three replace mods go to the install.
      expect(api.modsInstall).toHaveBeenCalledWith([]);
    });
    // The result names the kind; no car wording, no spawn hint.
    const done = await screen.findByTestId("install-done");
    expect(done).toHaveTextContent("3 değiştirme kuruldu");
    expect(done).not.toHaveTextContent(/araç|plaka/);
  });

  it("pick → report → confirm installs and shows the result", async () => {
    api.modsPickFiles.mockResolvedValue(["C:\\Downloads\\car.rar"]);
    api.modsAnalyze.mockResolvedValue(report);
    api.modsInstall.mockResolvedValue({ txId: "tx1", packs: ["gfveh001"], skipped: [], kept: [] });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    await waitFor(() => {
      expect(api.modsAnalyze).toHaveBeenCalledWith(["C:\\Downloads\\car.rar"], []);
    });
    const card = await screen.findByTestId("mod-report");
    // Collapsed row: picture with plate, readable name, plain-language confidence, status.
    expect(within(card).getAllByTestId("plate")).toHaveLength(1);
    expect(within(card).getByTestId("confidence")).toHaveTextContent("Add-on araç olarak tanındı");
    expect(within(card).getByTestId("row-status")).toHaveTextContent("1 uyarı");
    expect(within(card).getByTestId("row-status")).toHaveTextContent("1 çakışma");
    expect(screen.getByTestId("summary-bar")).toHaveTextContent(
      "1 araç · 1 çakışma · hepsi çözüldü · 1 uyarı",
    );
    const limits = screen.getByTestId("limit-notes");
    expect(limits).toHaveTextContent("önerilen değer 3000");
    expect(limits).toHaveTextContent("tahminen 5500 / 6024");
    // Details open in place; a base-game engine sound is information.
    fireEvent.click(within(card).getByRole("button", { expanded: false, name: /BMW M3 test/ }));
    expect(within(card).getByText("m3car", { selector: "span.font-medium" })).toBeInTheDocument();
    expect(
      within(card)
        .getByText(/oyunun kendi motor sesini kullanıyor \(CYPHER\)/)
        .closest("[data-level]"),
    ).toHaveAttribute("data-level", "info");
    expect(
      within(card).getByText(/oyunun kendi motor sesini kullanıyor \(CYPHER\)/),
    ).toBeInTheDocument();
    fireEvent.click(within(card).getByText("Neden?"));
    expect(within(card).getByText(/Seçilen varyant: Add-On\/m3car/)).toBeInTheDocument();
    expect(within(card).getByText("Tanıma puanı: 95 / 100")).toBeInTheDocument();
    expect(within(card).getByText(/Kullanılmayan 1 dosya/)).toBeInTheDocument();
    expect(screen.getByTestId("conflict")).toHaveTextContent("sentinel → sentinel2");
    expect(screen.getByTestId("conflict")).toHaveTextContent("oyunun kendi aracı");

    fireEvent.click(screen.getByRole("button", { name: "1 aracı kur" }));
    const done = await screen.findByTestId("install-done");
    expect(done).toHaveTextContent("1 araç 1 pakete kuruldu");
    expect(done).toHaveTextContent("Oyunu aç ve araçları plakalarındaki adla çağır.");
    expect(done).not.toHaveTextContent("gfveh001");
    // Plates on the new cards copy too.
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    fireEvent.click(within(done).getByTestId("plate"));
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith("m3car");
    });
    expect(api.modsInstall).toHaveBeenCalledTimes(1);
  });

  it("nothing installable disables the confirm button", async () => {
    api.modsPickFolder.mockResolvedValue(["C:\\Mods\\Script"]);
    api.modsAnalyze.mockResolvedValue({
      ...report,
      mods: [
        {
          analysis: {
            ...(report.mods[0]?.analysis ?? ({} as never)),
            claims: [],
            unclaimed: ["MyScript.asi"],
            readmes: [],
          },
          readmes: [],
          cleanName: "Script",
          displayName: null,
          thumbnail: null,
          mapped: {},
        },
      ],
      conflicts: [],
      installable: 0,
      installableScripts: 0,
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Klasör seç/ }));
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("row-status")).toHaveTextContent("Kurulamaz");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /Script/ }));
    expect(within(row).getByText(/Tanınmayan 1 dosya kurulmayacak/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Kurulacak bir şey yok" })).toBeDisabled();
  });

  it("a sound mod says sound mods are not supported yet, without manual mapping", async () => {
    api.modsPickFolder.mockResolvedValue(["C:\\Mods\\Sound"]);
    api.modsAnalyze.mockResolvedValue({
      ...report,
      mods: [
        {
          analysis: {
            ...(report.mods[0]?.analysis ?? ({} as never)),
            claims: [],
            unclaimed: ["RESIDENT.rpf", "WEAPONS_PLAYER.rpf"],
            readmes: [],
            infos: [{ code: "sound_unsupported", args: ["RESIDENT.rpf, WEAPONS_PLAYER.rpf"] }],
          },
          readmes: [],
          cleanName: "RealismPack-v3",
          displayName: null,
          thumbnail: null,
          mapped: {},
        },
      ],
      conflicts: [],
      installable: 0,
      installableScripts: 0,
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Klasör seç/ }));
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("unsupported-kind")).toHaveTextContent(
      "Ses dosyaları: hangi arşive ait oldukları bilinmiyor",
    );
    expect(within(row).queryByText("Tanınamadı, elle eşleştir")).not.toBeInTheDocument();
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /RealismPack/ }));
    expect(within(row).getByText(/elle eşleştirmen gerekmiyor/)).toBeInTheDocument();
    expect(within(row).queryByRole("button", { name: /eşleştir/i })).not.toBeInTheDocument();
  });

  it("an OIV install package (NVE) says why nothing is installed, by kind of step", async () => {
    api.modsPickFolder.mockResolvedValue(["C:\\Mods\\NVE"]);
    api.modsAnalyze.mockResolvedValue({
      ...report,
      mods: [
        {
          analysis: {
            ...(report.mods[0]?.analysis ?? ({} as never)),
            claims: [],
            unclaimed: [],
            readmes: [],
            infos: [
              { code: "oiv_package_unsupported", args: ["53"] },
              { code: "oiv_kind_text_edit", args: ["dlclist.xml, gameconfig.xml"] },
              { code: "oiv_kind_whole_archive", args: ["31"] },
              { code: "oiv_kind_delete", args: ["52"] },
            ],
          },
          readmes: [],
          cleanName: "NaturalVision Evolved - Single Player Package",
          displayName: null,
          thumbnail: null,
          mapped: {},
        },
      ],
      conflicts: [],
      installable: 0,
      installableScripts: 0,
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Klasör seç/ }));
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("unsupported-kind")).toHaveTextContent(
      "OIV kurulum paketi: GTAForge bunu henüz kuramıyor",
    );
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /NaturalVision/ }));
    expect(within(row).getByText(/53 paket\). GTAForge bunu bugün kuramıyor/)).toBeInTheDocument();
    expect(
      within(row).getByText(/metin dosyalarına satır ekleme \(dlclist.xml/),
    ).toBeInTheDocument();
    expect(within(row).getByText(/bütün arşivlerini değiştirme \(31 arşiv\)/)).toBeInTheDocument();
    expect(within(row).getByText(/dosya silme \(52\)/)).toBeInTheDocument();
  });

  it("the shutter shows real install progress and opens when done", async () => {
    let progress: (p: unknown) => void = () => undefined;
    api.onInstallProgress.mockImplementation((h: unknown) => {
      progress = h as (p: unknown) => void;
      return Promise.resolve(() => undefined);
    });
    let finish: (o: unknown) => void = () => undefined;
    api.modsPickFiles.mockResolvedValue(["x.zip"]);
    api.modsAnalyze.mockResolvedValue(report);
    api.modsInstall.mockReturnValue(
      new Promise((res) => {
        finish = res;
      }),
    );
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    fireEvent.click(await screen.findByRole("button", { name: "1 aracı kur" }));
    const shutter = await screen.findByTestId("shutter");
    expect(shutter).toHaveTextContent("Kurulum başlıyor");
    act(() => {
      progress({ stage: "building", done: 1, total: 2 });
    });
    expect(shutter).toHaveTextContent("Adım 1/2 · Paketler hazırlanıyor 1/2");
    act(() => {
      progress({ stage: "writing", done: 3, total: 4 });
    });
    expect(shutter).toHaveTextContent("Adım 2/2 · Oyun klasörüne yazılıyor 3/4");
    act(() => {
      finish({ txId: "tx1", packs: ["gfveh001"], skipped: [], kept: [] });
    });
    expect(await screen.findByTestId("install-done")).toHaveTextContent("1 araç 1 pakete kuruldu");
    await waitFor(() => {
      expect(screen.queryByTestId("shutter")).not.toBeInTheDocument();
    });
  });

  it("asks which variant to install and re-analyses with the answer", async () => {
    const first = report.mods[0];
    const claim = first?.analysis.claims[0];
    if (!first || !claim) throw new Error("fixture");
    const asking: BatchReport = {
      ...report,
      conflicts: [],
      installable: 0,
      installableScripts: 0,
      mods: [
        {
          ...first,
          analysis: {
            ...first.analysis,
            claims: [
              {
                ...claim,
                question: {
                  key: "variant:dlc:m3car",
                  code: "choose_variant",
                  options: [
                    {
                      id: "Badged/m3car",
                      label: { code: "variant_folder", args: ["Badged/m3car"] },
                    },
                    {
                      id: "Debadged/m3car",
                      label: { code: "variant_folder", args: ["Debadged/m3car"] },
                    },
                  ],
                  suggested: null,
                },
              },
            ],
          },
        },
      ],
    };
    api.modsPickFiles.mockResolvedValue(["x.zip"]);
    api.modsAnalyze.mockResolvedValue(asking);
    api.modsAnswer.mockResolvedValue({ ...report, conflicts: [] });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("row-status")).toHaveTextContent("Seçim gerekiyor");
    expect(screen.getByRole("button", { name: "Kurulacak bir şey yok" })).toBeDisabled();
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /BMW M3 test/ }));
    fireEvent.click(within(row).getByRole("button", { name: "Debadged/m3car" }));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("m1", "variant:dlc:m3car", "Debadged/m3car");
    });
    expect(await screen.findByRole("button", { name: "1 aracı kur" })).toBeEnabled();
  });

  it("lets the user skip a conflicting car or give it a name of their own", async () => {
    api.modsPickFiles.mockResolvedValue(["x.zip"]);
    api.modsAnalyze.mockResolvedValue(report);
    const renamed: BatchReport = {
      ...report,
      conflicts: [
        {
          ...(report.conflicts[0] ?? ({} as never)),
          suggestions: [{ type: "rename", part: "m1#0", from: "sentinel", to: "mysent" }],
          chosen: ["m1#0"],
        },
      ],
    };
    api.modsChooseConflict.mockResolvedValue(renamed);
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const row = await screen.findByTestId("mod-report");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /BMW M3 test/ }));
    fireEvent.change(within(row).getByRole("textbox", { name: "Yeni model adı" }), {
      target: { value: "mysent" },
    });
    fireEvent.click(within(row).getByRole("button", { name: "Bu adı kullan" }));
    await waitFor(() => {
      expect(api.modsChooseConflict).toHaveBeenCalledWith(
        "m1",
        "modelName",
        "sentinel",
        "rename:mysent",
      );
    });
    expect(
      await within(row).findByText(/sentinel → mysent.*\(senin seçimin\)/),
    ).toBeInTheDocument();
    fireEvent.click(within(row).getByRole("button", { name: "Bu aracı kurma" }));
    await waitFor(() => {
      expect(api.modsChooseConflict).toHaveBeenLastCalledWith(
        "m1",
        "modelName",
        "sentinel",
        "skip",
      );
    });
  });

  it("says why a name is refused, next to the name box", async () => {
    api.modsPickFiles.mockResolvedValue(["x.zip"]);
    api.modsAnalyze.mockResolvedValue(report);
    api.modsChooseConflict.mockRejectedValueOnce({ code: "E_NAME_VANILLA", message: "x" });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const row = await screen.findByTestId("mod-report");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /BMW M3 test/ }));
    const box = within(row).getByRole("textbox", { name: "Yeni model adı" });
    // Checked at once, without asking the backend.
    fireEvent.change(box, { target: { value: "9bad-name" } });
    fireEvent.click(within(row).getByRole("button", { name: "Bu adı kullan" }));
    expect(await within(row).findByRole("alert")).toHaveTextContent("“9bad-name” kullanılamaz");
    expect(box).toHaveAttribute("aria-invalid", "true");
    expect(api.modsChooseConflict).not.toHaveBeenCalled();
    // Refused by the backend: a base-game name.
    fireEvent.change(box, { target: { value: "Adder" } });
    expect(within(row).queryByRole("alert")).not.toBeInTheDocument();
    fireEvent.click(within(row).getByRole("button", { name: "Bu adı kullan" }));
    expect(await within(row).findByRole("alert")).toHaveTextContent(
      "“adder” oyunun kendi aracı, başka bir ad seç.",
    );
    expect(box).toHaveAttribute("aria-invalid", "true");
    // Not repeated as a page error.
    expect(screen.getAllByRole("alert")).toHaveLength(1);
  });

  it("shows the installed name, the other side of a conflict and that all are resolved", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const second = {
      ...first,
      analysis: { ...first.analysis, modId: "m2", modName: "other.zip" },
      cleanName: "Other car",
    };
    const two: BatchReport = {
      ...report,
      mods: [first, second],
      installable: 2,
      installableScripts: 0,
      conflicts: [
        {
          kind: "modelName",
          value: "m3car",
          parts: ["m1#0", "m2#0"],
          vanilla: false,
          installed: [],
          suggestions: [{ type: "rename", part: "m2#0", from: "m3car", to: "m3car_2" }],
          chosen: [],
        },
      ],
    };
    api.modsPickFiles.mockResolvedValue(["x.zip", "y.zip"]);
    api.modsAnalyze.mockResolvedValue(two);
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const rows = await screen.findAllByTestId("mod-report");
    const [kept, moved] = rows as [HTMLElement, HTMLElement];
    expect(screen.getByTestId("summary-bar")).toHaveTextContent("1 çakışma · hepsi çözüldü");
    // The renamed car shows the name it gets, and where it comes from.
    expect(within(moved).getByTestId("plate")).toHaveTextContent("m3car_2");
    expect(within(moved).getByTestId("renamed")).toHaveTextContent(
      "m3car → m3car_2 olarak kuruldu",
    );
    expect(within(kept).getByTestId("plate")).toHaveTextContent("m3car");
    expect(within(kept).queryByTestId("renamed")).not.toBeInTheDocument();
    // The car that keeps its name says what happens to the other one.
    fireEvent.click(within(kept).getByRole("button", { expanded: false, name: /BMW M3 test/ }));
    expect(within(kept).getByTestId("conflict-other")).toHaveTextContent(
      "Diğer araç yeniden adlandırılacak: m3car → m3car_2",
    );
  });

  it("shows a script: what it is, where its files go and what it needs", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const script: BatchReport = {
      ...report,
      conflicts: [],
      installable: 0,
      installableScripts: 0,
      mods: [
        {
          ...first,
          cleanName: "Police Menu",
          analysis: {
            ...first.analysis,
            unclaimed: ["lua/fly.lua"],
            infos: [{ code: "lua_unsupported", args: ["lua/fly.lua"] }],
            claims: [
              {
                handler: "script",
                kind: "scriptDotNet",
                title: "Police.dll",
                files: ["Mod/scripts/Police.dll", "Mod/scripts/Police.ini"],
                ignored: [
                  { rel: "Mod/scripts/Police.pdb", reason: { code: "debug_symbols", args: [] } },
                ],
                score: 95,
                evidence: [{ code: "references_shvdn", args: ["Police.dll", "3.6.0.0"] }],
                warnings: [],
                infos: [{ code: "library_needed", args: ["LemonUI.SHVDN3", "2.2.0.0"] }],
                needs: ["scripthookv", "shvdn"],
                question: null,
                blocker: null,
                detail: {
                  type: "script",
                  runtime: "shvdn3",
                  shvdnVersion: "3.6.0.0",
                  assembly: { name: "Police", version: [2, 0, 0, 0] },
                  libraries: [{ name: "LemonUI.SHVDN3", version: [2, 2, 0, 0] }],
                  imports: [],
                  files: [
                    { rel: "Mod/scripts/Police.dll", target: "scripts/Police.dll" },
                    { rel: "Mod/scripts/Police.ini", target: "scripts/Police.ini" },
                  ],
                },
              },
            ],
          },
        },
      ],
    };
    api.modsPickFiles.mockResolvedValue(["x.zip"]);
    api.modsAnalyze.mockResolvedValue({
      ...script,
      scriptNeeds: [
        {
          id: "scripthookv",
          name: "Script Hook V",
          state: "ok",
          needed: null,
          present: "3889.0.1158.13",
          mods: ["Police Menu"],
          action: "none",
        },
        {
          id: "shvdn",
          name: "ScriptHookVDotNet (oyun sürümüne uygun)",
          state: "missing",
          needed: "3.6.0.0",
          present: null,
          mods: ["Police Menu"],
          action: "dependencies",
        },
        {
          id: "library:LemonUI.SHVDN3",
          name: "LemonUI.SHVDN3",
          state: "missing",
          needed: "2.2.0.0",
          present: null,
          mods: ["Police Menu"],
          action: "addArchive",
        },
      ],
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const needs = await screen.findByTestId("script-needs");
    expect(needs).toHaveTextContent(
      "ScriptHookVDotNet (oyun sürümüne uygun) kurulu değil (Police Menu için gerekli).",
    );
    expect(needs).toHaveTextContent(
      "LemonUI.SHVDN3 2.2.0.0 gerekli (Police Menu): kütüphanenin arşivini de bırak.",
    );
    expect(needs).toHaveTextContent("Hazır: Script Hook V.");
    expect(needs).not.toHaveTextContent(/nightly/i);
    expect(within(needs).getByRole("link", { name: "Bağımlılıklara git" })).toHaveAttribute(
      "href",
      "/doctor?tab=deps",
    );
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("confidence")).toHaveTextContent(
      "ScriptHookVDotNet script’i olarak tanındı",
    );
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /Police Menu/ }));
    const files = within(row).getByTestId("script-files");
    expect(files).toHaveTextContent("Mod/scripts/Police.dll → scripts\\Police.dll");
    expect(files).toHaveTextContent("Gereken kütüphaneler: LemonUI.SHVDN3");
    expect(row).toHaveTextContent("LemonUI.SHVDN3 2.2.0.0 gerekiyor (bu modla gelmiyor)");
    expect(row).toHaveTextContent("Lua script modu (lua/fly.lua)");
  });

  it("asks what to do with files the user installed by hand, and keeps them", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const claim = (over: Partial<BatchReport["mods"][number]["analysis"]["claims"][number]>) => ({
      handler: "script",
      kind: "scriptAsi" as const,
      title: "Menyoo.asi",
      files: ["Menyoo.asi"],
      ignored: [],
      score: 95,
      evidence: [],
      warnings: [],
      infos: [{ code: "foreign_files", args: ["Menyoo.asi"] }],
      needs: ["scripthookv"],
      question: null,
      blocker: null,
      detail: {
        type: "script" as const,
        runtime: "scriptHookV" as const,
        shvdnVersion: null,
        assembly: null,
        libraries: [],
        imports: ["scripthookv.dll"],
        files: [{ rel: "Menyoo.asi", target: "Menyoo.asi" }],
      },
      ...over,
    });
    const withClaim = (c: ReturnType<typeof claim>): BatchReport => ({
      ...report,
      conflicts: [],
      installable: 0,
      installableScripts: c.question || c.blocker ? 0 : 1,
      mods: [
        {
          ...first,
          cleanName: "Menyoo",
          analysis: { ...first.analysis, modId: "menyoo", claims: [c] },
        },
      ],
    });
    const asking = withClaim(
      claim({
        question: {
          key: "foreign:menyoo.asi",
          code: "foreign_files",
          options: [
            { id: "keep", label: { code: "foreign_keep", args: [] } },
            { id: "replace", label: { code: "foreign_replace", args: [] } },
          ],
          suggested: "keep",
        },
      }),
    );
    api.modsPickFiles.mockResolvedValue(["menyoo.zip"]);
    api.modsAnalyze.mockResolvedValue(asking);
    api.modsAnswer.mockResolvedValue(
      withClaim(claim({ blocker: { code: "foreign_kept", args: ["Menyoo.asi"] } })),
    );
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const row = await screen.findByTestId("mod-report");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /Menyoo/ }));
    expect(row).toHaveTextContent("Oyunda zaten var (GTAForge kurmadı): Menyoo.asi");
    expect(within(row).getByRole("button", { name: /Üzerine yaz/ })).toBeInTheDocument();
    fireEvent.click(within(row).getByRole("button", { name: "Mevcut olanı koru, bunu kurma" }));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("menyoo", "foreign:menyoo.asi", "keep");
    });
    expect(await within(row).findByTestId("row-status")).toHaveTextContent(
      "Mevcut dosyalar korunuyor",
    );
    expect(screen.getByRole("button", { name: "Kurulacak bir şey yok" })).toBeDisabled();
  });

  it("says calmly that a mod's file is already installed (A140)", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const claim = (over: Partial<BatchReport["mods"][number]["analysis"]["claims"][number]>) => ({
      handler: "script",
      kind: "scriptAsi" as const,
      title: "Menyoo.asi",
      files: ["Menyoo.asi"],
      ignored: [],
      score: 95,
      evidence: [],
      warnings: [],
      infos: [{ code: "foreign_files", args: ["Menyoo.asi"] }],
      needs: ["scripthookv"],
      question: null,
      blocker: null,
      detail: {
        type: "script" as const,
        runtime: "scriptHookV" as const,
        shvdnVersion: null,
        assembly: null,
        libraries: [],
        imports: ["scripthookv.dll"],
        files: [{ rel: "Menyoo.asi", target: "Menyoo.asi" }],
      },
      ...over,
    });
    const withClaim = (c: ReturnType<typeof claim>): BatchReport => ({
      ...report,
      conflicts: [],
      installable: 0,
      installableScripts: c.question || c.blocker ? 0 : 1,
      mods: [
        {
          ...first,
          cleanName: "Menyoo",
          analysis: { ...first.analysis, modId: "menyoo", claims: [c] },
        },
      ],
    });
    const asking = withClaim(
      claim({
        question: {
          key: "foreign:menyoo.asi",
          code: "foreign_files",
          options: [
            { id: "keep", label: { code: "foreign_keep", args: [] } },
            { id: "replace", label: { code: "foreign_replace", args: [] } },
          ],
          suggested: "keep",
        },
      }),
    );
    api.modsPickFiles.mockResolvedValue(["menyoo.zip"]);
    api.modsAnalyze.mockResolvedValue(asking);
    api.modsAnswer.mockResolvedValue(
      withClaim(claim({ blocker: { code: "foreign_kept", args: ["Menyoo.asi"] } })),
    );
    api.modsPickFiles.mockResolvedValue(["jailbreak.zip"]);
    api.modsAnalyze.mockResolvedValue(
      withClaim(
        claim({ blocker: { code: "same_as_installed", args: ["GTA Online Offline Mod"] } }),
      ),
    );
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("row-status")).toHaveTextContent("Zaten kurulu");
    expect(row).not.toHaveClass("border-destructive");
  });

  it("offers the compatibility patch with No as the default and sends Yes", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const patchClaim = (state: "off" | "on") => ({
      handler: "script",
      kind: "scriptDotNet" as const,
      title: "Shop.dll",
      files: ["scripts/Shop.dll"],
      ignored: [],
      score: 95,
      evidence: [],
      warnings: [],
      infos: [],
      needs: ["shvdn"],
      question: null,
      blocker: null,
      detail: {
        type: "script" as const,
        runtime: "shvdn2" as const,
        shvdnVersion: null,
        assembly: null,
        libraries: [],
        imports: [],
        files: [{ rel: "scripts/Shop.dll", target: "scripts/Shop.dll" }],
        compatPatch: [
          {
            rel: "scripts/Shop.dll",
            target: "scripts/Shop.dll",
            sha256: "a".repeat(64),
            fromVersion: "0.0.0.0",
            toVersion: "2.8.0.0",
            state,
          },
        ],
      },
    });
    const withState = (state: "off" | "on"): BatchReport => ({
      ...report,
      conflicts: [],
      installable: 0,
      installableScripts: 1,
      mods: [
        {
          ...first,
          cleanName: "Shop",
          analysis: { ...first.analysis, modId: "shop", claims: [patchClaim(state)] },
          compat: {
            label: state === "on" ? "patched" : "knownIssue",
            reasons: [],
            hints: [],
            defaultInstall: state === "on",
          },
        },
      ],
    });
    api.modsPickFiles.mockResolvedValue(["shop.zip"]);
    api.modsAnalyze.mockResolvedValue(withState("off"));
    api.modsAnswer.mockResolvedValue(withState("on"));
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("compat")).toHaveTextContent("Bu sürümle sorun");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /Shop/ }));
    const box = within(row).getByTestId("compat-patch");
    expect(box).toHaveTextContent("Uyumluluk yaması: Shop.dll");
    expect(box).toHaveTextContent("0.0.0.0 → 2.8.0.0");
    expect(box).toHaveTextContent("GTAForge'daki asıl dosya aynen kalır");
    expect(box).toHaveTextContent("Şu an: orijinal dosya kurulur.");
    expect(within(box).getByRole("button", { name: "Hayır, orijinal kalsın" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    fireEvent.click(within(box).getByRole("button", { name: "Evet, yamayı uygula" }));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("shop", "compat_patch:scripts/shop.dll", "yes");
    });
    expect(
      await within(row).findByText("Seçildi: kurulumda yamalı kopya yazılacak."),
    ).toBeInTheDocument();
    expect(within(row).getByTestId("compat")).toHaveTextContent("Uyumluluk yaması ile çalışıyor");
  });

  it("shows the patch on the closed card and asks before installing without it", async () => {
    const first = report.mods[0];
    const claim = first?.analysis.claims[0];
    if (!first || !claim) throw new Error("fixture");
    const shop = (state: "off" | "on"): BatchReport => ({
      ...report,
      conflicts: [],
      installable: 0,
      installableScripts: 1,
      mods: [
        {
          ...first,
          cleanName: "Shop",
          analysis: {
            ...first.analysis,
            modId: "shop",
            claims: [
              {
                ...claim,
                kind: "scriptDotNet" as const,
                title: "Shop.dll",
                blocker: null,
                question: null,
                score: 95,
                detail: {
                  type: "script" as const,
                  runtime: "shvdn2" as const,
                  shvdnVersion: null,
                  assembly: null,
                  libraries: [],
                  imports: [],
                  files: [{ rel: "scripts/Shop.dll", target: "scripts/Shop.dll" }],
                  compatPatch: [
                    {
                      rel: "scripts/Shop.dll",
                      target: "scripts/Shop.dll",
                      sha256: "a".repeat(64),
                      fromVersion: "0.0.0.0",
                      toVersion: "2.8.0.0",
                      state,
                    },
                  ],
                },
              },
            ],
          },
        },
      ],
    });
    api.modsPickFiles.mockResolvedValue(["shop.zip"]);
    api.modsAnalyze.mockResolvedValue(shop("off"));
    api.modsAnswer.mockResolvedValue(shop("on"));
    api.modsInstall.mockImplementation(() => new Promise(() => undefined));
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const row = await screen.findByTestId("mod-report");
    // Closed card: the choice is there.
    const tick = within(within(row).getByTestId("patch-tick")).getByRole("checkbox");
    expect(tick).not.toBeChecked();
    // Install without it: asked first.
    fireEvent.click(screen.getByRole("button", { name: /kur$/ }));
    const ask = await screen.findByTestId("patch-ask");
    expect(ask).toHaveTextContent("Shop.dll");
    expect(api.modsInstall).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Yamayı uygula ve kur" }));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("shop", "compat_patch:scripts/shop.dll", "yes");
    });
    await waitFor(() => {
      expect(api.modsInstall).toHaveBeenCalledWith([]);
    });
  });

  it("offers one layout choice for a mod with several layouts (M4.5b)", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const layouts = [
      { dir: "Big Map Centered.oiv", title: "Big Map Centered" },
      { dir: "Big Map East (V3).oiv", title: "Big Map East" },
    ];
    const question = {
      key: "variant:oiv:layout:",
      code: "oiv_choose_variant",
      options: layouts.map((l) => ({ id: l.dir, label: { code: "oiv_variant", args: [l.title] } })),
      suggested: null,
    };
    const claim = (dir: string, title: string, chosen: boolean) => ({
      handler: "oiv",
      kind: "oivPackage" as const,
      title,
      files: [`${dir}/assembly.xml`],
      ignored: [],
      score: 90,
      evidence: [],
      warnings: [],
      infos: [],
      needs: ["lml"],
      question: chosen ? null : question,
      blocker: null,
      detail: {
        type: "oiv" as const,
        dir,
        title,
        packs: [],
        registered: [],
        replacements: [],
        rootFiles: [],
        launchers: [],
        deletes: [],
        skipped: [],
        movies: [],
        variants: chosen ? layouts : [],
        variantKey: chosen ? "oiv:layout:" : null,
      },
    });
    const withClaims = (claims: ReturnType<typeof claim>[]): BatchReport => ({
      ...report,
      conflicts: [],
      mods: [
        {
          ...first,
          cleanName: "Big Map",
          analysis: { ...first.analysis, modId: "bm", claims },
        },
      ],
    });
    api.modsPickFiles.mockResolvedValue(["bm.rar"]);
    api.modsAnalyze.mockResolvedValue(withClaims(layouts.map((l) => claim(l.dir, l.title, false))));
    // The app takes its time: the click shows at once (M4.5b test 1).
    let answered: (r: BatchReport) => void = () => undefined;
    api.modsAnswer.mockReturnValue(
      new Promise<BatchReport>((r) => {
        answered = r;
      }),
    );
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const row = await screen.findByTestId("mod-report");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /Big Map/ }));
    // One choice, not one per layout.
    const boxes = within(row).getAllByTestId("oiv-layout");
    expect(boxes).toHaveLength(1);
    const box = boxes[0];
    if (!box) throw new Error("box");
    expect(box).toHaveTextContent("birden fazla yerleşimle geliyor");
    expect(within(box).getByRole("radio", { name: "Big Map East" })).not.toBeChecked();
    fireEvent.click(within(box).getByRole("radio", { name: "Big Map East" }));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith(
        "bm",
        "variant:oiv:layout:",
        "Big Map East (V3).oiv",
      );
    });
    expect(within(box).getByRole("radio", { name: "Big Map East" })).toBeChecked();
    expect(within(box).getByRole("status")).toHaveTextContent("rapor hazırlanıyor");
    answered(withClaims([claim(layouts[1]?.dir ?? "", "Big Map East", true)]));
    await waitFor(() => {
      expect(within(row).queryByRole("status")).not.toBeInTheDocument();
    });
    // Chosen: the box stays, so the layout can still be changed.
    await waitFor(() => {
      expect(
        within(within(row).getByTestId("oiv-layout")).getByRole("radio", { name: "Big Map East" }),
      ).toBeChecked();
    });
  });

  it("leaves a non-Bink-2 start-up movie out and offers a tick box (A89)", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const oivClaim = (installed: boolean) => ({
      handler: "oiv",
      kind: "oivPackage" as const,
      title: "Fake Visuals",
      files: ["P.oiv/assembly.xml"],
      ignored: [],
      score: 90,
      evidence: [],
      warnings: [
        {
          code: installed ? "oiv_movie_installed" : "oiv_movie_left_out",
          args: ["update/update.rpf/x64/movies/rockstar_logos.bik"],
        },
      ],
      infos: [{ code: "oiv_heavy_graphics_upscaler", args: [] }],
      needs: ["lml"],
      question: null,
      blocker: null,
      detail: {
        type: "oiv" as const,
        dir: "P.oiv",
        title: "Fake Visuals",
        packs: [],
        registered: [],
        replacements: [],
        rootFiles: [],
        launchers: [],
        deletes: [],
        skipped: [],
        movies: [
          { shown: "update/update.rpf/x64/movies/rockstar_logos.bik", format: "BIKi", installed },
        ],
        shaders: {
          files: ["update/update2.rpf/common/shaders/win32_40_final/default.fxc"],
          on: false,
          knownWorks: false,
        },
        reshadeBuild: { source: "ReShade Shaders/dxgi.asi", used: false },
        msaaOff: { document: "README - Install Guide.html", turnOff: true },
        addons: [
          {
            dir: "Opt/17. Trash Modifier/More/INSTALL - More Trash Density.oiv",
            title: "More Trash Density",
            slug: "more_trash_density",
            group: "17. Trash Modifier",
            selected: false,
            conflicts: ["Opt/17. Trash Modifier/None/INSTALL - Remove All Trash.oiv"],
            blocked: null,
          },
          {
            dir: "Opt/17. Trash Modifier/None/INSTALL - Remove All Trash.oiv",
            title: "Remove All Trash",
            slug: "remove_all_trash",
            group: "17. Trash Modifier",
            selected: true,
            conflicts: ["Opt/17. Trash Modifier/More/INSTALL - More Trash Density.oiv"],
            blocked: null,
          },
          {
            dir: "Opt/20. Gameconfig/INSTALL - Gameconfig for Vehicle Mods.oiv",
            title: "Gameconfig for Vehicle Mods",
            slug: "gameconfig_for_vehicle_mods",
            group: "20. Gameconfig",
            selected: false,
            conflicts: [],
            blocked: "oiv_addon_gameconfig",
          },
        ],
      },
    });
    const withMovie = (installed: boolean): BatchReport => ({
      ...report,
      conflicts: [],
      mods: [
        {
          ...first,
          cleanName: "Fake Visuals",
          analysis: {
            ...first.analysis,
            modId: "fv",
            claims: [
              oivClaim(installed),
              {
                ...oivClaim(installed),
                handler: "reshade",
                kind: "reShadePreset" as const,
                title: "NVE ReShade",
                warnings: [],
                infos: [],
                blocker: { code: "oiv_reshade_build", args: [] },
                detail: {
                  ...oivClaim(installed).detail,
                  movies: [],
                  shaders: null,
                  reshadeBuild: null,
                  msaaOff: null,
                  addons: [],
                },
              },
            ],
          },
        },
      ],
    });
    api.modsPickFiles.mockResolvedValue(["fv.zip"]);
    api.modsAnalyze.mockResolvedValue(withMovie(false));
    api.modsAnswer.mockResolvedValue(withMovie(true));
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const row = await screen.findByTestId("mod-report");
    // The header names only the parts that install (T1).
    expect(within(row).getAllByTestId("confidence")[0]).not.toHaveTextContent("ReShade");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /Fake Visuals/ }));
    expect(row).toHaveTextContent("Açılış videosu kurulmuyor");
    expect(row).toHaveTextContent("End → NVE → Graphics → DLSS");
    const box = within(row).getByTestId("oiv-movies");
    expect(box).toHaveTextContent("rockstar_logos.bik");
    const tick = within(box).getByRole("checkbox");
    expect(tick).not.toBeChecked();
    fireEvent.click(tick);
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("fv", "variant:oiv:movies:P.oiv", "install");
    });
    expect(await within(row).findByText(/senin seçiminle kuruluyor/)).toBeInTheDocument();
    // Shaders of an untested package: off, with the plain warning.
    const shaders = within(row).getByTestId("oiv-shaders");
    expect(shaders).toHaveTextContent("görüntü bozulabilir ya da oyun açılmayabilir");
    expect(within(shaders).getByRole("checkbox")).not.toBeChecked();
    fireEvent.click(within(shaders).getByRole("checkbox"));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("fv", "variant:oiv:shaders:P.oiv", "install");
    });
    // A92: the package's own ReShade build, off by default.
    const build = within(row).getByTestId("oiv-reshade-build");
    expect(build).toHaveTextContent("dxgi.asi");
    expect(build).toHaveTextContent("yedeklenir");
    fireEvent.click(within(build).getByRole("checkbox"));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("fv", "variant:oiv:reshade_build:P.oiv", "use");
    });
    // A94: MSAA off, on by default, because the mod's document asks for it.
    const msaa = within(row).getByTestId("oiv-msaa");
    expect(msaa).toHaveTextContent("README - Install Guide.html");
    expect(within(msaa).getByRole("checkbox")).toBeChecked();
    fireEvent.click(within(msaa).getByRole("checkbox"));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("fv", "variant:oiv:msaa:P.oiv", "keep");
    });
    // M6a: optional add-ons, variants of one group, a blocked one.
    const addons = within(row).getByTestId("oiv-addons");
    expect(addons).toHaveTextContent("3, 1 seçili");
    expect(addons).toHaveTextContent("Trash Modifier — bir tanesini seç");
    expect(addons).toHaveTextContent("Çöp yoğunluğu: daha fazla çöp.");
    expect(addons).toHaveTextContent("Gameconfig'i GTAForge kendisi yönettiği için kurulmaz.");
    const boxes = () =>
      within(addons)
        .getAllByTestId("oiv-addon")
        .map((l) => within(l).getByRole("checkbox", { hidden: true }));
    expect(boxes()[1]).toBeChecked();
    expect(boxes()[2]).toBeDisabled();
    // The choices come first; notes and warnings are under "Ayrıntılar".
    expect(within(row).getByTestId("report-details")).not.toHaveAttribute("open");
    fireEvent.click(boxes()[0] as HTMLElement);
    // At once, without waiting for the app: the variant goes off.
    expect(boxes()[0]).toBeChecked();
    expect(boxes()[1]).not.toBeChecked();
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith(
        "fv",
        "variant:oiv:addon:Opt/17. Trash Modifier/More/INSTALL - More Trash Density.oiv",
        "on",
      );
    });
    // Search and "ticked only".
    const search = within(addons).getByRole("searchbox", { hidden: true });
    fireEvent.change(search, { target: { value: "gameconfig" } });
    expect(within(addons).getAllByTestId("oiv-addon")).toHaveLength(1);
    fireEvent.change(search, { target: { value: "" } });
    fireEvent.click(within(addons).getByLabelText(/Yalnızca seçilenler/));
    expect(within(addons).getAllByTestId("oiv-addon")).toHaveLength(1);
    // The finish screen: MSAA's old value, the upscaler tip, the add-ons;
    // the package's own ReShade build is not a part "left out".
    api.modsInstall.mockResolvedValue({
      txId: "tx1",
      packs: [],
      skipped: [`${first.analysis.modName}: NVE ReShade`],
      kept: [],
      msaaWas: "4,4",
    });
    fireEvent.click(await screen.findByRole("button", { name: /kur$/ }));
    expect(await screen.findByTestId("msaa-was")).toHaveTextContent("önceki: 4 / 4");
    expect(screen.getByTestId("upscaler-tip")).toHaveTextContent("Frame Generation’da 2x");
    expect(screen.getByTestId("upscaler-tip")).toHaveTextContent("Reflex");
    expect(screen.getByTestId("done-addons")).toHaveTextContent(
      "Kurulan eklentiler: Remove All Trash",
    );
    expect(screen.getByTestId("install-done")).toHaveTextContent("1 eklenti");
    expect(screen.queryByTestId("left-out")).toBeNull();
    expect(screen.queryByText(/Bilerek kurulmadı/)).toBeNull();
  });

  it("keeps an analysis that ends on another page, with its install button", async () => {
    let finish: (r: BatchReport) => void = () => undefined;
    api.modsPickFiles.mockResolvedValue(["big.zip"]);
    api.modsAnalyze.mockReturnValue(
      new Promise<BatchReport>((ok) => {
        finish = ok;
      }),
    );
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    await waitFor(() => {
      expect(api.modsAnalyze).toHaveBeenCalled();
    });
    fireEvent.click(screen.getByRole("link", { name: "Paketler" }));
    // The running analysis is seen from the other page.
    expect(await screen.findByTestId("background-work")).toHaveTextContent("Analiz sürüyor");
    finish(report);
    await waitFor(() => {
      expect(screen.queryByTestId("background-work")).not.toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("link", { name: "Kurulum" }));
    const summary = await screen.findByTestId("summary-bar");
    expect(within(summary).getByRole("button", { name: /kur$/ })).toBeEnabled();
  });

  it("maps unrecognised files by hand on the mapping screen", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const script: BatchReport = {
      ...report,
      conflicts: [],
      installable: 0,
      installableScripts: 0,
      mods: [
        {
          ...first,
          analysis: { ...first.analysis, claims: [], unclaimed: ["Tool/MyTool.asi"], readmes: [] },
          readmes: [],
          cleanName: "My Tool",
        },
      ],
    };
    api.modsPickFolder.mockResolvedValue(["C:\\Mods\\Tool"]);
    api.modsAnalyze.mockResolvedValue(script);
    const mapped = script.mods[0] ?? first;
    api.modsMapFile.mockResolvedValue({
      ...script,
      mapped: 1,
      mods: [{ ...mapped, mapped: { "Tool/MyTool.asi": "root" } }],
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Klasör seç/ }));
    expect(await screen.findByRole("button", { name: "Kurulacak bir şey yok" })).toBeDisabled();
    // Nothing recognised: no "0 araç" (owner, Lara).
    expect(screen.getByTestId("summary-bar")).toHaveTextContent("Kurulabilecek bir şey yok");
    expect(screen.getByTestId("summary-bar")).not.toHaveTextContent("0 araç");
    const row = screen.getByTestId("mod-report");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /My Tool/ }));
    fireEvent.click(within(row).getByRole("button", { name: "Elle eşle…" }));
    const dialog = await screen.findByRole("dialog", { name: /tanınmayan dosyalar/ });
    expect(dialog).toHaveTextContent("oyun açılınca çalıştırılır");
    // One choice per folder.
    expect(within(dialog).getAllByTestId("mapping-group")).toHaveLength(1);
    expect(within(dialog).getByTestId("mapping-group")).toHaveTextContent("Tool (1 dosya)");
    fireEvent.change(within(dialog).getByRole("combobox", { name: /Tool nereye/ }), {
      target: { value: "root" },
    });
    await waitFor(() => {
      expect(api.modsMapFile).toHaveBeenCalledWith("m1", "Tool/MyTool.asi", "root");
    });
    expect(await screen.findByRole("button", { name: "1 dosyayı kur" })).toBeEnabled();
    expect(screen.getByTestId("summary-bar")).toHaveTextContent("1 dosya elle eşlendi");
  });

  it("a failed install shows the error and keeps the report", async () => {
    api.modsPickFiles.mockResolvedValue(["x.zip"]);
    api.modsAnalyze.mockResolvedValue(report);
    api.modsInstall.mockRejectedValue({ code: "E_GAME_RUNNING", message: "GTA5.exe" });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    fireEvent.click(await screen.findByRole("button", { name: "1 aracı kur" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(screen.getByTestId("mod-report")).toBeInTheDocument();
    // A new archive starts clean: the old install's error goes away.
    fireEvent.click(screen.getByRole("button", { name: /Arşiv seç/ }));
    await waitFor(() => {
      expect(api.modsAnalyze).toHaveBeenCalledTimes(2);
    });
    await waitFor(() => {
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    });
  });
});

describe("dependency downloads in the drop (release-blockers 34, 35, 43)", () => {
  const shv: DroppedDep = {
    depId: "scripthookv",
    name: "Script Hook V",
    version: "3889.0",
    known: true,
    state: "new",
    canInstall: true,
    items: [{ path: "ScriptHookV.dll", replaces: false }],
    options: [
      { id: "args", file: "args.txt", defaultOn: true },
      { id: "trainer", file: "NativeTrainer.asi", defaultOn: false },
    ],
    leftOut: [{ file: "xinput1_4.dll", reason: "enhancedOnly" }],
    notes: [],
  };
  const lml: DroppedDep = {
    ...shv,
    depId: "lml",
    name: "Lenny's Mod Loader (LML)",
    version: "0.4",
    options: [],
    leftOut: [],
  };
  const none: BatchReport = { ...report, mods: [], conflicts: [], installable: 0 };

  it("installs only dependencies, with the boxes the user left", async () => {
    api.modsCurrent.mockResolvedValue({ ...none, deps: [lml, shv] });
    api.depsInstallDropped.mockResolvedValue([
      { id: "lml", name: "LML", version: "0.4" },
      { id: "scripthookv", name: "Script Hook V", version: "3889.0" },
    ]);
    renderAt("/");
    const row = await screen.findByTestId("dep-scripthookv");
    expect(row).toHaveTextContent("Kurulacak");
    expect(row).toHaveTextContent("Enhanced için, Legacy'de gerekmez.");
    const [on, args, trainer] = within(row).getAllByRole("checkbox");
    expect(on).toBeChecked();
    expect(args).toBeChecked();
    expect(trainer).not.toBeChecked();
    fireEvent.click(args as HTMLElement);
    fireEvent.click(screen.getByRole("button", { name: "2 bağımlılığı kur" }));
    expect(await screen.findByTestId("deps-done")).toHaveTextContent("Kuruldu: LML, Script Hook V");
    expect(api.depsInstallDropped).toHaveBeenCalledWith([
      { id: "lml", choices: { args: true, trainer: false } },
      { id: "scripthookv", choices: { args: false, trainer: false } },
    ]);
    expect(api.modsInstall).not.toHaveBeenCalled();
  });

  it("one already installed is said so and there is nothing to install", async () => {
    api.modsCurrent.mockResolvedValue({
      ...none,
      deps: [{ ...lml, state: "alreadyInstalled", canInstall: false }],
    });
    renderAt("/");
    const row = await screen.findByTestId("dep-lml");
    expect(row).toHaveTextContent("Zaten kurulu");
    expect(screen.getByText("Hepsi zaten kurulu, bir şey yapman gerekmiyor.")).toBeInTheDocument();
    expect(screen.queryByText(/Önce bunlar kurulur/)).toBeNull();
    expect(within(row).getByRole("checkbox")).toBeDisabled();
    expect(screen.queryByRole("button", { name: /bağımlılığı kur/ })).toBeNull();
  });

  it("dependencies go in before the mods; if one fails no mod is installed", async () => {
    api.modsCurrent.mockResolvedValue({ ...report, deps: [lml], lmlMissing: true });
    api.depsInstallDropped.mockRejectedValue({ code: "E_GAME_RUNNING", message: "x" });
    renderAt("/");
    // LML is in the same drop: no "LML first" warning.
    await screen.findByTestId("dep-lml");
    expect(screen.queryByTestId("lml-first")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "1 aracı kur" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(api.modsInstall).not.toHaveBeenCalled();

    api.depsInstallDropped.mockResolvedValue([{ id: "lml", name: "LML", version: "0.4" }]);
    api.modsInstall.mockResolvedValue({ txId: "t", packs: ["p"], skipped: [], kept: [] });
    fireEvent.click(screen.getByRole("button", { name: "1 aracı kur" }));
    expect(await screen.findByTestId("install-done")).toBeInTheDocument();
    expect(screen.getByTestId("deps-done")).toHaveTextContent("LML");
    expect(api.depsInstallDropped.mock.invocationCallOrder[1]).toBeLessThan(
      api.modsInstall.mock.invocationCallOrder[0] ?? 0,
    );
  });

  it("without LML, and with a lone gameconfig.xml, says what to download", async () => {
    api.modsCurrent.mockResolvedValue({ ...report, lmlMissing: true, bareGameconfig: true });
    api.depsOpenPage.mockResolvedValue(null);
    renderAt("/");
    const first = await screen.findByTestId("lml-first");
    expect(first).toHaveTextContent("Önce LML gerekli");
    fireEvent.click(within(first).getByRole("button"));
    expect(api.depsOpenPage).toHaveBeenCalledWith("lml");
    const bare = screen.getByTestId("bare-gameconfig");
    expect(bare).toHaveTextContent("LML için yetmez, LML paketi gerekir");
    // The download is refused: the way by hand and its page.
    api.depsDownload.mockRejectedValue({ code: "E_GAMECONFIG_NO_RELEASE", message: "3900" });
    fireEvent.click(within(bare).getByRole("button", { name: "İndir ve kur" }));
    expect(await within(bare).findByRole("alert")).toHaveTextContent("(3900)");
    expect(bare).toHaveTextContent("zip'i açmadan Kurulum sayfasına bırak");
    expect(api.depsConfirmInstall).not.toHaveBeenCalled();
    fireEvent.click(within(bare).getByRole("button", { name: "Resmî sayfayı aç" }));
    expect(api.depsOpenPage).toHaveBeenLastCalledWith("gameconfig-lml");
  });

  it("cars without a gameconfig are warned about, unless its package is in the drop", async () => {
    if (!report.limits) throw new Error("fixture");
    const limits = { ...report.limits, handlingStatus: "noGameconfig" as const };
    const cars = { ...report, limits, limitsManaged: false };
    api.modsCurrent.mockResolvedValue(cars);
    renderAt("/");
    expect(await screen.findByTestId("limit-notes")).toHaveTextContent(
      "Oyunda gameconfig modu yok",
    );
    // One click: downloaded, installed, and the report is made again.
    api.depsDownload.mockResolvedValue({ depId: "gameconfig-lml" });
    api.depsConfirmInstall.mockResolvedValue({ txId: "t", launchedInstaller: false });
    api.modsCurrent.mockResolvedValue({ ...cars, limitsManaged: true });
    expect(api.depsDownload).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "İndir ve kur" }));
    await waitFor(() => {
      expect(screen.queryByText(/Oyunda gameconfig modu yok/)).toBeNull();
    });
    expect(api.depsDownload).toHaveBeenCalledWith("gameconfig-lml");
    expect(api.depsConfirmInstall).toHaveBeenCalledWith("gameconfig-lml");
    cleanup();
    useInstallSession.getState().reset();
    api.modsCurrent.mockResolvedValue({ ...cars, deps: [{ ...lml, depId: "gameconfig-lml" }] });
    renderAt("/");
    expect(await screen.findByTestId("limit-notes")).not.toHaveTextContent("gameconfig modu yok");
  });
});

describe("install progress", () => {
  it("shows each archive's stage, finished cards early, errors per archive and cancel", async () => {
    let push: (p: ItemProgress) => void = () => undefined;
    api.onModsProgress.mockImplementation((h: unknown) => {
      push = h as (p: ItemProgress) => void;
      return Promise.resolve(() => undefined);
    });
    let finish: (r: BatchReport) => void = () => undefined;
    api.modsPickFiles.mockResolvedValue(["a.zip", "b.7z"]);
    api.modsAnalyze.mockReturnValue(
      new Promise<BatchReport>((res) => {
        finish = res;
      }),
    );
    api.modsCancel.mockResolvedValue(null);
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    await waitFor(() => {
      expect(api.modsAnalyze).toHaveBeenCalled();
    });
    const base = { total: 2, path: "", code: null, message: null, report: null };
    act(() => {
      push({ ...base, index: 0, name: "a.zip", stage: "done", report: report.mods[0] ?? null });
      push({ ...base, index: 1, name: "b.7z", stage: "unpacking" });
    });
    const strip = await screen.findByTestId("analysis-strip");
    expect(strip).toHaveTextContent("1 / 2 arşiv analiz ediliyor");
    expect(within(strip).getByLabelText("a.zip · bitti")).toHaveAttribute("data-stage", "done");
    expect(within(strip).getByLabelText("b.7z · açılıyor")).toBeInTheDocument();
    expect(await screen.findByTestId("mod-report")).toHaveTextContent("BMW M3 test");

    fireEvent.click(screen.getByRole("button", { name: "İptal" }));
    await waitFor(() => {
      expect(api.modsCancel).toHaveBeenCalled();
    });
    act(() => {
      push({
        ...base,
        index: 1,
        name: "b.7z",
        stage: "failed",
        code: "E_INTAKE_ENCRYPTED",
        message: "b.7z",
      });
    });
    expect(await screen.findByTestId("failed-archive")).toHaveTextContent(
      "Arşiv şifreli: b.7z. Bu arşivi kendin açıp klasörü buraya bırak.",
    );
    // Every archive is done, the report is still being put together.
    expect(screen.getByTestId("analysis-strip")).toHaveTextContent("Rapor hazırlanıyor…");

    act(() => {
      finish({ ...report, failures: [{ path: "b.7z", code: "E_INTAKE_ENCRYPTED", message: "x" }] });
    });
    expect(await screen.findByRole("button", { name: "1 aracı kur" })).toBeEnabled();
    // The strip closes into a one-line summary that opens the details.
    const summary = await screen.findByTestId("analysis-summary", {}, { timeout: 2000 });
    expect(summary).toHaveTextContent(/2 arşiv analiz edildi · [\d,]+ sn · 1 hatalı/);
    fireEvent.click(summary);
    expect(screen.getByTestId("analysis-strip")).toHaveTextContent("b.7z");
  });
});

describe("compatibility (M3.5)", () => {
  it("an incompatible mod starts unticked; the summary and install follow the ticks", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const ok = {
      ...first,
      installable: 1,
      installableScripts: 0,
      compat: {
        label: "unknown" as const,
        reasons: [{ code: "nothing_checkable", args: [] }],
        hints: [{ code: "readme_build", args: ["3095"] }],
        defaultInstall: true,
      },
    };
    const bad = {
      ...first,
      cleanName: "Old Map",
      analysis: { ...first.analysis, modId: "m2", modName: "old.zip" },
      installable: 1,
      installableScripts: 0,
      compat: {
        label: "knownIssue" as const,
        reasons: [{ code: "known_issue", args: ["crash on load", "owner test"] }],
        hints: [],
        defaultInstall: false,
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 2,
      mods: [ok, bad],
    });
    api.modsInstall.mockResolvedValue({ txId: "t", packs: ["gfveh001"], skipped: [], kept: [] });
    renderAt("/");
    const rows = await screen.findAllByTestId("mod-report");
    const [first_, second] = rows as [HTMLElement, HTMLElement];
    expect(within(first_).getByTestId("compat")).toHaveTextContent("Henüz test edilmedi");
    expect(within(first_).getByTestId("compat")).toHaveAttribute(
      "title",
      expect.stringContaining("Yazar build 3095 diyor (sadece bilgi)."),
    );
    expect(within(second).getByTestId("compat")).toHaveTextContent(
      "⚠ Bu sürümle sorun çıkardığı biliniyor",
    );
    // The reason is on the card, not only on hover.
    expect(within(second).getByTestId("known-problems")).toHaveTextContent(
      "Bilinen sorun: crash on load.",
    );
    expect(within(first_).queryByTestId("known-problems")).toBeNull();
    const box = within(second).getByRole("checkbox", { name: "Old Map kurulsun" });
    expect(box).not.toBeChecked();
    expect(screen.getByTestId("summary-bar")).toHaveTextContent("1 araç");
    // "Yine de kur": tick it.
    fireEvent.click(box);
    expect(screen.getByTestId("summary-bar")).toHaveTextContent("2 araç");
    fireEvent.click(box);
    fireEvent.click(screen.getByRole("button", { name: "1 aracı kur" }));
    await waitFor(() => {
      expect(api.modsInstall).toHaveBeenCalledWith(["m2"]);
    });
    // The result shows only what was installed (owner, M3.5 test K2).
    const done = await screen.findByTestId("install-done");
    expect(done).not.toHaveTextContent("Old Map");
    expect(done).toHaveTextContent("1 araç");
  });

  it("an archive already installed is named, unticked, and can be installed again (M6)", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const fresh = {
      ...first,
      cleanName: "New Car",
      analysis: { ...first.analysis, modId: "n1", modName: "new.zip" },
      installable: 1,
      installedAs: null,
    };
    const old = {
      ...first,
      cleanName: "Old Car",
      analysis: { ...first.analysis, modId: "o1", modName: "old.zip" },
      installable: 1,
      installedAs: "Annis Old Car",
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 2,
      mods: [fresh, old],
    });
    api.modsInstall.mockResolvedValue({ txId: "t", packs: ["gfveh001"], skipped: [], kept: [] });
    renderAt("/");
    const rows = await screen.findAllByTestId("mod-report");
    const row = rows[1] as HTMLElement;
    expect(within(row).getByTestId("already-installed")).toHaveTextContent(
      "Zaten kurulu (Garaj'da: Annis Old Car)",
    );
    expect(within(row).getByRole("checkbox", { name: "Old Car kurulsun" })).not.toBeChecked();
    expect(screen.getByTestId("summary-bar")).toHaveTextContent("1 araç");
    // "Yine de yeniden kur" ticks it; the install asks for it again.
    fireEvent.click(within(row).getByRole("button", { name: "Yine de yeniden kur" }));
    expect(within(row).getByRole("checkbox", { name: "Old Car kurulsun" })).toBeChecked();
    expect(within(row).getByTestId("already-installed")).toHaveTextContent("Yeniden kurulacak");
    fireEvent.click(screen.getByRole("button", { name: "2 aracı kur" }));
    await waitFor(() => {
      expect(api.modsInstall).toHaveBeenCalledWith([], ["o1"]);
    });
  });

  it("without the choice, the installed archive stays out and the rest installs (M6)", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const fresh = { ...first, analysis: { ...first.analysis, modId: "n1" }, installable: 1 };
    const old = {
      ...first,
      cleanName: "Old Car",
      analysis: { ...first.analysis, modId: "o1" },
      installable: 1,
      installedAs: "Old Car",
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 2,
      mods: [fresh, old],
    });
    api.modsInstall.mockResolvedValue({ txId: "t", packs: ["gfveh001"], skipped: [], kept: [] });
    renderAt("/");
    await screen.findAllByTestId("mod-report");
    fireEvent.click(screen.getByRole("button", { name: "1 aracı kur" }));
    await waitFor(() => {
      expect(api.modsInstall).toHaveBeenCalledWith(["o1"]);
    });
  });
});

describe("superhero script suits (A112)", () => {
  it("lists each suit's model as installed or not", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      mods: [
        {
          ...first,
          suitModels: [
            { suit: "Keep Player", model: "player", installed: null },
            { suit: "Brightburn", model: "Brightburn", installed: false },
            { suit: "Homelander", model: "homelander", installed: true },
          ],
        },
      ],
    });
    renderAt("/");
    const box = await screen.findByTestId("suit-models");
    const rows = within(box).getAllByTestId("suit-model");
    expect(rows[0]).toHaveTextContent("Keep Player — player · mevcut oyuncu, model gerekmez");
    expect(rows[1]).toHaveTextContent(
      "Brightburn — Brightburn · kurulu değil — bu kostüm için ayrı bir karakter modu gerekiyor",
    );
    expect(rows[2]).toHaveTextContent("Homelander — homelander · kurulu");
  });
});

describe("add-on peds (A105)", () => {
  const first = report.mods[0];
  if (!first) throw new Error("fixture");
  const ped = (title: string, off: boolean) => ({
    handler: "ped",
    kind: "pedAddon" as const,
    title,
    files: [`${title}.ytd`],
    ignored: [],
    score: 95,
    evidence: [{ code: "ped_files_found", args: [title] }],
    // A110: an outfit on the owner's known-problem list.
    warnings: off ? [{ code: "ped_known_issue", args: ["oyunu takıyor"] }] : [],
    infos: [
      { code: "ped_spawn_name", args: [title] },
      ...(off ? [{ code: "part_off", args: [title] }] : []),
    ],
    needs: ["lml"],
    question: null,
    blocker: null,
    detail: {
      type: "map" as const,
      dlcName: `gfped_${title.toLowerCase()}`,
      device: null,
      ymaps: 0,
      ytyps: 0,
      collisions: 0,
      models: 3,
      textures: 1,
      archives: 2,
      vehicles: false,
      packRefs: [],
      peds: [title],
      pedLabel: title === "Mai" ? "Korean Style Custom" : null,
      pedAlt: "Closed Eyes",
    },
  });
  it("gives each outfit its own tick box and counts them as characters", async () => {
    const mai = {
      ...first,
      cleanName: "Mai Shiranui V",
      installable: 0,
      installableScripts: 0,
      installableMaps: 1,
      analysis: {
        ...first.analysis,
        modId: "mai",
        modName: "Mai.rar",
        claims: [ped("Mai", false), ped("MaiS", true)],
      },
      pedPictures: { Mai: "data:image/jpeg;base64,AAAA" },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 1,
      mods: [mai],
    });
    api.modsAnswer.mockImplementation(() => new Promise(() => undefined));
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    const ticks = within(row)
      .getAllByTestId("ped-tick")
      .map((r) => within(r).getByRole("checkbox"));
    expect(ticks).toHaveLength(2);
    // The alternative texture: only under an outfit that is installed (A106).
    const alts = within(row).getAllByTestId("ped-alt");
    expect(alts).toHaveLength(1);
    expect(alts[0]).toHaveTextContent("Alternatif doku: Closed Eyes");
    expect(ticks[0]).toBeChecked();
    expect(ticks[1]).not.toBeChecked();
    const rows = within(row).getAllByTestId("ped-tick");
    expect(rows[0]).toHaveTextContent("Korean Style Custom");
    expect(rows[0]).toHaveTextContent("Spawn adı: Mai");
    expect(within(rows[0] as HTMLElement).getByTestId("ped-picture")).toBeInTheDocument();
    // No description: the model name stays, no picture either.
    expect(rows[1]).toHaveTextContent("MaiSSpawn adı: MaiS");
    expect(within(row).getAllByTestId("ped-known-issue")).toHaveLength(1);
    expect(within(row).getByTestId("ped-known-issue")).toHaveTextContent(
      "Bilinen sorun, varsayılan olarak kurulmuyor: oyunu takıyor",
    );
    expect(within(rows[1] as HTMLElement).queryByTestId("ped-picture")).not.toBeInTheDocument();
    const bar = screen.getByTestId("summary-bar");
    expect(bar).toHaveTextContent("1 karakter (ped)");
    expect(bar).not.toHaveTextContent("harita");
    fireEvent.click(ticks[1] as HTMLElement);
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("mai", "variant:ped-off:mais", "install");
    });
    fireEvent.click(within(alts[0] as HTMLElement).getByRole("checkbox"));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("mai", "variant:ped-alt:mai", "on");
    });
  });

  it("a ready ped pack shows its spawn name and asks no female / male question", async () => {
    const pack = {
      ...ped("jdoe_ped", false),
      evidence: [{ code: "ped_pack_found", args: ["jdoe_ped"] }],
      infos: [{ code: "ped_pack_spawn_name", args: ["jdoe_ped"] }],
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 1,
      mods: [
        {
          ...first,
          installable: 0,
          installableMaps: 1,
          analysis: {
            ...first.analysis,
            modId: "pack",
            claims: [{ ...pack, detail: { ...pack.detail, pedMale: false, pedAlt: null } }],
          },
        },
      ],
    });
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("ped-tick")).toHaveTextContent("Spawn adı: jdoe_ped");
    expect(within(row).queryByTestId("ped-gender")).toBeNull();
    expect(within(row).queryByTestId("ped-gender-change")).toBeNull();
    expect(screen.getByTestId("summary-bar")).toHaveTextContent("1 karakter (ped)");
  });

  it("offers a streamed ped's alternative parts by plain name, one of a clash (A114)", async () => {
    const lara = ped("LaraX", false);
    const part = (
      key: string,
      label: string,
      on: boolean,
      excludes: string[],
      texture = false,
    ) => ({
      key,
      label,
      texture,
      on,
      excludes,
    });
    const mod = {
      ...first,
      cleanName: "Lara",
      installable: 0,
      installableScripts: 0,
      installableMaps: 2,
      analysis: {
        ...first.analysis,
        modId: "lara",
        modName: "Lara.zip",
        claims: [
          {
            ...lara,
            detail: {
              ...lara.detail,
              pedAlt: null,
              pedStreamed: true,
              pedParts: [
                part("jacket", "Denim Jacket", true, ["holster"]),
                part("legging", "Legging", false, [], true),
                part("holster", "Weapon Holster", false, ["jacket"]),
              ],
            },
          },
          {
            ...lara,
            kind: "menyooPlacement" as const,
            title: "Menyoo outfits",
            question: null,
            blocker: null,
            warnings: [],
            detail: {
              type: "placement" as const,
              rel: "Extras/o/a.xml",
              target: "menyooStuff/Outfit/a.xml",
              placements: 0,
              tool: "menyooOutfit",
              more: Array.from({ length: 6 }, (_, i) => ({
                rel: `Extras/o/${String(i)}.xml`,
                target: `menyooStuff/Outfit/${String(i)}.xml`,
              })),
            },
          },
        ],
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 2,
      mods: [mod],
    });
    api.modsAnswer.mockImplementation(() => new Promise(() => undefined));
    renderAt("/");
    const box = await screen.findByTestId("ped-parts");
    // Saved outfits are not a map pack (owner, Lara).
    const bar = screen.getByTestId("summary-bar");
    expect(bar).toHaveTextContent("Menyoo kıyafetleri (7)");
    expect(bar).not.toHaveTextContent("harita");
    expect(box).toHaveTextContent("Alternatif parçalar");
    const rows = within(box).getAllByTestId("ped-part");
    expect(rows.map((r) => r.textContent)).toEqual(["Kot ceket", "Tayt (doku)", "Silah kılıfı"]);
    expect(box).not.toHaveTextContent(".ydd");
    fireEvent.click(within(rows[2] as HTMLElement).getByRole("checkbox"));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("lara", "variant:ped-part:larax:jacket", "off");
    });
    expect(api.modsAnswer).toHaveBeenCalledWith("lara", "variant:ped-part:larax:holster", "on");
  });

  it("an unticked outfit is a choice: not listed as an error when done (M6)", async () => {
    const mai = {
      ...first,
      cleanName: "Mai Shiranui V",
      installable: 0,
      installableScripts: 0,
      installableMaps: 1,
      analysis: {
        ...first.analysis,
        modId: "mai",
        modName: "Mai.rar",
        claims: [ped("Mai", false), ped("MaiS", true)],
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 1,
      mods: [mai],
    });
    api.modsInstall.mockResolvedValue({
      txId: "t",
      packs: [],
      skipped: ["Mai.rar: MaiS", "Mai.rar: Broken"],
      kept: [],
    });
    renderAt("/");
    await screen.findByTestId("mod-report");
    fireEvent.click(screen.getByRole("button", { name: "1 karakteri kur" }));
    const done = await screen.findByTestId("install-done");
    expect(done).not.toHaveTextContent("MaiS");
    // A real failure is still listed.
    expect(done).toHaveTextContent("Kurulmadı: Mai.rar: Broken");
  });
});

describe("add-on peds: one female / male question per mod (M6)", () => {
  const first = report.mods[0];
  if (!first) throw new Error("fixture");
  const ped = (title: string, answered: boolean) => ({
    handler: "ped",
    kind: "pedAddon" as const,
    title,
    files: [`${title}/${title}.ytd`],
    ignored: [],
    score: 95,
    evidence: [{ code: "ped_files_found", args: [title] }],
    warnings: [],
    infos: [{ code: "ped_spawn_name", args: [title] }],
    needs: ["lml"],
    question: answered
      ? null
      : {
          key: `variant:ped:${title.toLowerCase()}`,
          code: "ped_gender",
          options: ["female", "male"].map((o) => ({
            id: o,
            label: { code: `ped_gender_${o}`, args: [title] },
          })),
          suggested: null,
        },
    blocker: null,
    detail: {
      type: "map" as const,
      dlcName: `gfped_${title.toLowerCase()}`,
      device: null,
      ymaps: 0,
      ytyps: 0,
      collisions: 0,
      models: 3,
      textures: 1,
      archives: 2,
      vehicles: false,
      packRefs: [],
      peds: [title],
      pedLabel: title,
      ...(answered ? { pedMale: true } : {}),
    },
  });
  const spidey = (answered: boolean) => ({
    ...first,
    cleanName: "Spider-Man",
    installable: 0,
    installableScripts: 0,
    installableMaps: answered ? 2 : 0,
    installableReplaces: 0,
    analysis: {
      ...first.analysis,
      modId: "sm",
      modName: "Spider-Man.rar",
      claims: [ped("Homecoming", answered), ped("Symbiote", answered)],
    },
  });

  it("asks once on the card, counts the outfits and says a choice is needed", async () => {
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 0,
      mods: [spidey(false)],
    });
    api.modsAnswer.mockImplementation(() => new Promise(() => undefined));
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    const box = within(row).getByTestId("ped-gender");
    expect(box).toHaveTextContent("Bu karakter erkek mi, kadın mı?");
    const bar = screen.getByTestId("summary-bar");
    expect(bar).toHaveTextContent("2 karakter (ped)");
    expect(bar).toHaveTextContent("seçim gerekiyor");
    expect(bar).not.toHaveTextContent("araç");
    expect(bar).not.toHaveTextContent("uyarı · ");
    expect(screen.getByRole("button", { name: "Önce seçim yap" })).toBeDisabled();
    // Nothing left untranslated, and no "streamed" anywhere.
    expect(document.body.textContent).not.toMatch(/\{\{|streamed/i);
    fireEvent.click(within(box).getByRole("button", { name: "Erkek" }));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("sm", "variant:ped-gender", "male");
    });
  });

  it("after the answer installs the characters, each outfit can change", async () => {
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 2,
      mods: [spidey(true)],
    });
    api.modsAnswer.mockImplementation(() =>
      Promise.resolve({
        ...report,
        conflicts: [],
        installable: 0,
        installableMaps: 2,
        mods: [spidey(true)],
      }),
    );
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    // The choice stays visible on the card, the current one highlighted.
    const box = within(row).getByTestId("ped-gender");
    expect(box).toHaveTextContent("Karakter türü: Erkek");
    expect(within(box).getByRole("button", { name: "Erkek" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(within(box).getByRole("button", { name: "Kadın" })).toHaveAttribute(
      "aria-pressed",
      "false",
    );
    expect(screen.getByRole("button", { name: "2 karakteri kur" })).toBeEnabled();
    const rows = within(row).getAllByTestId("ped-tick");
    expect(rows[0]).toHaveTextContent("Erkek");
    expect(document.body.textContent).not.toMatch(/\{\{|streamed/i);
    fireEvent.click(within(rows[1] as HTMLElement).getByTestId("ped-gender-change"));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("sm", "variant:ped:symbiote", "female");
    });
    // Unticking an outfit and the card's other choice go through as answers.
    const ticks = rows.map((r) => within(r).getByRole("checkbox"));
    fireEvent.click(ticks[1] as HTMLElement);
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("sm", "variant:ped-off:symbiote", "skip");
    });
    fireEvent.click(within(box).getByRole("button", { name: "Kadın" }));
    await waitFor(() => {
      expect(api.modsAnswer).toHaveBeenCalledWith("sm", "variant:ped-gender", "female");
      expect(api.modsAnswer).not.toHaveBeenCalledWith("sm", "variant:ped:homecoming", "female");
    });
  });
});

describe("add-on weapons (M6)", () => {
  it("shows the spawn name as a plate, counts a weapon and explains Menyoo in the Garage", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const gun = {
      ...first,
      cleanName: "Automatic Pistol",
      installable: 0,
      installableScripts: 0,
      installableMaps: 1,
      analysis: {
        ...first.analysis,
        modId: "gun",
        modName: "slick.zip",
        claims: [
          {
            handler: "weapon",
            kind: "weaponAddon" as const,
            title: "AUTOMATICPISTOL",
            files: ["slick_automaticpistol/dlc.rpf"],
            ignored: [],
            score: 95,
            evidence: [{ code: "weapon_pack_found", args: ["WEAPON_AUTOMATICPISTOL"] }],
            warnings: [],
            infos: [{ code: "weapon_spawn_name", args: ["WEAPON_AUTOMATICPISTOL"] }],
            needs: ["lml"],
            question: null,
            blocker: null,
            detail: {
              type: "map" as const,
              dlcName: "AUTOMATICPISTOL",
              device: "dlc_automaticpistol",
              ymaps: 0,
              ytyps: 0,
              collisions: 0,
              models: 7,
              textures: 2,
              archives: 14,
              vehicles: false,
              packRefs: [],
              weapons: ["WEAPON_AUTOMATICPISTOL"],
            },
          },
        ],
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 1,
      mods: [gun],
    });
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("weapon-plates")).toHaveTextContent("Spawn adı:");
    expect(within(within(row).getByTestId("weapon-plates")).getByTestId("plate")).toHaveAttribute(
      "title",
      expect.stringContaining("WEAPON_AUTOMATICPISTOL"),
    );
    const bar = screen.getByTestId("summary-bar");
    expect(bar).toHaveTextContent("1 silah");
    expect(bar).not.toHaveTextContent("harita");
  });
});

describe("map packs (M4)", () => {
  it("shows a map pack, counts it and lists the result; replacements are only explained", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const map = {
      ...first,
      cleanName: "Beach Bar",
      installable: 0,
      installableScripts: 0,
      installableMaps: 1,
      analysis: {
        ...first.analysis,
        modId: "map1",
        modName: "Beach Bar.zip",
        claims: [
          {
            handler: "map",
            kind: "mapAddon" as const,
            title: "beachbar",
            files: ["beachbar/dlc.rpf"],
            ignored: [],
            score: 95,
            evidence: [{ code: "map_files_found", args: ["3", "1"] }],
            warnings: [],
            infos: [{ code: "map_own_pack", args: ["beachbar"] }],
            needs: ["lml"],
            question: null,
            blocker: null,
            detail: {
              type: "map" as const,
              dlcName: "beachbar",
              device: "dlc_beachbar",
              ymaps: 3,
              ytyps: 1,
              collisions: 2,
              models: 4,
              textures: 2,
              archives: 2,
              vehicles: false,
              packRefs: [],
            },
          },
        ],
      },
    };
    const replace = {
      ...first,
      cleanName: "Hills Fix",
      installable: 0,
      installableScripts: 0,
      installableMaps: 0,
      analysis: {
        ...first.analysis,
        modId: "rep1",
        modName: "Hills Fix.zip",
        claims: [],
        unclaimed: ["x64i.rpf/levels/gta5/hills/area.ymap"],
        infos: [{ code: "loose_map_wait", args: ["area.ybn"] }],
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 1,
      mods: [map, replace],
    });
    api.modsInstall.mockResolvedValue({
      txId: "t",
      packs: [],
      skipped: [],
      kept: [],
      restored: ["scripts/Doors/Settings.ini"],
    });
    renderAt("/");
    const rows = await screen.findAllByTestId("mod-report");
    expect(rows[0]).toHaveTextContent("Harita paketi olarak tanındı");
    const rep = rows[1] as HTMLElement;
    fireEvent.click(within(rep).getByRole("button", { expanded: false, name: /Hills Fix/ }));
    expect(rep).toHaveTextContent(
      "Yalnızca çarpışma dosyaları (area.ybn): oyundaki bir harita bloğuna ait değiller ve yanlarında yerleşim (.ymap) yok; kurulmaz",
    );
    expect(screen.getByTestId("summary-bar")).toHaveTextContent("1 harita parçası");
    fireEvent.click(screen.getByRole("button", { name: "1 parçayı kur" }));
    const done = await screen.findByTestId("install-done");
    expect(done).toHaveTextContent("1 harita parçası kuruldu");
    expect(within(done).getByTestId("restored")).toHaveTextContent(
      "Kendi ayarların korundu: scripts/Doors/Settings.ini",
    );
    expect(done).not.toHaveTextContent("araç");
  });

  it("the result counts the mods when several kinds were installed (M5d)", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const mapClaim = {
      handler: "map",
      kind: "mapAddon" as const,
      title: "nopool",
      files: ["Singleplayer/dlc.rpf"],
      ignored: [],
      score: 95,
      evidence: [],
      warnings: [],
      infos: [],
      needs: ["lml"],
      question: null,
      blocker: null,
      detail: {
        type: "map" as const,
        dlcName: "nopool",
        device: "dlc_nopool",
        ymaps: 1,
        ytyps: 0,
        collisions: 1,
        models: 0,
        textures: 0,
        archives: 2,
        vehicles: false,
        packRefs: [],
      },
    };
    const mapMod = (id: string, name: string) => ({
      ...first,
      cleanName: name,
      installable: 0,
      installableScripts: 0,
      installableMaps: 1,
      analysis: { ...first.analysis, modId: id, modName: `${name}.zip`, claims: [mapClaim] },
    });
    const flood = {
      ...mapMod("rep1", "Flood"),
      installableMaps: 0,
      installableReplaces: 1,
      analysis: {
        ...first.analysis,
        modId: "rep1",
        modName: "Flood.zip",
        claims: [
          {
            ...mapClaim,
            handler: "replace",
            kind: "replace" as const,
            title: "water.xml",
            files: ["water.xml"],
            detail: {
              type: "replace" as const,
              category: "data" as const,
              model: "water.xml",
              files: [{ rel: "water.xml", target: "water.xml" }],
              keepInstalled: false,
            },
          },
        ],
      },
    };
    api.modsAnalyze.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 2,
      installableReplaces: 1,
      mods: [
        mapMod("m1", "Pink Cage"),
        // A map mod with a collision replacement: counted as a part too.
        {
          ...mapMod("m2", "Police VW"),
          analysis: {
            ...first.analysis,
            modId: "m2",
            modName: "Police VW.zip",
            claims: [mapClaim, ...flood.analysis.claims],
          },
        },
        flood,
      ],
    });
    api.modsInstall.mockResolvedValue({ txId: "t", packs: [], skipped: [], kept: [] });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    fireEvent.click(await screen.findByRole("button", { name: "3 parçayı kur" }));
    const done = await screen.findByTestId("install-done");
    expect(done).toHaveTextContent("3 mod kuruldu: 2 harita paketi, 2 değiştirme");
  });

  it("disk usage: a running scan shows progress; a failed scan shows its error", async () => {
    let progress: (n: number) => void = () => undefined;
    api.onDiskUsageProgress.mockImplementation((h) => {
      progress = h;
      return Promise.resolve(() => undefined);
    });
    let fail: (e: unknown) => void = () => undefined;
    api.diskUsageCached.mockResolvedValue(null);
    api.diskUsageScan.mockReturnValue(
      new Promise((_, reject) => {
        fail = reject;
      }),
    );
    renderAt("/doctor?tab=disk");
    fireEvent.click(await screen.findByRole("button", { name: "Yenile" }));
    expect(await screen.findByTestId("disk-progress")).toBeInTheDocument();
    act(() => {
      progress(250);
    });
    expect(screen.getByTestId("disk-progress")).toHaveTextContent("250 klasör ve dosya tarandı");
    expect(screen.queryByText(/Henüz taranmadı/)).not.toBeInTheDocument();
    act(() => {
      fail({ code: "E_NO_GAME", message: "no game selected" });
    });
    expect(await screen.findByTestId("disk-error")).toBeInTheDocument();
    expect(screen.queryByTestId("disk-progress")).not.toBeInTheDocument();
  });

  it("the report shows each mod's install size and the total against free space", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    api.modsAnalyze.mockResolvedValue({
      ...report,
      mods: [{ ...first, installBytes: 300 * 1024 * 1024 }],
      installBytes: 300 * 1024 * 1024,
      freeBytes: 50 * 1024 * 1024 * 1024,
    });
    api.modsPickFiles.mockResolvedValue(["C:\\Downloads\\car.rar"]);
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const card = await screen.findByTestId("mod-report");
    expect(within(card).getByTestId("install-size")).toHaveTextContent("Kurulunca 300 MB");
    expect(screen.getByTestId("install-total")).toHaveTextContent(
      "Toplam: 300 MB · Diskte boş: 50 GB",
    );
  });

  it("disk usage: opens from the last scan, Refresh scans, drills down to a mod and its Garage card", async () => {
    const MB = 1024 * 1024;
    const usage: DiskUsage = {
      mods: {
        key: "mods",
        label: "mods",
        apparent: 900 * MB,
        real: 100 * MB,
        children: [
          {
            key: "group:vehicle",
            label: "vehicle",
            apparent: 900 * MB,
            real: 100 * MB,
            children: [
              {
                key: "mod:car1",
                label: "BMW M3",
                modId: "car1",
                apparent: 900 * MB,
                real: 100 * MB,
                children: [],
              },
            ],
          },
        ],
      },
      store: {
        key: "folder:store",
        label: "store",
        apparent: 800 * MB,
        real: 800 * MB,
        children: [],
      },
      backups: {
        key: "folder:backups",
        label: "backups",
        apparent: 2 * MB,
        real: 2 * MB,
        children: [],
      },
      lml: { key: "folder:lml", label: "lml", apparent: 950 * MB, real: 950 * MB, children: [] },
      totalApparent: 1702 * MB,
      totalReal: 902 * MB,
      scannedAt: 1000,
    };
    api.diskUsageCached.mockResolvedValue(null);
    api.diskUsageScan.mockResolvedValue(usage);
    api.modsInstalled.mockResolvedValue([
      {
        id: "car1",
        name: "bmw.rar",
        displayName: "BMW M3",
        cleanName: "bmw",
        thumbnail: null,
        sizeBytes: 900 * MB,
        installedAt: 1000,
        parts: [],
      } satisfies InstalledMod,
    ]);
    renderAt("/doctor?tab=disk");
    expect(await screen.findByText(/Henüz taranmadı/)).toBeInTheDocument();
    expect(api.diskUsageScan).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Yenile" }));
    expect(await screen.findByTestId("total-real")).toHaveTextContent("902 MB");
    expect(screen.getByTestId("total-apparent")).toHaveTextContent("1.7 GB");
    expect(screen.getByText(/sabit bağlantı \(hard link\)/)).toBeInTheDocument();
    // Store first (largest real use), the lml folder apart, not in the total.
    const rows = screen.getAllByTestId(/^usage-(mods|folder)/);
    expect(rows[0]).toHaveTextContent("Mod deposu");
    expect(screen.getByTestId("usage-lml")).toHaveTextContent("Oyunun lml klasörü");
    fireEvent.click(within(screen.getByTestId("usage-mods")).getByRole("button"));
    fireEvent.click(within(screen.getByTestId("usage-group:vehicle")).getByRole("button"));
    const car = screen.getByTestId("usage-mod:car1");
    expect(car).toHaveTextContent("BMW M3");
    expect(car).toHaveTextContent("800 MB sabit bağlantı");
    fireEvent.click(within(car).getByRole("link", { name: "Garaj'da aç" }));
    expect(await screen.findByTestId("details-panel")).toBeInTheDocument();
  });

  it("a Menyoo placement is a part with a load hint; without Menyoo it is blocked", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const claim = {
      handler: "map",
      kind: "menyooPlacement" as const,
      title: "chalet.xml",
      files: ["GTA5/chalet.xml"],
      ignored: [],
      score: 95,
      evidence: [{ code: "menyoo_placements", args: ["chalet.xml", "57"] }],
      warnings: [],
      infos: [{ code: "menyoo_load_hint", args: ["chalet"] }],
      needs: ["menyoo"],
      question: null,
      blocker: { code: "menyoo_missing", args: ["menyooStuff/Spooner/chalet.xml"] },
      detail: {
        type: "placement" as const,
        rel: "GTA5/chalet.xml",
        target: "menyooStuff/Spooner/chalet.xml",
        placements: 57,
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      mods: [
        {
          ...first,
          cleanName: "Chalet",
          installable: 0,
          installableScripts: 0,
          installableMaps: 0,
          analysis: { ...first.analysis, modId: "ch1", modName: "Chalet.rar", claims: [claim] },
        },
      ],
    });
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    expect(row).toHaveTextContent("Menyoo yerleşimi olarak tanındı");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /Chalet/ }));
    expect(row).toHaveTextContent("Manage Saved Files → chalet → Load Placements");
    expect(row).toHaveTextContent("Menyoo kurulu değil");
  });

  it("the report names every kind of a mod with several parts", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const base = first.analysis.claims[0];
    if (!base) throw new Error("fixture");
    const script = {
      ...base,
      kind: "scriptDotNet" as const,
      title: "Doors.dll",
      detail: {
        type: "script" as const,
        runtime: "shvdn3" as const,
        shvdnVersion: "3.7.0.0",
        assembly: null,
        libraries: [],
        imports: [],
        files: [{ rel: "scripts/Doors.dll", target: "scripts/Doors.dll" }],
      },
    };
    const map = {
      ...base,
      kind: "mapAddon" as const,
      title: "hood",
      detail: {
        type: "map" as const,
        dlcName: "hood",
        device: "dlc_hood",
        ymaps: 1,
        ytyps: 0,
        collisions: 1,
        models: 0,
        textures: 0,
        archives: 2,
        vehicles: false,
        packRefs: [],
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      mods: [
        {
          ...first,
          location: { x: -283, y: -1635, z: 32.5, source: "facts" as const },
          settings: [
            {
              file: "scripts/Doors/Settings.ini",
              section: "Blips",
              key: "EnableDoorBlips",
              suggested: "true",
              about: "doorBlips",
              current: "false",
              shipped: "false",
            },
          ],
          analysis: { ...first.analysis, claims: [script, map] },
        },
      ],
    });
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("confidence")).toHaveTextContent(
      "ScriptHookVDotNet script’i + Harita paketi olarak tanındı",
    );
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /BMW M3 test/ }));
    expect(row).toHaveTextContent("Konum: -283.0, -1635.0, 32.5");
    expect(row).toHaveTextContent(
      "Bilmen gereken ayar: EnableDoorBlips = false (öneri: true) — kapıları haritada işaretler.",
    );
  });

  it("a script + map mod shows both kinds, sits under both filters, and says so on removal", async () => {
    const house: InstalledMod = {
      id: "nfh",
      name: "New Families Hood.rar",
      displayName: null,
      cleanName: "New Families Hood",
      thumbnail: null,
      sizeBytes: 5000,
      installedAt: 1000,
      parts: [
        {
          title: "NewFamiliesHoodEnterableDoors.dll",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: "scripts",
          kind: "scriptDotNet",
          files: ["scripts/NewFamiliesHoodEnterableDoors.dll"],
          sharedUsers: 0,
        },
        {
          title: "newfamilieshood",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: "lml/gtaforge_newfamilieshood",
          kind: "map",
          files: ["lml/gtaforge_newfamilieshood/dlc.rpf"],
          sharedUsers: 0,
        },
      ],
    };
    api.modsInstalled.mockResolvedValue([house]);
    renderAt("/installed");
    await screen.findAllByTestId("installed-mod");
    for (const k of ["script", "map"]) {
      fireEvent.change(screen.getByLabelText("Tür"), { target: { value: k } });
      expect(screen.getAllByTestId("installed-mod")).toHaveLength(1);
    }
    fireEvent.click(screen.getByRole("button", { name: /için işlemler/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Kaldır" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Modun tüm parçaları (Script’ler + Haritalar)");
    expect(dialog).not.toHaveTextContent("araçlar kalır");
  });

  it("shows where a map is (copied on click) and its settings with one-click change", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    const house: InstalledMod = {
      id: "nfh",
      name: "New Families Hood.rar",
      displayName: null,
      cleanName: "New Families Hood",
      thumbnail: null,
      sizeBytes: 5000,
      installedAt: 1000,
      parts: [],
      location: { x: -283, y: -1635, z: 32.5, source: "facts" },
      settings: [
        {
          file: "scripts/Doors/Settings.ini",
          section: "Blips",
          key: "EnableDoorBlips",
          suggested: "true",
          about: "doorBlips",
          current: "false",
          shipped: "false",
        },
      ],
    };
    api.modsInstalled.mockResolvedValue([house]);
    api.modsSetSetting.mockResolvedValue(null);
    renderAt("/installed");
    const card = (await screen.findAllByTestId("installed-mod"))[0] as HTMLElement;
    const loc = within(card).getByTestId("location");
    expect(loc).toHaveTextContent("Konum: -283.0, -1635.0, 32.5");
    fireEvent.click(loc);
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith("-283.0, -1635.0, 32.5");
    });
    expect(await screen.findByText(/Konum panoya kopyalandı/)).toBeInTheDocument();
    const setting = within(card).getByTestId("mod-setting");
    expect(setting).toHaveTextContent("EnableDoorBlips = false");
    fireEvent.click(within(setting).getByRole("button", { name: "true yap" }));
    await waitFor(() => {
      expect(api.modsSetSetting).toHaveBeenCalledWith(
        "nfh",
        "scripts/Doors/Settings.ini",
        "EnableDoorBlips",
        true,
      );
    });
  });

  it("a Map Editor map is a part with its autoload folder; placed files are explained", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const claim = {
      handler: "map",
      kind: "mapEditorPlacement" as const,
      title: "Highway outpost.xml",
      files: ["Highway outpost.xml"],
      ignored: [],
      score: 95,
      evidence: [{ code: "map_editor_objects", args: ["Highway outpost.xml", "98"] }],
      warnings: [],
      infos: [{ code: "map_editor_autoload", args: [] }],
      needs: ["shvdn"],
      question: null,
      blocker: null,
      detail: {
        type: "placement" as const,
        rel: "Highway outpost.xml",
        target: "scripts/AutoloadMaps/Highway outpost.xml",
        placements: 98,
        tool: "mapEditor",
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      mods: [
        {
          ...first,
          cleanName: "Highway outpost",
          installableMaps: 1,
          analysis: {
            ...first.analysis,
            modId: "ho1",
            modName: "Highway outpost.zip",
            claims: [claim],
            infos: [{ code: "facts_files", args: ["ikpMP3.dll → root"] }],
          },
        },
      ],
    });
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    expect(row).toHaveTextContent("Map Editor haritası olarak tanındı");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /Highway outpost/ }));
    expect(row).toHaveTextContent(/AutoloadMaps klasörüne kurulur/);
    expect(row).toHaveTextContent("Yazarın talimatına göre yerleştirilir: ikpMP3.dll → root");
  });

  it("the Garage has a map filter with a map placeholder", async () => {
    const map: InstalledMod = {
      id: "map1",
      name: "Beach Bar.zip",
      displayName: null,
      cleanName: "Beach Bar",
      thumbnail: null,
      sizeBytes: 5000,
      installedAt: 1000,
      parts: [
        {
          title: "beachbar",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: "lml/gtaforge_beachbar",
          kind: "map",
          files: ["lml/gtaforge_beachbar/dlc.rpf", "lml/gtaforge_beachbar/install.xml"],
          sharedUsers: 0,
        },
      ],
    };
    const other: InstalledMod = { ...map, id: "x", cleanName: "Other", parts: [] };
    api.modsInstalled.mockResolvedValue([map, other]);
    renderAt("/installed");
    await screen.findAllByTestId("installed-mod");
    fireEvent.change(screen.getByLabelText("Tür"), { target: { value: "map" } });
    const cards = screen.getAllByTestId("installed-mod");
    expect(cards).toHaveLength(1);
    expect(within(cards[0] as HTMLElement).getByTestId("map-icon")).toBeInTheDocument();
  });
});

describe("pack references (A35)", () => {
  it("a missing pack is a warning and the mod stays ticked", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 1,
      mods: [
        {
          ...first,
          installable: 1,
          installableScripts: 0,
          compat: {
            label: "missingPack" as const,
            reasons: [{ code: "pack_missing", args: ["mpbiker"] }],
            hints: [],
            defaultInstall: true,
          },
        },
      ],
    });
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    const chip = within(row).getByTestId("compat");
    expect(chip).toHaveTextContent("⚠ Gereken bir DLC paketi oyununda bulunamadı");
    expect(chip).toHaveAttribute(
      "title",
      expect.stringContaining("Bu mod mpbiker paketini istiyor, oyununda bulunamadı"),
    );
    expect(within(row).getByRole("checkbox")).toBeChecked();
  });
});

describe("M3 fixes", () => {
  it("brings the report back after a page change", async () => {
    api.modsCurrent.mockResolvedValue(report);
    renderAt("/");
    expect(await screen.findByTestId("mod-report")).toHaveTextContent("BMW M3 test");
    expect(api.modsAnalyze).not.toHaveBeenCalled();
  });

  it("offers an unfinished analysis again after a restart", async () => {
    api.modsPending.mockResolvedValue(["a.zip", "b.zip"]);
    api.modsAnalyze.mockResolvedValue(report);
    renderAt("/");
    expect(await screen.findByTestId("pending-analysis")).toHaveTextContent(
      "Yarım kalan bir analiz var (2 arşiv)",
    );
    fireEvent.click(screen.getByRole("button", { name: "Devam et" }));
    await waitFor(() => {
      expect(api.modsAnalyze).toHaveBeenCalledWith(["a.zip", "b.zip"], []);
    });
  });

  it("forgets the unfinished analysis once a new one starts (Mai test)", async () => {
    api.modsPending.mockResolvedValue(["old.zip"]);
    api.modsPickFiles.mockResolvedValue(["new.zip"]);
    api.modsAnalyze.mockImplementation(() => new Promise(() => undefined));
    renderAt("/");
    await screen.findByTestId("pending-analysis");
    fireEvent.click(screen.getByRole("button", { name: /Arşiv seç/ }));
    await waitFor(() => {
      expect(screen.queryByTestId("pending-analysis")).not.toBeInTheDocument();
    });
  });

  it("Vazgeç drops the batch in the backend too", async () => {
    api.modsCurrent.mockResolvedValue(report);
    renderAt("/");
    await screen.findByTestId("mod-report");
    fireEvent.click(
      within(screen.getByTestId("summary-bar")).getByRole("button", { name: "Vazgeç" }),
    );
    await waitFor(() => {
      expect(api.modsDiscard).toHaveBeenCalled();
    });
    expect(screen.queryByTestId("mod-report")).not.toBeInTheDocument();
  });

  it("groups many author notes into one section", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    api.modsCurrent.mockResolvedValue({
      ...report,
      mods: [
        {
          ...first,
          readmes: Array.from({ length: 15 }, (_, i) => ({
            rel: `menyooStuff/readme${String(i)}.txt`,
            text: "x",
          })),
        },
      ],
    });
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    fireEvent.click(within(row).getByRole("button", { expanded: false, name: /BMW M3 test/ }));
    expect(within(row).getByTestId("readmes")).toHaveTextContent("Yazarın notları (15)");
  });

  it("counts an ELS car as a car with its light settings (A127)", async () => {
    const first = report.mods[0];
    const car = first?.analysis.claims[0];
    if (!first || !car) throw new Error("fixture");
    const els = {
      ...car,
      kind: "ragePlugin" as const,
      title: "ELS: sfpd23chgr, sfpd20fpiu",
      files: ["ELS/sfpd23chgr.xml", "ELS/sfpd20fpiu.xml"],
      evidence: [{ code: "els_vcf", args: ["sfpd23chgr, sfpd20fpiu"] }],
      detail: {
        type: "script" as const,
        runtime: "ragePluginHook" as const,
        shvdnVersion: null,
        assembly: null,
        libraries: [],
        imports: [],
        files: [],
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      mods: [{ ...first, analysis: { ...first.analysis, claims: [car, els] } }],
    });
    api.modsInstall.mockResolvedValue({
      txId: "tx1",
      packs: ["gtaforge_gfveh001"],
      skipped: [],
      kept: [],
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /kur$/ }));
    const done = await screen.findByTestId("install-done");
    expect(done).toHaveTextContent("2 aracın ELS ayarları kuruldu");
    expect(done).not.toHaveTextContent("script kuruldu");
  });

  it("says scripts were installed and which existing files were kept", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const scriptClaim = {
      ...(first.analysis.claims[0] ?? ({} as never)),
      kind: "scriptDotNet" as const,
      detail: {
        type: "script" as const,
        runtime: "shvdn3" as const,
        shvdnVersion: "3.6.0.0",
        assembly: null,
        libraries: [],
        imports: [],
        files: [{ rel: "scripts/Police.dll", target: "scripts/Police.dll" }],
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableScripts: 1,
      mods: [{ ...first, analysis: { ...first.analysis, claims: [scriptClaim] } }],
    });
    api.modsInstall.mockResolvedValue({
      txId: "tx1",
      packs: [],
      skipped: [],
      kept: ["Menyoo.asi"],
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: "1 parçayı kur" }));
    const done = await screen.findByTestId("install-done");
    expect(done).toHaveTextContent("1 script kuruldu");
    expect(done).toHaveTextContent("menülerinin tuşları için Garaj");
    expect(done).not.toHaveTextContent("plakalarındaki");
    expect(within(done).getByTestId("kept")).toHaveTextContent("Mevcut Menyoo korundu.");
  });
});

describe("installed screen", () => {
  describe("replace mods on their cards (M5a)", () => {
    const rep = (id: string, name: string): InstalledMod => ({
      id,
      name: `${name}.zip`,
      displayName: null,
      cleanName: name,
      thumbnail: null,
      sizeBytes: 1000,
      installedAt: 1,
      parts: [
        {
          title: "x",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: `lml/gtaforge_rep_${id}`,
          kind: "replace",
          files: [],
          sharedUsers: 0,
        },
      ],
    });
    const part = (
      modId: string,
      modName: string,
      category: ReplaceCategory,
      model: string,
      priority: number,
    ) => ({
      modId,
      modName,
      partIndex: 0,
      category,
      model,
      folder: `lml/gtaforge_rep_${model}`,
      targets: [`${model}.ytd`],
      priority,
    });
    const setup = () => {
      api.modsInstalled.mockResolvedValue([
        rep("p1", "pony2replace"),
        rep("p2", "pony2-RED"),
        rep("w1", "MPX"),
        rep("s1", "SWAT"),
      ]);
      api.modsReplaced.mockResolvedValue([
        {
          model: "pony2",
          category: "vehicle",
          parts: [
            part("p1", "pony2replace", "vehicle", "pony2", 1),
            part("p2", "pony2-RED", "vehicle", "pony2", 2),
          ],
        },
        {
          model: "w_sb_smgmk2",
          category: "weapon",
          parts: [part("w1", "MPX", "weapon", "w_sb_smgmk2", 3)],
        },
        {
          model: "s_m_y_swat_01",
          category: "ped",
          parts: [part("s1", "SWAT", "ped", "s_m_y_swat_01", 4)],
        },
      ]);
      api.modsReplaceWinner.mockResolvedValue(null);
    };
    const cardOf = async (name: string) => {
      const cards = await screen.findAllByTestId("installed-mod");
      const c = cards.find((x) => x.textContent.includes(name));
      if (!c) throw new Error(name);
      return c;
    };

    it("badges, conflict and the choice are on the cards; no separate section", async () => {
      setup();
      renderAt("/installed");
      const mpx = await cardOf("MPX");
      await waitFor(() => {
        expect(within(mpx).getByTestId("replace-badge")).toHaveTextContent(
          "Oyun dosyasını değiştiriyor: w_sb_smgmk2 (Silah)",
        );
      });
      expect(within(mpx).getByTestId("weapon-icon")).toBeInTheDocument();
      expect(within(await cardOf("SWAT")).getByTestId("ped-icon")).toBeInTheDocument();
      const red = await cardOf("pony2-RED");
      expect(within(red).getByTestId("replace-used")).toHaveTextContent(
        "pony2 (Araç): Oyunda bu kullanılıyor · diğer: pony2replace",
      );
      expect(within(red).getByTestId("plate")).toHaveTextContent("pony2");
      expect(screen.queryByTestId("replaced-files")).not.toBeInTheDocument();
      const orig = (await screen.findAllByTestId("installed-mod")).find((c) =>
        within(c).queryByRole("button", { name: "Bunu kullan" }),
      );
      if (!orig) throw new Error("pony2replace card");
      expect(within(orig).getByTestId("replace-badge")).toHaveTextContent(
        "pony2 (Araç): Devre dışı — bunun yerine pony2-RED kullanılıyor · Bunu kullan",
      );
      fireEvent.click(within(orig).getByRole("button", { name: "Bunu kullan" }));
      await waitFor(() => {
        expect(api.modsReplaceWinner).toHaveBeenCalledWith("p1", 0);
      });
    });

    it("the choice is in the ... menu too, and removal says what comes back", async () => {
      setup();
      renderAt("/installed");
      await screen.findAllByTestId("replace-badge");
      const orig = (await screen.findAllByTestId("installed-mod")).find((c) =>
        within(c).queryByRole("button", { name: "Bunu kullan" }),
      );
      if (!orig) throw new Error("pony2replace card");
      fireEvent.click(within(orig).getByRole("button", { name: /için işlemler/ }));
      fireEvent.click(
        screen.getByRole("menuitem", { name: "Oyunda bunu kullan: pony2 (Araç) · pony2-RED" }),
      );
      await waitFor(() => {
        expect(api.modsReplaceWinner).toHaveBeenCalledWith("p1", 0);
      });
      fireEvent.click(within(await cardOf("MPX")).getByRole("button", { name: /için işlemler/ }));
      fireEvent.click(screen.getByRole("menuitem", { name: "Kaldır" }));
      const dialog = await screen.findByRole("dialog");
      expect(dialog).toHaveTextContent("Oyundaki orijinal w_sb_smgmk2 geri gelir");
      expect(dialog).not.toHaveTextContent("paketteki diğer araçlar");
    });

    it("a whole data file shows the build warning on its card (M5b, A63)", async () => {
      api.modsInstalled.mockResolvedValue([rep("d1", "Realistic weapons"), rep("o1", "Red OIV")]);
      api.modsReplaced.mockResolvedValue([
        {
          model: "weapons.meta",
          category: "data",
          parts: [part("d1", "Realistic weapons", "data", "weapons.meta", 1)],
        },
        { model: "red", category: "oiv", parts: [part("o1", "Red OIV", "oiv", "red", 2)] },
      ]);
      renderAt("/installed");
      const data = await cardOf("Realistic weapons");
      await waitFor(() => {
        expect(within(data).getByTestId("replace-badge")).toHaveTextContent(
          "Oyun dosyasını değiştiriyor: weapons.meta (Veri dosyası)",
        );
      });
      expect(within(data).getByTestId("replace-data-build")).toHaveTextContent(
        "oyun güncellemesinden sonra",
      );
      const oiv = await cardOf("Red OIV");
      expect(within(oiv).getByTestId("replace-badge")).toHaveTextContent("red (OIV paketi)");
      expect(within(oiv).queryByTestId("replace-data-build")).not.toBeInTheDocument();
    });

    it("the Conflicts filter shows only clashing mods, grouped by model", async () => {
      setup();
      renderAt("/installed");
      await screen.findAllByTestId("replace-badge");
      fireEvent.change(screen.getByRole("combobox", { name: /Tür/ }), {
        target: { value: "conflicts" },
      });
      await waitFor(() => {
        expect(screen.getAllByTestId("installed-mod")).toHaveLength(2);
      });
      const names = screen.getAllByTestId("installed-mod").map((c) => c.textContent);
      expect(names.every((n) => n.includes("pony2"))).toBe(true);
      expect(names.some((n) => n.includes("MPX"))).toBe(false);
    });

    it("a mod replacing many models shows two lines and '+N' for the rest", async () => {
      api.modsInstalled.mockResolvedValue([rep("pk", "Weapon pack")]);
      api.modsReplaced.mockResolvedValue(
        ["w_pi_pistol", "w_sb_smg", "w_ar_carbinerifle", "w_sg_pumpshotgun"].map((model, i) => ({
          model,
          category: "weapon",
          parts: [{ ...part("pk", "Weapon pack", "weapon", model, i + 1), partIndex: i }],
        })),
      );
      renderAt("/installed");
      const card = await cardOf("Weapon pack");
      await waitFor(() => {
        expect(within(card).getAllByTestId("replace-badge")).toHaveLength(2);
      });
      expect(within(card).getByTestId("replace-more")).toHaveTextContent("+2 model daha");
    });
  });

  const mods: InstalledMod[] = [
    {
      id: "m1",
      name: "46759b-bmw_m3_test.zip",
      displayName: "BMW M3 test",
      cleanName: "bmw_m3_test",
      thumbnail: null,
      sizeBytes: 5 * 1024 * 1024,
      installedAt: 1,
      parts: [
        {
          title: "m3car",
          models: ["m3car"],
          renamedFrom: [null],
          classes: ["VC_SPORT"],
          pack: "gfveh001",
          folder: "lml/gtaforge_gfveh001",
          kind: "vehicle",
          files: [],
          sharedUsers: 0,
        },
      ],
    },
  ];

  const car = (i: number): InstalledMod => ({
    id: `c${String(i)}`,
    name: `bcps${String(i).padStart(2, "0")}.zip`,
    displayName: null,
    cleanName: `bcps${String(i).padStart(2, "0")}`,
    thumbnail: null,
    sizeBytes: i * 1000,
    installedAt: 1000 + i,
    parts: [
      {
        title: `bcps${String(i)}`,
        models: [`bcps${String(i).padStart(2, "0")}`],
        renamedFrom: [null],
        classes: ["VC_SUPER"],
        pack: "gfveh004",
        folder: "lml/gtaforge_gfveh004",
        kind: "vehicle",
        files: [],
        sharedUsers: 0,
      },
    ],
  });

  it("warns before removing or disabling a mod others need", async () => {
    const editor: InstalledMod = {
      ...car(400),
      id: "editor",
      name: "MapEditor.zip",
      cleanName: "MapEditor",
      neededBy: ["outpost"],
    };
    const outpost: InstalledMod = {
      ...car(401),
      id: "outpost",
      name: "Highway outpost.zip",
      cleanName: "Highway outpost",
    };
    const lib: InstalledMod = {
      ...car(402),
      id: "lib",
      name: "Release.zip",
      cleanName: "Release",
      displayName: "NativeUI",
      version: "1.9.1",
      usedBy: ["editor"],
    };
    api.modsInstalled.mockResolvedValue([editor, outpost, lib]);
    renderAt("/installed");
    const cards = await screen.findAllByTestId("installed-mod");
    const card = (name: string) => {
      const c = cards.find((x) => x.textContent.includes(name));
      if (!c) throw new Error(name);
      return c;
    };
    // The library card shows its version, not the archive name.
    expect(within(card("NativeUI")).getByTestId("subtitle")).toHaveTextContent("sürüm 1.9.1");
    expect(card("NativeUI")).not.toHaveTextContent("Release");
    // Remove: a warning, not a block.
    fireEvent.click(within(card("MapEditor")).getByRole("button", { name: /için işlemler/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Kaldır" }));
    let dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByTestId("needed-by")).toHaveTextContent(
      "Şu modlar buna bağlı: Highway outpost. Bu mod olmadan çalışmazlar.",
    );
    expect(within(dialog).getByRole("button", { name: "Kaldır" })).toBeEnabled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Vazgeç" }));
    // Disable: the same warning.
    fireEvent.click(within(card("MapEditor")).getByRole("button", { name: /için işlemler/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Geçici olarak devre dışı bırak" }));
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByTestId("needed-by")).toHaveTextContent("Highway outpost");
    fireEvent.click(within(dialog).getByRole("button", { name: "Vazgeç" }));
    // A library names its users; nothing for a mod nobody needs.
    fireEvent.click(within(card("NativeUI")).getByRole("button", { name: /için işlemler/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Kaldır" }));
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByTestId("used-by")).toHaveTextContent("MapEditor");
    expect(within(dialog).queryByTestId("needed-by")).not.toBeInTheDocument();
  });

  it("marks a mod installed with the compatibility patch", async () => {
    const patched: InstalledMod = {
      ...car(300),
      id: "p1",
      name: "MapEditor.zip",
      cleanName: "MapEditor",
      risk: null,
      parts: [
        {
          title: "MapEditor.dll",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: "scripts",
          kind: "scriptDotNet",
          files: ["scripts/MapEditor.dll"],
          sharedUsers: 0,
          compatPatched: ["scripts/MapEditor.dll"],
          patchedOriginals: ["a".repeat(64)],
        },
      ],
    };
    api.modsInstalled.mockResolvedValue([car(1), patched]);
    renderAt("/installed");
    const cards = await screen.findAllByTestId("installed-mod");
    const card = cards.find((c) => c.textContent.includes("MapEditor"));
    if (!card) throw new Error("card");
    expect(within(card).getByTestId("patched-badge")).toHaveTextContent(
      "Uyumluluk yaması ile çalışıyor",
    );
    expect(within(card).queryByTestId("risk-badge")).not.toBeInTheDocument();
    const other = cards.find((c) => c.textContent.includes("bcps01"));
    expect(other && within(other).queryByTestId("patched-badge")).toBeNull();
  });

  it("searches, filters and sorts the garage", async () => {
    const script: InstalledMod = {
      ...car(200),
      id: "s1",
      name: "TrainerV.rar",
      cleanName: "TrainerV",
    };
    script.parts = [
      {
        title: "TrainerV.asi",
        models: [],
        renamedFrom: [],
        classes: [],
        pack: null,
        folder: ".",
        kind: "scriptAsi",
        files: ["TrainerV.asi", "trainerv.ini"],
        sharedUsers: 0,
      },
    ];
    api.modsInstalled.mockResolvedValue([car(10), car(2), car(1), script]);
    renderAt("/installed");
    await screen.findAllByTestId("installed-mod");
    const names = () =>
      screen.getAllByTestId("installed-mod").map((c) => c.querySelector("p")?.textContent);
    // Name order counts numbers: bcps01, bcps02, bcps10.
    expect(names()).toEqual(["bcps01", "bcps02", "bcps10", "TrainerV"]);
    fireEvent.change(screen.getByLabelText("Sırala"), { target: { value: "date" } });
    expect(names()).toEqual(["TrainerV", "bcps10", "bcps02", "bcps01"]);
    fireEvent.change(screen.getByLabelText("Tür"), { target: { value: "vehicle" } });
    expect(names()).toEqual(["bcps10", "bcps02", "bcps01"]);
    expect(screen.getByTestId("garage-toolbar")).toHaveTextContent("3 / 4 mod");
    fireEvent.change(screen.getByLabelText("Tür"), { target: { value: "script" } });
    expect(names()).toEqual(["TrainerV"]);
    fireEvent.change(screen.getByLabelText("Tür"), { target: { value: "all" } });
    // Model name, file name; Turkish İ/ı match i.
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "BCPS02" } });
    expect(names()).toEqual(["bcps02"]);
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "traınerv.rar" } });
    expect(names()).toEqual(["TrainerV"]);
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "yok böyle" } });
    expect(screen.getByText("Aramana uyan mod yok.")).toBeInTheDocument();
  });

  it("opens the game folder and says how to start LSPDFR (A120, A125)", async () => {
    const lspdfr: InstalledMod = { ...car(300), id: "l1", name: "LSPDFR.zip", cleanName: "LSPDFR" };
    lspdfr.parts = [
      {
        title: "LSPD First Response + RAGE Plugin Hook",
        models: [],
        renamedFrom: [],
        classes: [],
        pack: null,
        folder: ".",
        kind: "ragePlugin",
        files: ["RAGEPluginHook.exe"],
        sharedUsers: 0,
      },
    ];
    api.openGameFolder.mockResolvedValue(null);
    api.modsInstalled.mockResolvedValue([car(1)]);
    renderAt("/installed");
    await screen.findAllByTestId("installed-mod");
    expect(screen.queryByTestId("rage-start")).toBeNull();
    fireEvent.click(screen.getByTestId("open-game-folder"));
    await waitFor(() => {
      expect(api.openGameFolder).toHaveBeenCalled();
    });
    cleanup();
    api.modsInstalled.mockResolvedValue([lspdfr]);
    renderAt("/installed");
    expect(await screen.findByTestId("rage-start")).toHaveTextContent(
      "Load these plugins on startup",
    );
    expect(screen.getByTestId("rage-start")).toHaveTextContent("Pencereli Kenarlıksız");
    expect(screen.getByTestId("rage-tips")).toHaveTextContent("Menyoo favorilerinden");
    expect(screen.queryByTestId("rage-nib-conflict")).toBeNull();
    cleanup();
    const thor: InstalledMod = { ...car(301), id: "t1", name: "Thor.zip", cleanName: "Thor" };
    thor.parts = lspdfr.parts.map((p) => ({
      ...p,
      kind: "oivPackage",
      files: ["scripts/Thor by JulioNIB.ndll"],
    }));
    api.modsInstalled.mockResolvedValue([lspdfr, thor]);
    renderAt("/installed");
    expect(await screen.findByTestId("rage-nib-conflict")).toHaveTextContent(
      "LSPDFR ile JulioNIB modları (Thor, Superman vb.) birlikte çalışmıyor",
    );
  });

  it("renders only the visible rows of a big garage", async () => {
    // jsdom has no layout: give elements the size of a window.
    const size = { offsetWidth: 1000, offsetHeight: 800, clientWidth: 1000, clientHeight: 800 };
    const saved = Object.keys(size).map(
      (k) => [k, Object.getOwnPropertyDescriptor(HTMLElement.prototype, k)] as const,
    );
    for (const [k, v] of Object.entries(size))
      Object.defineProperty(HTMLElement.prototype, k, { configurable: true, get: () => v });
    const rect = vi
      .spyOn(HTMLElement.prototype, "getBoundingClientRect")
      .mockReturnValue(DOMRect.fromRect({ x: 0, y: 0, width: 1000, height: 800 }));
    onTestFinished(() => {
      rect.mockRestore();
      for (const [k, d] of saved) if (d) Object.defineProperty(HTMLElement.prototype, k, d);
    });
    api.modsInstalled.mockResolvedValue(Array.from({ length: 150 }, (_, i) => car(i + 1)));
    renderAt("/installed");
    await screen.findAllByTestId("installed-mod");
    const box = screen.getByTestId("installed-grid");
    expect(box).toHaveAttribute("data-virtual", "true");
    const rendered = screen.getAllByTestId("installed-mod").length;
    expect(rendered).toBeGreaterThan(0);
    expect(rendered).toBeLessThan(150);
    expect(screen.getByTestId("garage-toolbar")).toHaveTextContent("150 mod");
    // The last car is one search away.
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "bcps150" } });
    expect(screen.getAllByTestId("installed-mod")).toHaveLength(1);
  });

  it("a partly installed package says what was left out and offers its presets", async () => {
    const redux: InstalledMod = {
      ...car(303),
      id: "redux",
      name: "Redux.oiv",
      cleanName: "Redux",
      parts: [
        {
          title: "Redux",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: "lml/gtaforge_redux",
          kind: "oivPackage",
          files: ["Redux Original.ini", "Vivid.ini"],
          sharedUsers: 0,
        },
      ],
      updateOf: "GTA 5 Redux",
      reshadePresets: { options: ["Redux Original.ini", "Vivid.ini"], current: "" },
    };
    api.modsInstalled.mockResolvedValue([redux]);
    let answer: (v: object) => void = () => undefined;
    api.modsInstalledChecks.mockReturnValueOnce(new Promise((r) => (answer = r)));
    api.modsReshadePreset.mockResolvedValue(null);
    renderAt("/installed");
    // The card does not wait for what is read from the stored mods.
    const [card] = await screen.findAllByTestId("installed-mod");
    if (!card) throw new Error("card");
    expect(within(card).queryByTestId("left-out")).toBeNull();
    expect(screen.getByText("Modlar denetleniyor…")).toBeInTheDocument();
    answer({
      redux: {
        risk: null,
        location: null,
        settings: [],
        leftOut: [
          { code: "oiv_skip_audio", what: "a.awc" },
          { code: "oiv_skip_audio", what: "b.awc" },
          { code: "oiv_skip_same_name", what: "benson.ytd (2)" },
          { code: "oiv_skip_gameconfig", what: "gameconfig.xml" },
        ],
      },
    });
    await within(card).findByTestId("left-out");
    expect(screen.queryByText("Modlar denetleniyor…")).toBeNull();
    expect(within(card).getByTestId("update-of")).toHaveTextContent("GTA 5 Redux için güncelleme");
    expect(within(card).getByTestId("left-out")).toHaveTextContent(
      "Kısmen kuruldu: 4 dosya kurulamadı (2 ses dosyası (desteklenmiyor), 1 aynı adlı dosya, 1 bilerek atlandı)",
    );
    const select = within(within(card).getByTestId("reshade-preset")).getByRole("combobox");
    fireEvent.change(select, { target: { value: "Redux Original.ini" } });
    await waitFor(() => {
      expect(api.modsReshadePreset).toHaveBeenCalledWith("redux", "Redux Original.ini");
    });
  });

  it("a mod with its own script keeps only the shared library on removal", async () => {
    const casino: InstalledMod = {
      ...car(302),
      id: "casino",
      name: "Casino.zip",
      cleanName: "Casino",
      parts: [
        {
          title: "Casino.dll",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: "scripts",
          kind: "scriptDotNet",
          files: ["scripts/Casino.dll"],
          sharedUsers: 0,
        },
        {
          title: "Helper.dll",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: "scripts",
          kind: "scriptLibrary",
          files: ["scripts/Helper.dll"],
          sharedUsers: 0,
        },
      ],
      libraries: [
        { name: "LemonUI.SHVDN3", with: ["a", "b", "c"] },
        { name: "Helper", with: [] },
      ],
    };
    api.modsInstalled.mockResolvedValue([casino]);
    renderAt("/installed");
    const [card] = await screen.findAllByTestId("installed-mod");
    if (!card) throw new Error("card");
    fireEvent.click(within(card).getByRole("button", { name: /için işlemler/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Kaldır" }));
    const dialog = await screen.findByRole("dialog", { name: /kaldırılsın/ });
    expect(dialog).toHaveTextContent(
      "Modun kendi dosyaları oyundan kaldırılır. Başka modların da kullandığı kütüphaneler (LemonUI.SHVDN3)",
    );
    expect(dialog).not.toHaveTextContent("sadece kayıt kaldırılır");
  });

  it("a library says its file stays for other mods, a script shows its menu key", async () => {
    const lib: InstalledMod = {
      ...car(300),
      id: "lemon",
      name: "937e7f-LemonUI.zip",
      cleanName: "LemonUI",
      parts: [
        {
          title: "LemonUI.SHVDN3.dll",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: "scripts",
          kind: "scriptLibrary",
          files: ["scripts/LemonUI.SHVDN3.dll"],
          sharedUsers: 2,
        },
      ],
    };
    const police: InstalledMod = {
      ...car(301),
      id: "police",
      name: "SimplePoliceMenu.rar",
      cleanName: "Police Menu",
      menuKey: "F7",
      keyConflict: ["conflict:key-ragecoop-menyoo", "F9"],
      parts: [
        {
          title: "SimplePoliceMenu.dll",
          models: [],
          renamedFrom: [],
          classes: [],
          pack: null,
          folder: "scripts",
          kind: "scriptDotNet",
          files: ["scripts/SimplePoliceMenu.dll", "scripts/SimplePoliceMenu.ini"],
          sharedUsers: 0,
        },
      ],
    };
    api.modsInstalled.mockResolvedValue([lib, police]);
    renderAt("/installed");
    const cards = await screen.findAllByTestId("installed-mod");
    const libCard = cards.find((c) => c.textContent.includes("LemonUI"));
    if (!libCard) throw new Error("card");
    fireEvent.click(within(libCard).getByRole("button", { name: /için işlemler/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Kaldır" }));
    expect(await screen.findByRole("dialog", { name: /kaldırılsın/ })).toHaveTextContent(
      "Bu kütüphaneyi kullanan 2 mod var; dosya onlar için kalacak",
    );
    fireEvent.click(screen.getByRole("button", { name: "Vazgeç" }));
    const policeCard = cards.find((c) => c.textContent.includes("Police"));
    if (!policeCard) throw new Error("card");
    fireEvent.click(within(policeCard).getByRole("button", { name: /için işlemler/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Ayrıntılar" }));
    const panel = await screen.findByTestId("details-panel");
    expect(within(panel).getByTestId("menu-key")).toHaveTextContent("F7");
    // A145: a key clash shows on the card and in the details.
    expect(within(policeCard).getByTestId("key-conflict-badge")).toHaveTextContent(
      "Tuş çakışması: F9",
    );
    expect(within(panel).getByTestId("key-conflict")).toHaveTextContent("<MenuKey>F10</MenuKey>");
    expect(within(panel).getByTestId("part-files")).toHaveTextContent(
      "scripts\\SimplePoliceMenu.ini",
    );
  });

  it("disabled mods are grey and have their own filter; risky ones are marked", async () => {
    const off: InstalledMod = { ...car(5), id: "off", cleanName: "bcps05", disabled: true };
    const risky: InstalledMod = {
      ...car(6),
      id: "risky",
      cleanName: "bcps06",
      risk: {
        label: "unknown",
        reasons: [{ code: "runtime_open", args: ["Script Hook V"] }],
        hints: [],
        defaultInstall: true,
      },
    };
    api.modsInstalled.mockResolvedValue([car(1), off, risky]);
    api.modsEnable.mockResolvedValue({ txId: "t", packs: [], skipped: [], kept: [] });
    api.modsDisable.mockResolvedValue(null);
    renderAt("/installed");
    await screen.findAllByTestId("installed-mod");
    fireEvent.change(screen.getByLabelText("Tür"), { target: { value: "disabled" } });
    const cards = screen.getAllByTestId("installed-mod");
    expect(cards).toHaveLength(1);
    const card = cards[0] as HTMLElement;
    expect(card).toHaveClass("grayscale");
    expect(within(card).getByTestId("disabled-badge")).toHaveTextContent("Devre dışı");
    fireEvent.click(within(card).getByRole("button", { name: /için işlemler/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Etkinleştir" }));
    await waitFor(() => {
      expect(api.modsEnable).toHaveBeenCalledWith("off");
    });
    fireEvent.change(screen.getByLabelText("Tür"), { target: { value: "all" } });
    const riskyCard = screen
      .getAllByTestId("installed-mod")
      .find((c) => c.textContent.includes("bcps06"));
    if (!riskyCard) throw new Error("card");
    expect(within(riskyCard).getByTestId("risk-badge")).toHaveAttribute(
      "title",
      expect.stringContaining("Script Hook V eksik veya uymuyor"),
    );
    fireEvent.click(within(riskyCard).getByRole("button", { name: /için işlemler/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Geçici olarak devre dışı bırak" }));
    const dialog = await screen.findByRole("dialog", { name: /devre dışı bırakılsın/ });
    expect(dialog).toHaveTextContent("kopyası saklanır");
    fireEvent.click(within(dialog).getByRole("button", { name: "Geçici olarak devre dışı bırak" }));
    await waitFor(() => {
      expect(api.modsDisable).toHaveBeenCalledWith("risky");
    });
  });

  it("runs one Garage action at a time; a double click enables once", async () => {
    const a: InstalledMod = { ...car(7), id: "d7", cleanName: "bcps07", disabled: true };
    const b: InstalledMod = { ...car(8), id: "d8", cleanName: "bcps08", disabled: true };
    api.modsInstalled.mockResolvedValue([a, b]);
    let finish: (v: {
      txId: string;
      packs: string[];
      skipped: string[];
      kept: string[];
    }) => void = () => undefined;
    api.modsEnable.mockImplementation(
      () =>
        new Promise((r) => {
          finish = r;
        }),
    );
    renderAt("/installed");
    const cards = await screen.findAllByTestId("installed-mod");
    const first = cards[0] as HTMLElement;
    const second = cards[1] as HTMLElement;
    fireEvent.click(within(first).getByRole("button", { name: /için işlemler/ }));
    const item = screen.getByRole("menuitem", { name: "Etkinleştir" });
    fireEvent.click(item);
    fireEvent.click(item);
    expect(await screen.findByTestId("garage-busy")).toHaveTextContent("etkinleştiriliyor");
    const other = within(second).getByRole("button", { name: /için işlemler/ });
    expect(other).toBeDisabled();
    fireEvent.click(other);
    expect(screen.queryByRole("menuitem", { name: "Etkinleştir" })).not.toBeInTheDocument();
    expect(api.modsEnable).toHaveBeenCalledTimes(1);
    act(() => {
      finish({ txId: "t", packs: [], skipped: [], kept: [] });
    });
    await waitFor(() => {
      expect(screen.queryByTestId("garage-busy")).not.toBeInTheDocument();
    });
    expect(api.modsEnable).toHaveBeenCalledTimes(1);
  });

  it("shows shared libraries and hides an empty hand-mapped list (A104)", async () => {
    const first = mods[0];
    const part = first?.parts[0];
    if (!first || !part) throw new Error("fixture");
    api.modsInstalled.mockResolvedValue([
      {
        ...first,
        id: "burger",
        name: "Burger.zip",
        displayName: "Burger",
        parts: [part, { ...part, title: "manual", kind: "manual", files: [], models: [] }],
        libraries: [{ name: "irrKlang", with: ["club"] }],
      },
      { ...first, id: "club", name: "Club.zip", displayName: "After Hours SP" },
    ]);
    renderAt("/installed");
    const cards = await screen.findAllByTestId("installed-mod");
    const card = cards.find((c) => c.textContent.includes("Burger"));
    if (!card) throw new Error("card");
    fireEvent.click(within(card).getByRole("button", { name: "Burger için işlemler" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Ayrıntılar" }));
    const panel = await screen.findByTestId("details-panel");
    expect(within(panel).queryByText("Elle eşlenen dosyalar")).not.toBeInTheDocument();
    expect(within(panel).getByTestId("shared-libraries")).toHaveTextContent(
      "irrKlang (After Hours SP ile ortak)",
    );
  });

  it("shows an add-on ped's spawn name as a plate that copies it (A105)", async () => {
    const first = mods[0];
    const part = first?.parts[0];
    if (!first || !part) throw new Error("fixture");
    api.modsInstalled.mockResolvedValue([
      {
        ...first,
        id: "mai",
        name: "Mai.rar",
        displayName: "Mai",
        parts: [
          {
            ...part,
            title: "MaiS",
            kind: "ped",
            models: [],
            peds: ["MaiS"],
            pedLabel: "SNK Shiranui Mai",
          },
        ],
        pedPictures: { MaiS: "data:image/jpeg;base64,AAAA" },
        pedsLeftOut: ["Unmasked / Civil War"],
        partsLeftOut: [{ title: "Mai (Enhanced)", reason: { code: "oiv_for_enhanced", args: [] } }],
      },
    ]);
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    renderAt("/installed");
    const card = await screen.findByTestId("installed-mod");
    // A character mod without its own picture shows a character, not a box.
    expect(within(card).getByTestId("ped-icon")).toBeInTheDocument();
    fireEvent.click(within(card).getByRole("button", { name: "Mai için işlemler" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Ayrıntılar" }));
    const panel = await screen.findByTestId("details-panel");
    const peds = within(panel).getByTestId("ped-spawn-names");
    expect(within(panel).getByTestId("peds-left-out")).toHaveTextContent(
      "Kurulmayan kostümler: Unmasked / Civil War",
    );
    expect(within(panel).getByTestId("part-left-out")).toHaveTextContent(
      "Bilerek kurulmadı: Mai (Enhanced) — Bu paket GTA V Enhanced için",
    );
    expect(peds).toHaveTextContent("Ped spawn adları");
    expect(peds).toHaveTextContent("SNK Shiranui Mai");
    expect(peds.querySelector("img")).toHaveAttribute("src", "data:image/jpeg;base64,AAAA");
    expect(within(panel).getByTestId("ped-how")).toHaveTextContent(
      "Menyoo: F8 → Player Options → Model Changer → Input Model",
    );
    expect(within(panel).getByTestId("ped-money-tip")).toHaveTextContent(
      "karakter çarkından (Alt)",
    );
    fireEvent.click(within(peds).getByTestId("plate"));
    expect(writeText).toHaveBeenCalledWith("MaiS");
  });

  it("lists an add-on weapon's spawn name with how to get it (M6)", async () => {
    const first = mods[0];
    const part = first?.parts[0];
    if (!first || !part) throw new Error("fixture");
    api.modsInstalled.mockResolvedValue([
      {
        ...first,
        id: "gun",
        name: "slick.zip",
        displayName: "Automatic Pistol",
        parts: [
          {
            ...part,
            title: "AUTOMATICPISTOL",
            kind: "weapon",
            models: [],
            weapons: ["WEAPON_AUTOMATICPISTOL"],
          },
        ],
      },
    ]);
    renderAt("/installed");
    const card = await screen.findByTestId("installed-mod");
    fireEvent.click(within(card).getByRole("button", { name: "Automatic Pistol için işlemler" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Ayrıntılar" }));
    const panel = await screen.findByTestId("details-panel");
    const box = within(panel).getByTestId("weapon-spawn-names");
    expect(within(box).getByTestId("plate")).toBeInTheDocument();
    expect(within(panel).getByTestId("weapon-how")).toHaveTextContent(
      "Weapon Options → Individual Weapons & Customisation → Favourites → Add New Weapon",
    );
  });

  it("lists mods and removes one after confirmation", async () => {
    api.modsInstalled.mockResolvedValue(mods);
    api.modsUninstall.mockResolvedValue("tx2");
    renderAt("/installed");
    const card = await screen.findByTestId("installed-mod");
    expect(within(card).getByText("BMW M3 test")).toBeInTheDocument();
    // Technical facts only in the details panel.
    expect(within(card).queryByText("paket gfveh001")).not.toBeInTheDocument();
    fireEvent.click(within(card).getByRole("button", { name: "BMW M3 test için işlemler" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Ayrıntılar" }));
    const panel = await screen.findByTestId("details-panel");
    expect(within(panel).getByText("paket gfveh001")).toBeInTheDocument();
    expect(within(panel).getByText("lml/gtaforge_gfveh001")).toBeInTheDocument();
    fireEvent.click(within(card).getByRole("button", { name: "BMW M3 test için işlemler" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Kaldır" }));
    const dialog = await screen.findByRole("dialog", { name: /kaldırılsın/ });
    expect(api.modsUninstall).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Kaldır" }));
    await waitFor(() => {
      expect(api.modsUninstall).toHaveBeenCalledWith("m1");
    });
    expect(await screen.findByText("BMW M3 test kaldırıldı.")).toBeInTheDocument();
  });

  it("forgets the last finish screen when a mod is removed", async () => {
    useInstallSession.setState({
      done: {
        outcome: { txId: "t", packs: [], skipped: [], kept: [] },
        mods: [],
        conflicts: [],
      },
    });
    api.modsInstalled.mockResolvedValue(mods);
    api.modsUninstall.mockResolvedValue("tx2");
    renderAt("/installed");
    const card = await screen.findByTestId("installed-mod");
    fireEvent.click(within(card).getByRole("button", { name: "BMW M3 test için işlemler" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Kaldır" }));
    const dialog = await screen.findByRole("dialog", { name: /kaldırılsın/ });
    fireEvent.click(within(dialog).getByRole("button", { name: "Kaldır" }));
    await screen.findByText("BMW M3 test kaldırıldı.");
    expect(useInstallSession.getState().done).toBeNull();
  });

  it("keeps the game's MSAA off for a mod that asks, from the Garage (A94)", async () => {
    const first = mods[0];
    if (!first) throw new Error("fixture");
    api.modsInstalled.mockResolvedValue([{ ...first, msaaOff: false }]);
    api.modsMsaaOff.mockResolvedValue("0,0");
    renderAt("/installed");
    const box = await screen.findByTestId("msaa-off");
    const tick = within(box).getByRole("checkbox");
    expect(tick).not.toBeChecked();
    fireEvent.click(tick);
    await waitFor(() => {
      expect(api.modsMsaaOff).toHaveBeenCalledWith(first.id, true);
    });
    expect(await screen.findByText(/MSAA’sı kapatıldı/)).toBeInTheDocument();
  });

  it("adds an optional add-on of an installed mod from the Garage (M6a)", async () => {
    const first = mods[0];
    if (!first) throw new Error("fixture");
    api.modsInstalled.mockResolvedValue([
      {
        ...first,
        addons: [
          {
            dir: "Opt/11. White Street Lights/INSTALL - White Street Lights.oiv",
            title: "White Street Lights",
            slug: "white_street_lights",
            group: "11. White Street Lights",
            selected: false,
            conflicts: [],
            blocked: null,
          },
        ],
      },
    ]);
    api.modsOivAddon.mockResolvedValue(null);
    renderAt("/installed");
    const list = await screen.findByTestId("garage-addons");
    expect(list).toHaveTextContent("Sokak lambalarını beyaz ışıklı yapar.");
    fireEvent.click(
      within(within(list).getByTestId("oiv-addon")).getByRole("checkbox", { hidden: true }),
    );
    await waitFor(() => {
      expect(api.modsOivAddon).toHaveBeenCalledWith(
        first.id,
        "Opt/11. White Street Lights/INSTALL - White Street Lights.oiv",
        true,
      );
    });
    expect(await screen.findByText("White Street Lights eklendi.")).toBeInTheDocument();
  });

  it("switches a group of a package's files off in the Garage (M4.5b)", async () => {
    const first = mods[0];
    const part = first?.parts[0];
    if (!first || !part) throw new Error("fixture");
    api.modsInstalled.mockResolvedValue([
      { ...first, parts: [{ ...part, kind: "oivPackage", title: "LC East" }] },
    ]);
    const group = (key: string, on: boolean) => ({
      part: 1,
      title: "LC East",
      folder: "gtaforge_lc_files",
      key,
      files: ["replace/a", "replace/b"],
      on,
    });
    const scripts = {
      part: 1,
      title: "LC East",
      folder: "",
      key: "scripts",
      files: ["LibertyCity3.asi", "Scripts/LCMapdisabler.dll"],
      on: true,
    };
    api.modsOivFileGroups.mockResolvedValue([
      group("outdated", true),
      group("update:/dlc_patch", true),
      scripts,
    ]);
    api.modsOivFiles.mockResolvedValue(null);
    renderAt("/installed");
    const box = await screen.findByTestId("garage-file-groups");
    expect(api.modsOivFileGroups).not.toHaveBeenCalled();
    fireEvent.click(within(box).getByText("Paketin dosya grupları"));
    const stale = await within(box).findByRole("checkbox", {
      name: /artık kurmadığı dosyalar/,
    });
    expect(stale).toBeChecked();
    expect(box).toHaveTextContent("update:/dlc_patch");
    // The package's scripts are one group, named with their files.
    expect(within(box).getByRole("checkbox", { name: /script'leri: LC East/ })).toBeChecked();
    expect(within(box).getByTestId("file-group-scripts")).toHaveTextContent(
      "LibertyCity3.asi, Scripts/LCMapdisabler.dll",
    );
    api.modsOivFileGroups.mockResolvedValue([
      group("outdated", false),
      group("update:/dlc_patch", true),
      scripts,
    ]);
    fireEvent.click(stale);
    await waitFor(() => {
      expect(api.modsOivFiles).toHaveBeenCalledWith(
        first.id,
        1,
        "gtaforge_lc_files",
        "outdated",
        false,
      );
    });
    expect(await screen.findByText(/dosyaları kapatıldı/)).toBeInTheDocument();
    await waitFor(() => {
      expect(
        within(box).getByRole("checkbox", { name: /artık kurmadığı dosyalar/ }),
      ).not.toBeChecked();
    });
  });

  it("names groups by meaning and the ReShade looks group", async () => {
    const first = mods[0];
    const part = first?.parts[0];
    if (!first || !part) throw new Error("fixture");
    api.modsInstalled.mockResolvedValue([
      { ...first, parts: [{ ...part, kind: "oivPackage", title: "GTA 5 Redux" }] },
    ]);
    const g = (key: string, folder = "gtaforge_redux_files") => ({
      part: 0,
      title: "GTA 5 Redux",
      folder,
      key,
      files: ["a"],
      on: true,
    });
    api.modsOivFileGroups.mockResolvedValue([
      g("gameplay"),
      g("models"),
      g("visuals"),
      g("reshade", ""),
      { ...g("package", "gtaforge_rep_props"), title: "Hero props (Replace)", note: "çöküyor" },
    ]);
    renderAt("/installed");
    const box = await screen.findByTestId("garage-file-groups");
    fireEvent.click(within(box).getByText("Paketin dosya grupları"));
    expect(await within(box).findByRole("checkbox", { name: /Görsel: hava/ })).toBeChecked();
    expect(within(box).getByRole("checkbox", { name: /Oynanış: yapay zekâ/ })).toBeChecked();
    expect(within(box).getByRole("checkbox", { name: /Dokular ve modeller/ })).toBeChecked();
    expect(
      within(box).getByRole("checkbox", { name: /ReShade görünümleri: GTA 5 Redux/ }),
    ).toBeChecked(); // A112: a replace package next to other packages, one switch.
    // Short name, the known problem on its own line (A113).
    expect(within(box).getByText("Prop'lar")).toBeInTheDocument();
    expect(within(box).getByTestId("file-group-note")).toHaveTextContent("çöküyor");
  });

  it("switches a package's own ReShade build in the Garage (A92)", async () => {
    const first = mods[0];
    if (!first) throw new Error("fixture");
    api.modsInstalled.mockResolvedValue([{ ...first, reshadeBuild: false }]);
    api.modsReshadeBuild.mockResolvedValue(null);
    renderAt("/installed");
    const box = await screen.findByTestId("reshade-build");
    expect(box).toHaveTextContent("Modun kendi ReShade derlemesini kullan");
    const tick = within(box).getByRole("checkbox");
    expect(tick).not.toBeChecked();
    fireEvent.click(tick);
    await waitFor(() => {
      expect(api.modsReshadeBuild).toHaveBeenCalledWith(first.id, true);
    });
    expect(await screen.findByText(/senin ReShade’in yedeklendi/)).toBeInTheDocument();
  });

  it("shows picture, names, size and switches grid and list", async () => {
    localStorage.clear();
    api.modsInstalled.mockResolvedValue(mods);
    api.modsSetImage.mockResolvedValue("data:image/jpeg;base64,AAAA");
    renderAt("/installed");
    const card = await screen.findByTestId("installed-mod");
    expect(within(card).getByText("bmw_m3_test")).toBeInTheDocument();
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    const plates = within(card).getAllByTestId("plate");
    expect(plates[0]).toHaveTextContent("m3car");
    fireEvent.click(plates[0] as HTMLElement);
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith("m3car");
    });
    expect(
      await screen.findByText(/Kopyalandı — Menyoo'da Input Model'e yapıştır/),
    ).toBeInTheDocument();
    expect(card).toHaveTextContent("5.0 MB");
    expect(within(card).getByTestId("thumb-placeholder")).toBeInTheDocument();
    fireEvent.click(within(card).getByRole("button", { name: "BMW M3 test için işlemler" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Resmi değiştir" }));
    expect(await within(card).findByTestId("thumb-image")).toBeInTheDocument();
    expect(api.modsSetImage).toHaveBeenCalledWith("m1");

    expect(screen.getByTestId("installed-grid")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Liste" }));
    expect(screen.getByTestId("installed-list")).toBeInTheDocument();
    expect(localStorage.getItem("gtaforge.installed.view")).toBe("list");
  });

  it("shows an empty state", async () => {
    api.modsInstalled.mockResolvedValue([]);
    renderAt("/installed");
    const empty = await screen.findByTestId("empty-garage");
    expect(empty).toHaveTextContent("Henüz mod yok");
    expect(within(empty).getByRole("link", { name: "Kurulum'a git" })).toHaveAttribute("href", "/");
  });

  describe("car sounds in the Garage (A115)", () => {
    const car = (model: string, sound: string, changeable = true, modId = `id-${model}`) => ({
      modId,
      modName: `Mod ${model}`,
      partIndex: 0,
      model,
      sound,
      original: "ADDER",
      changeable,
      soundMissing: false,
    });
    const view = (lastBatch: SoundUndo | null = null) => ({
      cars: [car("cara", "ADDER"), car("carb", "aq68lam52v10"), car("carc", "ADDER", false)],
      sounds: [
        {
          name: "aq68lam52v10",
          modId: "v10",
          modName: "be5c3b-Lamborghini 5.2L V10 Engine Sound by Aquaphobic v3.0.rar",
        },
      ],
      lastBatch,
    });

    it("changes sounds in bulk in a separate window, in one step", async () => {
      api.modsInstalled.mockResolvedValue(mods);
      api.soundsList.mockResolvedValue(
        view({
          tx: "tx9",
          cars: [
            { model: "cara", now: "aq68lam52v10", back: "ADDER" },
            { model: "carb", now: "aq68lam52v10", back: "ADDER" },
          ],
        }),
      );
      api.soundsSet.mockResolvedValue("tx1");
      api.soundsUndo.mockResolvedValue(null);
      renderAt("/installed");
      fireEvent.click(await screen.findByTestId("sounds-open"));
      const box = await screen.findByTestId("car-sounds");
      // Only cars whose sound can change are listed; the rest are counted.
      expect(within(box).getAllByTestId("sound-car")).toHaveLength(2);
      // A116 closed (owner, 2026-12-19): no car is greyed out any more.
      expect(within(box).queryByTestId("sound-car-blocked")).toBeNull();
      expect(within(box).getByTestId("sounds-fixed-count")).toHaveTextContent("1 araç listede yok");
      fireEvent.click(within(box).getByTestId("sounds-all"));
      fireEvent.change(within(box).getByTestId("sound-select"), {
        target: { value: "aq68lam52v10" },
      });
      // A short, readable name in the box; the archive name small below it.
      expect(
        within(box).getByRole("option", { name: "Lamborghini V10 (aq68lam52v10)" }),
      ).toBeInTheDocument();
      expect(within(box).getByTestId("sound-archive")).toHaveTextContent(
        "be5c3b-Lamborghini 5.2L V10 Engine Sound by Aquaphobic v3.0.rar",
      );
      fireEvent.click(screen.getByRole("button", { name: "Seçilen 2 araca uygula" }));
      await waitFor(() => {
        expect(api.soundsSet).toHaveBeenCalledWith([
          { modId: "id-cara", partIndex: 0, model: "cara", sound: "aq68lam52v10" },
          { modId: "id-carb", partIndex: 0, model: "carb", sound: "aq68lam52v10" },
        ]);
      });
      expect(await screen.findByText("aq68lam52v10 sesi 2 araca takıldı.")).toBeInTheDocument();
      // The undo says plainly what it does.
      expect(screen.getByTestId("sounds-undo")).toHaveTextContent(
        "Önceki değişikliği geri al (2 araç)",
      );
      expect(within(box).getByTestId("sounds-undo-list")).toHaveTextContent(
        "cara → ADDER · carb → ADDER",
      );
      fireEvent.click(screen.getByTestId("sounds-undo"));
      await waitFor(() => {
        expect(api.soundsUndo).toHaveBeenCalledWith("tx9");
      });
    });

    it("shows the sound on the card and changes it in Details", async () => {
      const first = mods[0];
      if (!first) throw new Error("fixture");
      api.modsInstalled.mockResolvedValue([first]);
      api.soundsList.mockResolvedValue({
        ...view(),
        cars: [car("m3car", "aq68lam52v10", true, first.id)],
      });
      api.soundsSet.mockResolvedValue("tx2");
      renderAt("/installed");
      const cards = await screen.findAllByTestId("installed-mod");
      const card = cards[0];
      if (!card) throw new Error("card");
      expect(await within(card).findByTestId("card-sound")).toHaveTextContent("Ses: aq68lam52v10");
      fireEvent.click(within(card).getByRole("button", { name: /için işlemler/ }));
      fireEvent.click(screen.getByRole("menuitem", { name: "Ayrıntılar" }));
      const panel = await screen.findByTestId("details-panel");
      const sound = within(panel).getByTestId("details-sound");
      expect(sound).toHaveTextContent("orijinali: ADDER");
      fireEvent.click(within(sound).getByTestId("sound-back"));
      await waitFor(() => {
        expect(api.soundsSet).toHaveBeenCalledWith([
          { modId: first.id, partIndex: 0, model: "m3car", sound: null },
        ]);
      });
    });

    it("offers the game's own sounds by class", async () => {
      const first = mods[0];
      if (!first) throw new Error("fixture");
      api.modsInstalled.mockResolvedValue([first]);
      api.soundsList.mockResolvedValue({
        ...view(),
        sounds: [],
        baseSounds: [{ name: "Super", models: ["adder", "turismo2"] }],
        cars: [car("m3car", "ADDER", true, first.id)],
      });
      api.soundsSet.mockResolvedValue("tx3");
      renderAt("/installed");
      const cards = await screen.findAllByTestId("installed-mod");
      const card = cards[0];
      if (!card) throw new Error("card");
      fireEvent.click(within(card).getByRole("button", { name: /için işlemler/ }));
      fireEvent.click(screen.getByRole("menuitem", { name: "Ayrıntılar" }));
      const panel = await screen.findByTestId("details-panel");
      const select = within(panel).getByTestId("details-sound-select");
      const group = within(select).getByRole("group", { name: "Oyunun kendi sesleri — Super" });
      // The car's sound now is not offered again.
      expect(within(group).queryByRole("option", { name: "adder" })).not.toBeInTheDocument();
      fireEvent.change(select, { target: { value: "turismo2" } });
      fireEvent.click(within(panel).getByRole("button", { name: "Bu sesi tak" }));
      await waitFor(() => {
        expect(api.soundsSet).toHaveBeenCalledWith([
          { modId: first.id, partIndex: 0, model: "m3car", sound: "turismo2" },
        ]);
      });
    });

    it("explains plainly why a car's sound cannot change", async () => {
      const first = mods[0];
      if (!first) throw new Error("fixture");
      api.modsInstalled.mockResolvedValue([first]);
      api.soundsList.mockResolvedValue({
        ...view(),
        cars: [car("m3car", "ADDER", false, first.id)],
      });
      renderAt("/installed");
      const cards = await screen.findAllByTestId("installed-mod");
      const card = cards[0];
      if (!card) throw new Error("card");
      fireEvent.click(within(card).getByRole("button", { name: /için işlemler/ }));
      fireEvent.click(screen.getByRole("menuitem", { name: "Ayrıntılar" }));
      const panel = await screen.findByTestId("details-panel");
      expect(within(panel).getByTestId("sound-fixed")).toHaveTextContent("modun kendi paketiyle");
      expect(within(panel).queryByTestId("details-sound-select")).not.toBeInTheDocument();
    });

    it("has no bulk button without add-on cars", async () => {
      api.modsInstalled.mockResolvedValue(mods);
      renderAt("/installed");
      await screen.findByTestId("garage-toolbar");
      expect(screen.queryByTestId("sounds-open")).not.toBeInTheDocument();
    });
  });
});

describe("settings rollback", () => {
  const preview = {
    last: [{ id: "m2", name: "Ferrari F40" }],
    lastAt: 1,
    all: [
      { id: "m1", name: "BMW M3 G80" },
      { id: "m2", name: "Ferrari F40" },
    ],
    gameconfig: {
      tx: "t",
      chandlingobject: 3000,
      disabled: [{ folder: "lml/gameconfig", name: "Gameconfig 3889", tx: "t" }],
    },
    deps: ["heap-adjuster"],
    orphans: [],
  };

  it("undoes the last install after showing its mods", async () => {
    api.rollbackPreview.mockResolvedValue(preview);
    api.rollbackLast.mockResolvedValue(1);
    renderAt("/settings");
    fireEvent.click(await screen.findByRole("button", { name: "Son kurulumu geri al" }));
    const dialog = await screen.findByTestId("rollback-dialog");
    expect(dialog).toHaveTextContent("Ferrari F40");
    expect(dialog).not.toHaveTextContent("BMW M3 G80");
    expect(api.rollbackLast).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Geri al" }));
    expect(await screen.findByText("1 mod kaldırıldı.")).toBeInTheDocument();
  });

  it("resets everything, dependencies only when ticked", async () => {
    api.rollbackPreview.mockResolvedValue(preview);
    let push: (p: unknown) => void = () => undefined;
    api.onRemoveProgress.mockImplementation((h: unknown) => {
      push = h as (p: unknown) => void;
      return Promise.resolve(() => undefined);
    });
    let finish: (o: {
      mods: number;
      gameconfig: boolean;
      deps: number;
      folders: number;
    }) => void = () => undefined;
    api.rollbackAll.mockReturnValue(
      new Promise((res) => {
        finish = res;
      }),
    );
    renderAt("/settings");
    fireEvent.click(await screen.findByRole("button", { name: "Her şeyi temiz duruma döndür" }));
    const dialog = await screen.findByTestId("rollback-dialog");
    expect(dialog).toHaveTextContent("2 mod kaldırılacak");
    expect(dialog).toHaveTextContent("Gameconfig 3889");
    fireEvent.click(within(dialog).getByRole("checkbox", { name: /heap-adjuster/ }));
    fireEvent.click(screen.getByRole("button", { name: "Temiz duruma döndür" }));
    await waitFor(() => {
      expect(api.rollbackAll).toHaveBeenCalledWith(false);
    });
    // While it runs: the reverse shutter with a real counter, never just "working".
    const overlay = await screen.findByTestId("removal-overlay");
    expect(overlay).toHaveTextContent("Temiz duruma döndürülüyor");
    expect(overlay).toHaveTextContent("Pencereyi kapatma, işlem sürüyor.");
    await waitFor(() => {
      expect(api.onRemoveProgress).toHaveBeenCalled();
    });
    act(() => {
      push({ stage: "writing", done: 69, total: 212, mods: 106 });
    });
    expect(within(overlay).getByTestId("removal-count")).toHaveTextContent(
      "34 / 106 mod kaldırıldı",
    );
    act(() => {
      finish({ mods: 2, gameconfig: true, deps: 0, folders: 0 });
    });
    expect(
      await screen.findByText(
        /Temiz duruma döndürüldü: 2 mod.*GTAForge gameconfig’i kaldırıldı, önceki gameconfig geri geldi\./,
      ),
    ).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.queryByTestId("removal-overlay")).not.toBeInTheDocument();
    });
  });
});

describe("automatic game limits (A32)", () => {
  it("hides the handling-limit note when GTAForge manages the gameconfig", async () => {
    api.modsPickFiles.mockResolvedValue(["C:\\Downloads\\car.rar"]);
    api.modsAnalyze.mockResolvedValue({ ...report, limitsManaged: true });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const notes = await screen.findByTestId("limit-notes");
    expect(notes).not.toHaveTextContent("önerilen değer 3000");
    expect(notes).toHaveTextContent("tahminen 5500 / 6024");
  });

  it("turning management off removes GTAForge's gameconfig", async () => {
    const installed = {
      tx: "t",
      chandlingobject: 3000,
      disabled: [{ folder: "lml/gameconfig", name: "Gameconfig 3889", tx: "t" }],
    };
    api.limitsSetting.mockResolvedValue({ managed: true, installed });
    api.limitsSetManaged.mockResolvedValue({ managed: false, installed: null });
    api.rollbackPreview.mockResolvedValue({
      last: [],
      lastAt: null,
      all: [],
      gameconfig: null,
      deps: [],
      orphans: [],
    });
    renderAt("/settings");
    const box = await screen.findByRole("checkbox", { name: "Oyun limitlerini GTAForge yönetsin" });
    await waitFor(() => {
      expect(box).toBeChecked();
    });
    fireEvent.click(box);
    await waitFor(() => {
      expect(api.limitsSetManaged).toHaveBeenCalledWith(false);
    });
    expect(await screen.findByText(/önceki hâl geri geldi/)).toBeInTheDocument();
    expect(box).not.toBeChecked();
  });
});

describe("large mods (M4.5a)", () => {
  const bigCheck = (over: Partial<Precheck> = {}): Precheck => {
    const base = smallCheck(["port.part1.rar"]);
    return {
      ...base,
      items: base.items.map((i) => ({
        ...i,
        name: "port",
        parts: 3,
        unpacked: 5 * GB,
        needsConfirm: true,
      })),
      needed: 6 * GB,
      ...over,
    };
  };

  it("asks before unpacking a mod over 2 GB and passes the confirmation on", async () => {
    api.modsPickFiles.mockResolvedValue(["port.part1.rar"]);
    api.modsPrecheck.mockResolvedValue(bigCheck());
    api.modsAnalyze.mockResolvedValue(report);
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const body = await screen.findByTestId("large-mod-dialog");
    expect(body).toHaveTextContent("Bu mod açılınca 2 GB’tan büyük olacak");
    expect(body).toHaveTextContent("5.0 GB");
    expect(body).toHaveTextContent("3 parça");
    expect(body).toHaveTextContent("50 GB");
    expect(api.modsAnalyze).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Aç ve analiz et" }));
    await waitFor(() => {
      expect(api.modsAnalyze).toHaveBeenCalledWith(["port.part1.rar"], ["port.part1.rar"]);
    });
    expect(screen.queryByTestId("large-mod-dialog")).not.toBeInTheDocument();
  });

  it("the large-mod question counts the packages inside the archive (NVE)", async () => {
    api.modsPickFiles.mockResolvedValue(["nve.zip"]);
    const base = bigCheck();
    api.modsPrecheck.mockResolvedValue({
      ...base,
      items: base.items.map((i) => ({
        ...i,
        name: "NaturalVision Evolved.zip",
        parts: 1,
        unpacked: 15 * GB,
        nested: 15 * GB,
        nestedCount: 54,
        nestedExact: false,
      })),
      needed: 31 * GB,
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const body = await screen.findByTestId("large-mod-dialog");
    expect(body).toHaveTextContent("30 GB");
    expect(within(body).getByTestId("large-nested")).toHaveTextContent(
      "dış arşiv 15 GB + içindeki 54 paket ~15 GB (bazıları sıkıştırılmış, yaklaşık)",
    );
    expect(body).toHaveTextContent("31 GB");
  });

  it("without enough space nothing can be confirmed; cancel analyses nothing", async () => {
    api.modsPickFiles.mockResolvedValue(["port.part1.rar"]);
    api.modsPrecheck.mockResolvedValue(bigCheck({ storeFree: GB, enoughSpace: false }));
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    expect(await screen.findByTestId("large-no-space")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Aç ve analiz et" })).toBeDisabled();
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Vazgeç" }));
    await waitFor(() => {
      expect(screen.queryByTestId("large-mod-dialog")).not.toBeInTheDocument();
    });
    expect(api.modsAnalyze).not.toHaveBeenCalled();
  });

  it("suggests moving the store to the game's disk", async () => {
    api.modsPickFiles.mockResolvedValue(["port.part1.rar"]);
    api.modsPrecheck.mockResolvedValue(bigCheck({ sameDiskSuggestion: "D:\\GTAForge Mods" }));
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    expect(await screen.findByTestId("large-same-disk")).toHaveTextContent("D:\\GTAForge Mods");
    expect(screen.getByRole("link", { name: "Depo ayarlarına git" })).toHaveAttribute(
      "href",
      "/settings#store-location",
    );
  });

  it("a missing part is named before anything is unpacked", async () => {
    api.modsPickFiles.mockResolvedValue(["port.part1.rar"]);
    const base = smallCheck(["port.part1.rar"]);
    api.modsPrecheck.mockResolvedValue({
      ...base,
      enoughSpace: false,
      items: base.items.map((i) => ({
        ...i,
        name: "port",
        code: "E_INTAKE_MISSING_PART",
        message: "port.part2.rar",
      })),
    });
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    const body = await screen.findByTestId("large-mod-dialog");
    expect(within(body).getByText(/Okunamadı: port/)).toHaveAttribute("role", "alert");
  });

  it("small mods skip the question; a large unpack shows its bytes", async () => {
    let push: (p: ItemProgress) => void = () => undefined;
    api.onModsProgress.mockImplementation((h: unknown) => {
      push = h as (p: ItemProgress) => void;
      return Promise.resolve(() => undefined);
    });
    api.modsPickFiles.mockResolvedValue(["big.7z"]);
    api.modsAnalyze.mockReturnValue(new Promise<BatchReport>(() => undefined));
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    await waitFor(() => {
      expect(api.modsAnalyze).toHaveBeenCalledWith(["big.7z"], []);
    });
    expect(screen.queryByTestId("large-mod-dialog")).not.toBeInTheDocument();
    act(() => {
      push({
        index: 0,
        total: 1,
        path: "big.7z",
        name: "big.7z",
        stage: "unpacking",
        code: null,
        message: null,
        report: null,
        doneBytes: GB,
        totalBytes: 4 * GB,
      });
    });
    const strip = await screen.findByTestId("analysis-strip");
    expect(within(strip).getByTestId("strip-bytes")).toHaveTextContent("1.0 GB / 4.0 GB");
    expect(within(strip).getByTestId("segment-fill")).toHaveStyle({ width: "25%" });
  });
});

describe("byte progress of one large archive (owner re-test 2026-12-04)", () => {
  it("moves while the archive is read and while it is unpacked, never back", async () => {
    let push: (p: ItemProgress) => void = () => undefined;
    api.onModsProgress.mockImplementation((h: unknown) => {
      push = h as (p: ItemProgress) => void;
      return Promise.resolve(() => undefined);
    });
    api.modsPickFiles.mockResolvedValue(["big.part1.rar"]);
    api.modsAnalyze.mockReturnValue(new Promise<BatchReport>(() => undefined));
    renderAt("/");
    fireEvent.click(await screen.findByRole("button", { name: /Arşiv seç/ }));
    await waitFor(() => {
      expect(api.modsAnalyze).toHaveBeenCalled();
    });
    const packed = 2.5 * GB;
    const unpacked = 2.5 * GB;
    const ev = (stage: ItemProgress["stage"], done: number, total: number, ratio: number) => ({
      index: 0,
      total: 1,
      path: "big.part1.rar",
      name: "big.part1.rar",
      stage,
      code: null,
      message: null,
      report: null,
      doneBytes: done,
      totalBytes: total,
      ratio,
    });
    const widths: number[] = [];
    const width = () =>
      Number.parseFloat(
        within(screen.getByTestId("analysis-strip")).getByTestId("segment-fill").style.width,
      );
    act(() => {
      push(ev("reading", 0.5 * GB, packed, 0.1));
    });
    const strip = await screen.findByTestId("analysis-strip");
    expect(within(strip).getByTestId("strip-bytes")).toHaveTextContent(
      "big.part1.rar okunuyor: 512 MB / 2.5 GB · %10",
    );
    widths.push(width());
    act(() => {
      push(ev("reading", 2.5 * GB, packed, 0.5));
    });
    widths.push(width());
    act(() => {
      push(ev("unpacking", 1.25 * GB, unpacked, 0.75));
    });
    expect(within(strip).getByTestId("strip-bytes")).toHaveTextContent(
      "big.part1.rar açılıyor: 1.3 GB / 2.5 GB · %75",
    );
    widths.push(width());
    expect(widths).toEqual([10, 50, 75]);
    expect(within(strip).getByLabelText(/okunuyor|açılıyor/)).toHaveAttribute(
      "data-stage",
      "unpacking",
    );
  });
});

describe("add-on engine sounds (A115)", () => {
  it("names the sound on the card and counts a sound, not a map", async () => {
    const first = report.mods[0];
    if (!first) throw new Error("fixture");
    const rb26 = {
      ...first,
      cleanName: "RB26",
      installable: 0,
      installableScripts: 0,
      installableMaps: 1,
      analysis: {
        ...first.analysis,
        modId: "rb26",
        modName: "rb26.zip",
        claims: [
          {
            handler: "sound",
            kind: "soundAddon" as const,
            title: "str020rb26",
            files: ["add-on/sound_str020rb26/dlc.rpf"],
            ignored: [
              {
                rel: "fivem/sound_str020rb26/sfx/dlc_str020rb26/str020rb26.awc",
                reason: { code: "sound_copy_unused", args: [] },
              },
            ],
            score: 95,
            evidence: [{ code: "sound_pack_found", args: ["str020rb26"] }],
            warnings: [],
            infos: [{ code: "sound_name", args: ["str020rb26"] }],
            needs: ["lml"],
            question: null,
            blocker: null,
            detail: {
              type: "map" as const,
              dlcName: "str020rb26",
              device: "dlc_str020rb26",
              ymaps: 0,
              ytyps: 0,
              collisions: 0,
              models: 0,
              textures: 0,
              archives: 1,
              vehicles: false,
              packRefs: [],
            },
          },
        ],
      },
    };
    api.modsCurrent.mockResolvedValue({
      ...report,
      conflicts: [],
      installable: 0,
      installableMaps: 1,
      mods: [rb26],
    });
    renderAt("/");
    const row = await screen.findByTestId("mod-report");
    expect(within(row).getByTestId("confidence")).toHaveTextContent(
      "Add-on motor sesi · Ses adı: str020rb26",
    );
    const bar = screen.getByTestId("summary-bar");
    expect(bar).toHaveTextContent("1 ses");
    expect(bar).not.toHaveTextContent("harita");
  });
});
