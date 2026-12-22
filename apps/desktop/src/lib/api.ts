// Typed wrappers around the Tauri commands in src-tauri/src/commands.rs.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface RpfCapabilities {
  readOpen: boolean;
  writeOpen: boolean;
  readEncrypted: boolean;
  writeEncrypted: boolean;
}

export type GameEdition = "legacy" | "enhanced";
export type InstallSource = "steam" | "epic" | "rockstar" | "disk" | "manual";

export interface FileVersion {
  major: number;
  minor: number;
  build: number;
  revision: number;
}

export interface GameInstall {
  root: string;
  edition: GameEdition;
  sources: InstallSource[];
  exeVersion: FileVersion | null;
  build: number | null;
}

export interface GameSearch {
  games: GameInstall[];
  /** Named by a launcher, on a disk that is not attached. */
  offline: { root: string; source: InstallSource }[];
  /** Disks that did not answer in time. */
  slow: string[];
  cancelled: boolean;
}

export interface SystemInfo {
  appVersion: string;
  coreVersion: string;
  rpfVersion: string;
  rpfCapabilities: RpfCapabilities;
  game: GameInstall | null;
  /** The selected game when its disk or folder cannot be reached now. */
  unreachableGame?: { root: string; diskMissing: boolean } | null;
  buildChange: { from: number; to: number } | null;
}

/** A newer version of GTAForge itself (docs/updater.md). */
export interface AppUpdate {
  version: string;
  /** What is new, short lines in both languages; may be empty. */
  news: Record<"tr" | "en", string[]>;
}

/** The answer to "is there a newer GTAForge?" (docs/updater.md). */
export type AppUpdateAnswer =
  { kind: "off" | "upToDate" | "offline" | "failed" } | { kind: "found"; update: AppUpdate };

export interface AppUpdateSettings {
  version: string;
  /** This build can update itself (release builds only). */
  supported: boolean;
  auto: boolean;
  /** When the server last answered, seconds since 1970. */
  checkedAt: number | null;
}

/** Facts for "Sorun raporunu kopyala": no path, no user name. */
export interface SupportReport {
  appVersion: string;
  build: number | null;
  exeVersion: string | null;
  store: InstallSource | null;
  disk: "internal" | "external" | "unknown";
  deps: { name: string; state: DepStatus["state"]; version: string | null }[];
  mods: { name: string; enabled: boolean }[];
}

/** A group of tools the "Oyun açılmıyor" helper turned off. */
export interface LaunchGroup {
  layer: "shvdn" | "asi" | "cars" | "lml";
  files: string[];
}

/** The "Oyun açılmıyor" helper (docs/launch-check.md). */
export interface LaunchCheck {
  off: LaunchGroup[];
  outcome: { culprit: LaunchGroup | null } | null;
  /** Something is put back as soon as the game is closed. */
  waiting: boolean;
  /** Error code when putting back failed. */
  error: string | null;
}

/** What "Kenara al ve doğrusunu kur" does with the gameconfigs. */
export interface GameconfigFix {
  aside: { path: string; fault: "extra" | "noInstallXml" | "broken" }[];
  /** The one that stays. */
  keep: string | null;
  install: "gtaforge" | "community" | null;
}

export type Severity = "ok" | "info" | "warning" | "error";
export type Fix =
  | "closeGame"
  | "openDependencies"
  | "acknowledgeBuildChange"
  | "cleanEmptyFolders"
  | "removeOrphanFolders"
  | "changeBackupLocation"
  | "changeStoreLocation"
  | "moveReShadeToAsi"
  | "putEnhancedLoaderAside"
  | "restoreEnhancedLoader"
  | "fixGameconfig"
  | "restoreGameconfig"
  | "openVcRedistPage"
  | "openDotnetPage";

/** The two folders that can move to another disk (A43, A46). */
export type FolderWhich = "backups" | "store";

/** Where the journal keeps its backups, or the mod store (Doctor, Settings). */
export interface BackupInfo {
  which: FolderWhich;
  path: string;
  /** The user chose this folder (not the AppData default). */
  custom: boolean;
  files: number;
  bytes: number;
  free: number | null;
  /** A folder on a roomier disk when the default disk is tight. */
  suggestion: string | null;
  moving: boolean;
}

/** A checked move of the backups (or the store), shown before the user confirms. */
export interface BackupMovePlan {
  which: FolderWhich;
  from: string;
  to: string;
  files: number;
  bytes: number;
  free: number | null;
}

export interface BackupProgress {
  which: FolderWhich;
  done: number;
  total: number;
}

/** One dropped item before analysis (A44, A45). */
export interface PrecheckItem {
  /** The path that is read (the first part of a multi-part set). */
  path: string;
  name: string;
  parts: number;
  packed: number;
  unpacked: number;
  /** Content of the archives inside, unpacked too. */
  nested?: number;
  nestedCount?: number;
  /** Every nested size read from a listing (else partly estimated). */
  nestedExact?: boolean;
  needsConfirm: boolean;
  code: string | null;
  message: string | null;
}

/** Sizes and free space before a large analysis (A44, A46). */
export interface Precheck {
  items: PrecheckItem[];
  storeDir: string;
  storeFree: number | null;
  needed: number;
  enoughSpace: boolean;
  /** A store folder on the game's disk, offered for large mods. */
  sameDiskSuggestion: string | null;
}

export interface DisabledGameconfig {
  folder: string;
  name: string | null;
  tx: string;
}

export interface GameconfigInstalled {
  tx: string;
  chandlingobject: number;
  disabled: DisabledGameconfig[];
}

export interface LimitsSetting {
  managed: boolean;
  installed: GameconfigInstalled | null;
}

export interface RollbackPreview {
  last: { id: string; name: string }[];
  lastAt: number | null;
  all: { id: string; name: string }[];
  gameconfig: GameconfigInstalled | null;
  deps: string[];
  orphans: string[];
}

export interface OrphanFolder {
  folder: string;
  empty: boolean;
  files: number;
  bytes: number;
}

export interface Check {
  id: string;
  code: string;
  severity: Severity;
  params: Record<string, string>;
  fix: Fix | null;
}

export interface DoctorReport {
  game: GameInstall | null;
  checks: Check[];
  /** GTAForge just moved ReShade to an ASI by itself (A75). */
  reshadeFixed?: boolean;
}

export type DepState = "installed" | "missing" | "outdated" | "incompatible" | "unverified";
export type DepReason =
  | "detectUnverified"
  | "buildNotListed"
  | "shvdnTooOld"
  | "shvBuildMismatch"
  | "newerRelease"
  | "versionUnknown"
  | "testedByGtaforge"
  | "noReleaseForBuild"
  | "scriptHookVLoader"
  | "otherLoader"
  | "managedByGtaforge";

export interface DepStatus {
  id: string;
  name: string;
  requirement: "required" | "optional";
  requirementNote: string;
  officialPage: string;
  installKind: "copyFiles" | "ownInstaller" | "pageOnly";
  state: DepState;
  reasons: DepReason[];
  detectedFiles: string[];
  installedVersion: string | null;
  installedByGtaforge: boolean;
  latestVersion: string | null;
  canDownload: boolean;
  canInstallFromFile: boolean;
  canUninstall: boolean;
  /** Installed by dropping the download on the Install screen. */
  dropInstall?: boolean;
  manualGuide: boolean;
  privacyNote: boolean;
}

export interface Preview {
  depId: string;
  version: string;
  sha256: string;
  items: { path: string; replaces: boolean }[];
  runsInstaller: boolean;
}

export interface InstallOutcome {
  txId: string | null;
  launchedInstaller: boolean;
}

export interface FirstRun {
  hasGame: boolean;
  missingRequired: string[];
  showDependencies: boolean;
}

export interface DownloadProgress {
  id: string;
  received: number;
  total: number | null;
}

/** Error shape returned by every command (`CommandError` in Rust). */
export interface CommandError {
  code: string;
  message: string;
}

/** A failure on the client side, using the same `{ code, message }` shape as a Rust error. */
export class CommandFailure extends Error implements CommandError {
  constructor(
    public readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = "CommandFailure";
  }
}

// ---- Mods (M2)

export interface Note {
  code: string;
  args: string[];
}

/** M7a: a Garage mod as a pack would list it. */
export interface PackEntry {
  id: string;
  title: string;
  archive: string;
  version: string | null;
  link: string | null;
  enabled: boolean;
}

/** A row of "Paketlerim": a pack made or opened on this PC. */
export interface ListedPack {
  path: string;
  name: string;
  mods: number;
  /** In the Garage; `null` when the file cannot be read. */
  installed: number | null;
  created: boolean;
  at: number;
  file: "ok" | "missing" | "broken";
}

/** M7a: a mod pack opened on the Install page. */
export interface PackView {
  name: string;
  edition: string;
  build: number | null;
  buildDiffers: boolean;
  mods: {
    id: string;
    title: string;
    archive: string;
    version: string | null;
    link: string | null;
    installed: boolean;
    models: string[];
  }[];
}

export interface Question {
  key: string;
  code: string;
  options: { id: string; label: Note }[];
  suggested: string | null;
}

export interface Claim {
  handler: string;
  kind:
    | "vehicleAddon"
    | "scriptAsi"
    | "scriptDotNet"
    | "scriptLibrary"
    | "mapAddon"
    | "pedAddon"
    | "weaponAddon"
    | "soundAddon"
    | "menyooPlacement"
    | "mapEditorPlacement"
    | "replace"
    | "reShadePreset"
    | "oivPackage"
    | "ragePlugin";
  title: string;
  files: string[];
  ignored: { rel: string; reason: Note }[];
  score: number;
  evidence: Note[];
  warnings: Note[];
  /** Neutral facts that need no action (A29). */
  infos: Note[];
  needs: string[];
  question: Question | null;
  /** A question a remembered choice answered (A144): shown as picked, changeable. */
  answered?: { question: Question; chosen: string };
  blocker: Note | null;
  detail:
    | { type: "none" }
    | {
        type: "vehicle";
        models: {
          modelName: string;
          gameName: string;
          makeName: string;
          vehicleClass: string;
        }[];
        dlcName: string | null;
        largeResources: string[];
        handlingItems: number;
      }
    | {
        type: "script";
        runtime: ScriptRuntime;
        /** The SHVDN version the assembly was built against. */
        shvdnVersion: string | null;
        assembly: { name: string; version: number[] } | null;
        libraries: { name: string; version: number[] }[];
        imports: string[];
        files: { rel: string; target: string }[];
        /** Legacy SHVDN v2 DLLs and their compatibility patch (A42). */
        compatPatch?: CompatPatch[];
      }
    | {
        type: "map";
        dlcName: string | null;
        device: string | null;
        ymaps: number;
        ytyps: number;
        collisions: number;
        models: number;
        textures: number;
        archives: number;
        vehicles: boolean;
        packRefs: string[];
        /** Add-on ped (A105): spawn names, outfit folder name. */
        peds?: string[];
        pedLabel?: string | null;
        /** Folder of an alternative texture ("Closed Eyes"), tick box. */
        pedAlt?: string | null;
        /** The outfit is installed as male (A106). */
        pedMale?: boolean;
        /** Streamed ped (A114): component files in the model's folder. */
        pedStreamed?: boolean;
        /** Alternative component files of a streamed ped (A114). */
        pedParts?: PedPart[];
        /** Add-on weapon pack (M6): spawn names (`WEAPON_…`). */
        weapons?: string[];
      }
    | {
        type: "placement";
        rel: string;
        target: string;
        placements: number;
        tool?: string;
        /** Further files of the part (Menyoo outfits, A114). */
        more?: { rel: string; target: string }[];
      }
    | {
        type: "replace";
        category: ReplaceCategory;
        model: string;
        files: { rel: string; target: string }[];
        keepInstalled: boolean;
      }
    | {
        type: "reShade";
        rel: string;
        target: string;
        techniques: string[];
        heavy: string[];
        missing: string[];
        binary?: string | null;
        shaders?: [string, string][];
      }
    | {
        /** An OIV install package installed as a whole (M6a). */
        type: "oiv";
        dir: string;
        title: string;
        packs: { name: string; source: string }[];
        registered: string[];
        replacements: {
          source: string;
          inner: string | null;
          target: { kind: "gamePath" | "byName"; value: string };
          shown: string;
        }[];
        rootFiles: { source: string; dest: string }[];
        launchers: string[];
        deletes: string[];
        skipped: { code: string; what: string }[];
        movies: { shown: string; format: string; installed: boolean }[];
        /** The package's shader files (`.fxc`): off unless ticked or known to work. */
        shaders?: { files: string[]; on: boolean; knownWorks: boolean } | null;
        reshadeBuild?: { source: string; used: boolean } | null;
        /** A94: the mod's documents ask for in-game MSAA off. */
        msaaOff?: { document: string; turnOff: boolean } | null;
        reshadePreset?: { options: string[]; chosen: string } | null;
        /** M6a: the mod's optional add-ons (first package only). */
        addons?: OivAddon[];
        /** M4.5b: the mod's layouts when this package is the chosen one. */
        variants?: { dir: string; title: string }[];
        variantKey?: string | null;
      };
}

/** A42: one legacy SHVDN v2 DLL; `off` (default) / `on` are the user's choice. */
export interface CompatPatch {
  rel: string;
  target: string;
  sha256: string;
  fromVersion: string;
  /** A145: moved SHVDN methods the copy is pointed at (empty for the v2 name). */
  methods?: string[];
  toVersion: string;
  state: "off" | "on" | "refused" | "forbidden";
  refusal?: string | null;
}

/** Answer key of an OIV package's movie choice (A89). */
/** Answer key of one add-on ped's tick box (A105): `skip` / `install`. */
export const pedOffKey = (model: string) => `variant:ped-off:${model.toLowerCase()}`;
/** Answer key of an add-on ped's alternative texture (A106): `on` / `off`. */
/** Answer key of the mod-wide female / male question (one per mod card). */
export const pedGenderKey = "variant:ped-gender";
/** Answer key of one outfit's own female / male choice (an exception). */
export const pedKey = (model: string) => `variant:ped:${model.toLowerCase()}`;
/** A set of alternative component files of a streamed ped (A114). */
export interface PedPart {
  key: string;
  /** The mod's folder name ("Denim Jacket"). */
  label: string;
  texture: boolean;
  on: boolean;
  excludes: string[];
}

export const pedPartKey = (model: string, key: string) =>
  `variant:ped-part:${model.toLowerCase()}:${key}`;
export const pedAltKey = (model: string) => `variant:ped-alt:${model.toLowerCase()}`;

/** A part the user switched off in the report (core `PART_OFF`). */
export const isOff = (c: { infos: { code: string }[] }) =>
  c.infos.some((n) => n.code === "part_off");

export const oivMoviesKey = (dir: string) => `variant:oiv:movies:${dir}`;
export const oivShadersKey = (dir: string) => `variant:oiv:shaders:${dir}`;

/** Answer key of an OIV package's own ReShade build choice (A92). */
export const oivReShadeBuildKey = (dir: string) => `variant:oiv:reshade_build:${dir}`;
export const oivMsaaKey = (dir: string) => `variant:oiv:msaa:${dir}`;
/** A135: the ReShade preset an OIV package's look starts with. */
export const oivPresetKey = (dir: string) => `variant:oiv:reshade_preset:${dir}`;
export const oivAddonKey = (dir: string) => `variant:oiv:addon:${dir}`;

/** A group of an installed OIV package's LML replacements (M4.5b). */
export interface OivFileGroup {
  part: number;
  title: string;
  folder: string;
  /** Game folder (`update:/dlc_patch`), archive (`x64a.rpf`) or `outdated`. */
  key: string;
  files: string[];
  on: boolean;
  /** A known problem of the group (A113), shown under its name. */
  note?: string | null;
}

/** An optional add-on package of a mod (M6a). */
export interface OivAddon {
  dir: string;
  title: string;
  /** Short id for texts (`white_street_lights`). */
  slug: string;
  /** Its folder below the add-ons folder; one variant per group. */
  group: string;
  /** Ticked (report) or installed (Garage). */
  selected: boolean;
  /** Add-ons it cannot go with. */
  conflicts: string[];
  /** Why GTAForge cannot install it (a note code). */
  blocked: string | null;
}

/** Answer key of a file's compatibility patch choice. */
export const compatPatchKey = (target: string) => `compat_patch:${target.toLowerCase()}`;

export type ScriptRuntime =
  "scriptHookV" | "asiLoader" | "shvdn3" | "shvdn2" | "shvdnSource" | "ragePluginHook";

export interface Analysis {
  modId: string;
  modName: string;
  claims: Claim[];
  overlaps: { rel: string; claims: number[] }[];
  unclaimed: string[];
  readmes: string[];
  extras: string[];
  /** Notes about the mod as a whole (e.g. LUA scripts not supported). */
  infos: Note[];
}

export type Resolution =
  | { type: "rename"; part: string; from: string; to: string }
  | { type: "reassignId"; part: string; kind: string; from: number; to: number }
  | { type: "skip"; part: string };

export interface Conflict {
  kind: string;
  value: string;
  parts: string[];
  vanilla: boolean;
  installed: string[];
  suggestions: Resolution[];
  /** Parts whose resolution is the user's own choice. */
  chosen: string[];
}

export interface ModReport {
  analysis: Analysis;
  readmes: { rel: string; text: string }[];
  cleanName: string;
  displayName: string | null;
  thumbnail: string | null;
  /** Outfit pictures of its add-on peds, model -> data URL (A105). */
  pedPictures?: Record<string, string>;
  /** The user's mappings of unrecognised files: rel → "root" | "scripts". */
  mapped: Record<string, string>;
  /** Compatibility with the game build (M3.5); null while analysing. */
  compat?: Compat | null;
  /** Vehicle / script parts of this mod that would be installed. */
  installable?: number;
  installableScripts?: number;
  /** Map packs that can be installed (M4). */
  installableMaps?: number;
  /** Parts of any kind that would be installed (the install button's count). */
  installableParts?: number;
  /** Replacements of base-game models in this mod (M5a). */
  installableReplaces?: number;
  location?: ModLocation | null;
  settings?: ModSetting[];
  /** Bytes the mod takes once installed (not the archive size). */
  installBytes?: number;
  /** Already installed: its name in the Garage (left out unless installed again). */
  installedAs?: string | null;
  /** Suits of a superhero script and the model each wants (A112). */
  suitModels?: { suit: string; model: string; installed: boolean | null }[];
}

export interface Compat {
  label: "compatible" | "unknown" | "needsNewer" | "knownIssue" | "missingPack" | "patched";
  reasons: Note[];
  hints: Note[];
  defaultInstall: boolean;
}

export interface ItemProgress {
  index: number;
  total: number;
  path: string;
  name: string;
  stage: "queued" | "reading" | "unpacking" | "analysing" | "done" | "failed" | "cancelled";
  code: string | null;
  message: string | null;
  report: ModReport | null;
  /** While reading: bytes read of the archive; while unpacking: bytes
   * written of the estimate (A49). */
  doneBytes?: number | null;
  totalBytes?: number | null;
  /** Reading and unpacking together, 0..1, for one steady bar. */
  ratio?: number | null;
}

/** A dependency download recognised in the drop. */
export interface DroppedDep {
  depId: string;
  name: string;
  /** "?" when the download does not say. */
  version: string;
  known: boolean;
  state: "new" | "alreadyInstalled" | "update" | "otherPresent";
  canInstall: boolean;
  items: { path: string; replaces: boolean }[];
  options: { id: "args" | "trainer"; file: string; defaultOn: boolean }[];
  leftOut: { file: string; reason: string }[];
  notes: { code: string; args: string[] }[];
}

export interface DepDone {
  id: string;
  name: string;
  version: string;
}

export interface BatchReport {
  mods: ModReport[];
  /** LML, Script Hook V, gameconfig downloads of the drop. */
  deps?: DroppedDep[];
  /** A lone gameconfig.xml was dropped. */
  bareGameconfig?: boolean;
  /** A mod of the batch loads through LML and LML is missing. */
  lmlMissing?: boolean;
  conflicts: Conflict[];
  failures: { path: string; code: string; message: string }[];
  installable: number;
  /** Script parts that would be installed (M3). */
  installableScripts: number;
  installableMaps?: number;
  /** Unrecognised files the user mapped to a target. */
  mapped: number;
  /** Limit advisor for installed + this batch; null without a game. */
  limits: LimitAdvice | null;
  /** GTAForge manages the gameconfig: no handling-limit notes in the report. */
  limitsManaged: boolean;
  /** What the script mods need, against the game (M3 3.3). */
  scriptNeeds: ScriptNeed[];
  /** Replacements of base-game models that can be installed (M5a). */
  installableReplaces?: number;
  /** Game files the batch replaces that another mod replaces too (M5a). */
  replaceConflicts?: ReplaceConflict[];
  /** Sum of the mods' install sizes. */
  installBytes?: number;
  /** Free space on the game's disk; null without a game. */
  freeBytes?: number | null;
}

/** One row of the disk usage view: a group, a mod or a folder. */
export interface UsageNode {
  key: string;
  label: string;
  modId?: string | null;
  /** Sum of the file sizes (what Explorer shows). */
  apparent: number;
  /** What the disk really loses: hard-linked files count once. */
  real: number;
  children: UsageNode[];
}

export interface DiskUsage {
  mods: UsageNode;
  store: UsageNode;
  backups: UsageNode;
  /** The game's lml folder as a whole; overlaps `mods`, not in the total. */
  lml: UsageNode;
  totalApparent: number;
  totalReal: number;
  scannedAt: number;
}

export type ReplaceCategory =
  "vehicle" | "weapon" | "ped" | "data" | "oiv" | "sound" | "map" | "game";

export interface ConflictPart {
  modId: string;
  modName: string;
  partIndex: number;
}

/** A base-game model the batch replaces that another mod replaces too. */
export interface ReplaceConflict {
  model: string;
  category: ReplaceCategory;
  files: string[];
  newParts: ConflictPart[];
  installed: ConflictPart[];
  /** Answer key for "keep installed" (`keep`) or "use the new one" (`new`). */
  answerKey: string;
  keepInstalled: boolean;
}

export interface InstalledReplace {
  modId: string;
  modName: string;
  partIndex: number;
  category: ReplaceCategory;
  model: string;
  folder: string;
  targets: string[];
  priority: number;
}

/** A replaced model; the last part is the one the game uses. */
export interface ReplacedModel {
  model: string;
  category: ReplaceCategory;
  parts: InstalledReplace[];
}

export interface ScriptNeed {
  /** Dependency id or `library:<assembly>`. */
  id: string;
  name: string;
  state:
    | "ok"
    | "inBatch"
    | "missing"
    | "tooOld"
    | "incompatible"
    | "unverified"
    | "noKnownRelease"
    | "conflict";
  needed: string | null;
  present: string | null;
  mods: string[];
  action: "dependencies" | "addArchive" | "none";
}

export interface LimitAdvice {
  build: number | null;
  handlingInstalled: number;
  handlingNew: number;
  handlingStatus: "ok" | "raiseAdvised" | "raiseNeeded" | "noGameconfig" | "unknownBuild";
  chandlingobject: number | null;
  chandlingobjectNeeded: number | null;
  gameconfigFile: string | null;
  gameconfigKnown: boolean;
  archivesEstimate: number | null;
  archiveLimit: number | null;
  archiveStatus: "ok" | "near" | "over" | "unknown";
}

/** `mods://install-progress`: merged packs, then journal steps. */
/** Progress of a removal (`mods://remove-progress`). */
export interface RemoveProgress {
  stage: "building" | "writing";
  /** building: packs; writing: bytes copied or backed up. */
  done: number;
  total: number;
  /** Mods being removed in this run. */
  mods: number;
  /** Packs rebuilt in this removal (the first half of the work when > 0). */
  rebuilds: number;
}

export interface InstallProgress {
  stage: "building" | "writing";
  done: number;
  total: number;
  /** done / total are bytes (writing, A49). */
  bytes?: boolean;
}

export interface ModsInstallOutcome {
  txId: string;
  packs: string[];
  skipped: string[];
  /** Parts not installed because the user keeps files already there. */
  kept: string[];
  /** Settings files that got the user's own values back. */
  restored?: string[];
  /** A94: in-game MSAA was turned off; the values it had ("4,4"). */
  msaaWas?: string | null;
}

export interface InstalledMod {
  id: string;
  name: string;
  displayName: string | null;
  cleanName: string;
  thumbnail: string | null;
  /** Outfit pictures of its add-on peds, model -> data URL (A105). */
  pedPictures?: Record<string, string>;
  /** Add-on ped outfits the user left unticked, as the report named them. */
  pedsLeftOut?: string[];
  /** Parts left out on purpose at install, with the report's reason. */
  partsLeftOut?: { title: string; reason: Note }[];
  sizeBytes: number;
  installedAt: number;
  parts: {
    title: string;
    models: string[];
    /** The mod's own name of a model GTAForge renamed (same order). */
    renamedFrom: (string | null)[];
    classes: string[];
    pack: string | null;
    folder: string;
    /** vehicle, manual, scriptAsi, scriptDotNet, scriptLibrary, map, menyooPlacement. */
    kind: string;
    files: string[];
    /** Library parts: other installed mods that use its files. */
    sharedUsers: number;
    /** Files installed with the compatibility patch (A42). */
    compatPatched?: string[];
    patchedOriginals?: string[];
    /** Spawn names of an add-on ped part (A105). */
    peds?: string[];
    /** What that ped is (its outfit folder's name). */
    pedLabel?: string | null;
    /** Spawn names of an add-on weapon part (M6). */
    weapons?: string[];
  }[];
  /** A library mod's version, shown instead of its archive name. */
  version?: string | null;
  /** Installed mods that stop working without this one (ids). */
  neededBy?: string[];
  /** Installed mods that use this library; the file stays for them (ids). */
  usedBy?: string[];
  /** Shared libraries this mod uses, with the other mods using them (ids). */
  libraries?: { name: string; with: string[] }[];
  /** The key that opens a script's menu, when its .ini says so. */
  menuKey?: string | null;
  /** A key clash with another installed mod: [clash id, shared key]. */
  keyConflict?: [string, string] | null;
  /** A92: the package's own ReShade build in use (true) or offered (false). */
  reshadeBuild?: boolean | null;
  /** A94: the mod asks for MSAA off; whether GTAForge keeps it off. */
  msaaOff?: boolean | null;
  /** What the mod's package left out (`oiv_skip_*` codes, what). */
  leftOut?: { code: string; what: string }[];
  /** A137: the installed mod whose file this one updated. */
  updateOf?: string | null;
  /** A137: the installed mod that updated this one's file. */
  updatedBy?: string | null;
  /** A135: the package's ReShade presets and the one in use ("" = none). */
  reshadePresets?: { options: string[]; current: string } | null;
  /** M6a: the mod's optional add-ons; `selected` = installed. */
  addons?: OivAddon[];
  /** Disabled for a while (M3.5): out of the game, stored copy kept. */
  disabled?: boolean;
  /** Why it looks risky on this game build (M3.5). */
  risk?: Compat | null;
  /** Where it is in the game (M4). */
  location?: ModLocation | null;
  /** Settings the user should know about, with the game's values (M4). */
  settings?: ModSetting[];
}

/** What comes after the Garage list, by mod id: read from the stored mods. */
export type InstalledChecks = Pick<InstalledMod, "risk" | "location" | "settings" | "leftOut">;

/** A place in the game and where GTAForge learnt it. */
export interface ModLocation {
  x: number;
  y: number;
  z: number;
  source: "facts" | "menyoo" | "mapEditor" | "readme";
}

/** A mod setting from the owner's data (`data/mod-facts.json`). */
export interface ModSetting {
  file: string;
  section: string;
  key: string;
  suggested: string;
  /** i18n code: `settingAbout.<about>`. */
  about: string;
  current: string | null;
  shipped: string | null;
}

export function isCommandError(e: unknown): e is CommandError {
  return (
    typeof e === "object" &&
    e !== null &&
    typeof (e as Record<string, unknown>).code === "string" &&
    typeof (e as Record<string, unknown>).message === "string"
  );
}

/** True inside the Tauri webview; false in Vite preview and in tests. */
export const inTauri = (): boolean => isTauri();

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri()) {
    throw new CommandFailure("E_NO_TAURI", "Not running inside the desktop app");
  }
  return invoke<T>(cmd, args);
}

export const api = {
  systemInfo: () => call<SystemInfo>("system_info"),
  detectGames: () => call<GameSearch>("detect_games"),
  cancelDetectGames: () => call<null>("cancel_detect_games"),
  selectGame: (root: string) => call<GameInstall>("select_game", { root }),
  pickGameFolder: () => call<GameInstall | null>("pick_game_folder"),
  doctorRun: () => call<DoctorReport>("doctor_run"),
  ackBuildChange: () => call<null>("ack_build_change"),
  reshadeMoveToAsi: () => call<string>("reshade_move_to_asi"),
  runtimeOpenPage: (which: "vcRedist" | "dotnet48") => call<null>("runtime_open_page", { which }),
  enhancedLoaderAside: () => call<null>("enhanced_loader_aside"),
  enhancedLoaderRestore: () => call<null>("enhanced_loader_restore"),
  depsInstallDropped: (picks: { id: string; choices: { args: boolean; trainer: boolean } }[]) =>
    call<DepDone[]>("deps_install_dropped", { picks }),
  reshadeAutoFix: () => call<boolean>("reshade_auto_fix"),
  reshadeAutoSetting: () => call<boolean>("reshade_auto_setting"),
  reshadeSetAuto: (on: boolean) => call<boolean>("reshade_set_auto", { on }),
  depsStatus: () => call<DepStatus[]>("deps_status"),
  depsOpenPage: (id: string) => call<null>("deps_open_page", { id }),
  openGameFolder: () => call<null>("open_game_folder"),
  depsDownload: (id: string) => call<Preview>("deps_download", { id }),
  depsPickFile: (id: string) => call<Preview | null>("deps_pick_file", { id }),
  depsConfirmInstall: (id: string) => call<InstallOutcome>("deps_confirm_install", { id }),
  depsCancel: (id: string) => call<null>("deps_cancel", { id }),
  depsUninstall: (id: string) => call<string>("deps_uninstall", { id }),
  firstRunCheck: () => call<FirstRun>("first_run_check"),
  modsAnalyze: (paths: string[], confirmed: string[] = []) =>
    call<BatchReport>("mods_analyze", { paths, confirmed }),
  modsPrecheck: (paths: string[]) => call<Precheck>("mods_precheck", { paths }),
  modsCancel: () => call<null>("mods_cancel"),
  modsCurrent: () => call<BatchReport | null>("mods_current"),
  modsPending: () => call<string[]>("mods_pending"),
  modsDiscard: () => call<null>("mods_discard"),
  modsDisable: (id: string) => call<null>("mods_disable", { id }),
  modsEnable: (id: string) => call<ModsInstallOutcome>("mods_enable", { id }),
  modsForgetDisabled: (id: string) => call<null>("mods_forget_disabled", { id }),
  modsSetSetting: (id: string, file: string, key: string, apply: boolean) =>
    call<null>("mods_set_setting", { id, file, key, apply }),
  modsReshadeBuild: (id: string, useBuild: boolean) =>
    call<null>("mods_reshade_build", { id, useBuild }),
  modsReshadePreset: (id: string, preset: string) =>
    call<null>("mods_reshade_preset", { id, preset }),
  modsMsaaOff: (id: string, off: boolean) => call<string | null>("mods_msaa_off", { id, off }),
  modsOivAddon: (id: string, dir: string, on: boolean) =>
    call<null>("mods_oiv_addon", { id, dir, on }),
  modsOivFileGroups: (id: string) => call<OivFileGroup[]>("mods_oiv_file_groups", { id }),
  modsOivFiles: (id: string, part: number, folder: string, key: string, on: boolean) =>
    call<null>("mods_oiv_files", { id, part, folder, key, on }),
  modsInstall: (exclude: string[] = [], reinstall: string[] = []) =>
    call<ModsInstallOutcome>("mods_install", { exclude, reinstall }),
  modsInstalled: () => call<InstalledMod[]>("mods_installed"),
  modsInstalledChecks: () => call<Record<string, InstalledChecks>>("mods_installed_checks"),
  soundsList: () => call<CarSoundsView>("sounds_list"),
  soundsSet: (list: SoundAssignment[]) => call<string>("sounds_set", { list }),
  soundsUndo: (tx: string) => call<null>("sounds_undo", { tx }),
  diskUsageCached: () => call<DiskUsage | null>("disk_usage_cached"),
  diskUsageScan: () => call<DiskUsage>("disk_usage_scan"),
  modsUninstall: (id: string) => call<string>("mods_uninstall", { id }),
  modsReplaced: () => call<ReplacedModel[]>("mods_replaced"),
  modsReplaceWinner: (modId: string, part: number) =>
    call<null>("mods_replace_winner", { modId, part }),
  modsSetImage: (id: string) => call<string | null>("mods_set_image", { id }),
  supportReport: () => call<SupportReport>("support_report"),
  launchCheckState: () => call<LaunchCheck>("launch_check_state"),
  launchCheckNext: () => call<LaunchCheck>("launch_check_next"),
  launchCheckOpened: () => call<LaunchCheck>("launch_check_opened"),
  launchCheckStop: () => call<LaunchCheck>("launch_check_stop"),
  gameconfigFixPreview: () => call<GameconfigFix>("gameconfig_fix_preview"),
  gameconfigFix: () => call<GameconfigFix>("gameconfig_fix"),
  gameconfigFixUndo: () => call<string[]>("gameconfig_fix_undo"),
  doctorOrphans: () => call<OrphanFolder[]>("doctor_orphans"),
  doctorCleanOrphans: (folders: string[]) => call<string>("doctor_clean_orphans", { folders }),
  modsAnswer: (modId: string, key: string, value: string) =>
    call<BatchReport>("mods_answer", { modId, key, value }),
  modsChooseConflict: (modId: string, kind: string, value: string, choice: string) =>
    call<BatchReport>("mods_choose_conflict", { modId, kind, value, choice }),
  modsMapFile: (modId: string, rel: string, target: string) =>
    call<BatchReport>("mods_map_file", { modId, rel, target }),
  limitsSetting: () => call<LimitsSetting>("limits_setting"),
  limitsSetManaged: (managed: boolean) => call<LimitsSetting>("limits_set_managed", { managed }),
  modsExportReport: (kind: "json" | "html", content: string) =>
    call<string | null>("mods_export_report", { kind, content }),
  rollbackPreview: () => call<RollbackPreview>("rollback_preview"),
  rollbackLast: () => call<number>("rollback_last"),
  rollbackAll: (includeDeps: boolean) =>
    call<{ mods: number; disabled: number; gameconfig: boolean; deps: number; folders: number }>(
      "rollback_all",
      { includeDeps },
    ),
  modsPickFiles: () => call<string[]>("mods_pick_files"),
  packPreview: () => call<PackEntry[]>("pack_preview"),
  packSetLink: (id: string, link: string | null) =>
    call<string | null>("pack_set_link", { id, link }),
  packExport: (name: string, ids: string[]) => call<string | null>("pack_export", { name, ids }),
  packOpen: (path: string) => call<PackView>("pack_open", { path }),
  packPick: () => call<string | null>("pack_pick"),
  packOpenLink: (url: string) => call<null>("pack_open_link", { url }),
  packReveal: (path: string) => call<null>("pack_reveal", { path }),
  packsList: () => call<ListedPack[]>("packs_list"),
  packsForget: (path: string) => call<null>("packs_forget", { path }),
  modsPickFolder: () => call<string[]>("mods_pick_folder"),
  /** A newer GTAForge, or null (also offline and while switched off). */
  appUpdateSettings: () => call<AppUpdateSettings>("app_update_settings"),
  appUpdateSetAuto: (on: boolean) => call<AppUpdateSettings>("app_update_set_auto", { on }),
  appUpdateCheck: (byUser: boolean) => call<AppUpdateAnswer>("app_update_check", { byUser }),
  appUpdateDownload: (version: string, language: string) =>
    call<null>("app_update_download", { version, language }),
  appUpdateInstall: (version: string) => call<null>("app_update_install", { version }),
  dismissDepsPrompt: () => call<null>("dismiss_deps_prompt"),
  backupInfo: (which: FolderWhich = "backups") => call<BackupInfo>("backup_info", { which }),
  backupPickFolder: (title: string, which: FolderWhich = "backups") =>
    call<BackupMovePlan | null>("backup_pick_folder", { title, which }),
  backupPlanMove: (folder: string, which: FolderWhich = "backups") =>
    call<BackupMovePlan>("backup_plan_move", { folder, which }),
  backupMove: (folder: string, which: FolderWhich = "backups") =>
    call<BackupInfo>("backup_move", { folder, which }),
  backupCleanupPlan: () => call<BackupCleanup>("backup_cleanup_plan"),
  backupCleanupRun: (files: number, bytes: number) =>
    call<BackupCleanup>("backup_cleanup_run", { files, bytes }),
  onBackupProgress: (handler: (p: BackupProgress) => void): Promise<UnlistenFn> =>
    inTauri()
      ? listen<BackupProgress>("backups://progress", (ev) => {
          handler(ev.payload);
        })
      : Promise.resolve(() => undefined),
  /** Folders and files read so far by a disk usage scan. */
  onDiskUsageProgress: (handler: (done: number) => void): Promise<UnlistenFn> =>
    inTauri()
      ? listen<number>("disk-usage://progress", (ev) => {
          handler(ev.payload);
        })
      : Promise.resolve(() => undefined),
  onModsProgress: (handler: (p: ItemProgress) => void): Promise<UnlistenFn> =>
    inTauri()
      ? listen<ItemProgress>("mods://progress", (ev) => {
          handler(ev.payload);
        })
      : Promise.resolve(() => undefined),
  onInstallProgress: (handler: (p: InstallProgress) => void): Promise<UnlistenFn> =>
    inTauri()
      ? listen<InstallProgress>("mods://install-progress", (ev) => {
          handler(ev.payload);
        })
      : Promise.resolve(() => undefined),
  onRemoveProgress: (handler: (p: RemoveProgress) => void): Promise<UnlistenFn> =>
    inTauri()
      ? listen<RemoveProgress>("mods://remove-progress", (ev) => {
          handler(ev.payload);
        })
      : Promise.resolve(() => undefined),
  onDownloadProgress: (handler: (p: DownloadProgress) => void): Promise<UnlistenFn> =>
    inTauri()
      ? listen<DownloadProgress>("deps://progress", (ev) => {
          handler(ev.payload);
        })
      : Promise.resolve(() => undefined),
};

/** An installed add-on car and its engine sound (A115). */
export interface CarSound {
  modId: string;
  modName: string;
  partIndex: number;
  model: string;
  /** The sound the car uses now (`audioNameHash`). */
  sound: string;
  /** The car's own sound, as its mod ships it. */
  original: string;
  /** In one of GTAForge's merged packs: its sound can be changed. */
  changeable: boolean;
  /** Its sound comes from a sound mod that is no longer installed. */
  soundMissing: boolean;
}

export interface InstalledSound {
  name: string;
  modId: string;
  modName: string;
}

export interface CarSoundsView {
  cars: CarSound[];
  sounds: InstalledSound[];
  /** The game's own sounds (base-game road car model names) by class. */
  baseSounds?: { name: string; models: string[] }[];
  /** The last sound change, only if undoing it would still change a car. */
  lastBatch: SoundUndo | null;
}

/** What "undo" would do: each car's sound now and the one it gets back. */
export interface SoundUndo {
  tx: string;
  cars: { model: string; now: string; back: string }[];
}

/** One car's new sound; `null` puts its own sound back. */
export interface SoundAssignment {
  modId: string;
  partIndex: number;
  model: string;
  sound: string | null;
}

/** "Eski yedekleri temizle": what goes (or went) and what stays. */
export interface BackupCleanup {
  files: number;
  bytes: number;
  keptFiles: number;
  keptBytes: number;
}

export const QK = {
  limitsSetting: ["limits-setting"] as const,
  appUpdate: ["app-update"] as const,
  systemInfo: ["systemInfo"] as const,
  games: ["games"] as const,
  doctor: ["doctor"] as const,
  launchCheck: ["launch-check"] as const,
  reshadeAuto: ["reshade-auto"] as const,
  deps: ["deps"] as const,
  firstRun: ["firstRun"] as const,
  installed: ["installed"] as const,
  /** Under `installed`: refreshed with the Garage list. */
  installedChecks: ["installed", "checks"] as const,
  /** Under `installed`: refreshed with the Garage list (M5a). */
  replaced: ["installed", "replaced"] as const,
  /** Under `installed`: an OIV mod's file groups (M4.5b). */
  fileGroups: (id: string) => ["installed", "file-groups", id] as const,
  sounds: ["installed", "sounds"] as const,
  /** Under `installed`: its counts change with the Garage. */
  packs: ["installed", "packs"] as const,
  backups: ["backups"] as const,
  store: ["store"] as const,
  diskUsage: ["disk-usage"] as const,
};

export const SYSTEM_INFO_KEY = QK.systemInfo;
