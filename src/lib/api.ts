import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface DbInfo {
  path: string;
  schemaVersion: number;
}
export interface ScanRoot {
  id: number;
  path: string;
  addedAt: string;
}
export interface Project {
  id: number;
  path: string;
  displayName: string;
  videoTitle: string | null;
  description: string | null;
  archived: boolean;
  missing: boolean;
  isTemplate: boolean;
  addedAt: string;
  lastOpenedAt: string | null;
  /** Derived in Rust from Studio's runs; separate from the lifecycle (archived flag). */
  production: ProductionStatus;
}
export type ProductionStatus =
  | "notStarted"
  | "inProgress"
  | "running"
  | "completed"
  | "failed"
  | "cancelled"
  | "reviewRequired";
export interface Candidate {
  path: string;
  rootPath: string;
  relativePath: string;
  depth: number;
  folderName: string;
  title: string | null;
  isTemplate: boolean;
  error: string | null;
  registered: boolean;
}
export interface SkippedItem {
  path: string;
  reason: string;
}
export interface ScanSummary {
  rootsScanned: number;
  dirsVisited: number;
  symlinksSkipped: number;
  depthLimited: number;
  unreadable: SkippedItem[];
  truncated: string | null;
}
export interface ScanResult {
  candidates: Candidate[];
  summary: ScanSummary;
}
export type ImportStatus = "imported" | "alreadyRegistered" | "rejected";
export interface ImportOutcome {
  path: string;
  status: ImportStatus;
  message: string | null;
}

export const getSettings = () => invoke<Record<string, string>>("get_settings");
export const setSetting = (key: string, value: string) => invoke<void>("set_setting", { key, value });
export const getDbInfo = () => invoke<DbInfo>("get_db_info");

export const listScanRoots = () => invoke<ScanRoot[]>("list_scan_roots");
export const addScanRoot = () => invoke<ScanRoot | null>("add_scan_root");
export const removeScanRoot = (id: number) => invoke<boolean>("remove_scan_root", { id });
export const scanRoots = () => invoke<ScanResult>("scan_roots");
export const importProjects = (paths: string[]) => invoke<ImportOutcome[]>("import_projects", { paths });
export const addSingleProject = () => invoke<ImportOutcome | null>("add_single_project");
export const listProjects = () => invoke<Project[]>("list_projects");

export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Unknown error";
}

// ---- M3.2: project detail ----
export interface FileCheck {
  name: string;
  expected: "file" | "folder";
  present: boolean;
}
export type PaidVoice = "no" | "yes" | "unknown";
export interface VideoSummary {
  title: string | null;
  size: string | null;
  language: string | null;
  voice: string | null;
  theme: string | null;
  paidVoice: PaidVoice;
}
export interface DetailInfo {
  available: boolean;
  files: FileCheck[];
  video: VideoSummary | null;
  videoError: string | null;
}
export interface ProjectDetail {
  project: Project;
  detail: DetailInfo;
}

export const getProjectDetail = (id: number) => invoke<ProjectDetail>("get_project_detail", { id });
export const renameProject = (id: number, name: string) => invoke<Project>("rename_project", { id, name });
export const setProjectArchived = (id: number, archived: boolean) =>
  invoke<Project>("set_project_archived", { id, archived });
export const setProjectDescription = (id: number, text: string) =>
  invoke<Project>("set_project_description", { id, text });
export const openProjectFolder = (id: number) => invoke<void>("open_project_folder", { id });

// ---- M3.4: dashboard ----
export interface ProjectCounts {
  total: number;
  active: number;
  archived: number;
  missing: number;
  templates: number;
}
export type ExplainrooState = "notConfigured" | "folderMissing" | "notExplainroo" | "found";
export interface ExplainrooStatus {
  path: string | null;
  state: ExplainrooState;
  version: string | null;
  detail: string | null;
  nodeRequirement: string | null;
}
export interface Dashboard {
  counts: ProjectCounts;
  recentlyOpened: Project[];
  recentlyAdded: Project[];
  scanRootCount: number;
  explainroo: ExplainrooStatus;
  dependencies: DependencyBrief[];
  production: { tracked: boolean; runsRecorded: number; byStatus: Partial<Record<ProductionStatus, number>> };
}
export const getDashboard = () => invoke<Dashboard>("get_dashboard");
export const markProjectOpened = (id: number) => invoke<void>("mark_project_opened", { id });

// ---- M4.1: process runs ----
export type RunStatus = "running" | "succeeded" | "failed" | "findings" | "cancelled" | "interrupted" | "unverified";
export type OutputStream = "stdout" | "stderr" | "studio";
export interface OutputLine {
  seq: number;
  stream: OutputStream;
  text: string;
}
export interface RunRecord {
  id: number;
  projectId: number;
  mode: string;
  stage: string;
  argv: string[];
  status: RunStatus;
  exitCode: number | null;
  startedAt: string;
  finishedAt: string | null;
  durationMs: number | null;
  logTruncated: boolean;
  summary: string | null;
  explainrooVersion: string | null;
  result: RunResult | null;
  cancelRequested: boolean;
}
export interface VerificationCheck {
  name: string;
  passed: boolean;
  detail: string;
}
export interface Finding {
  level: string;
  scene: string | null;
  t: number | null;
  message: string;
}
export interface RunResult {
  checks?: VerificationCheck[];
  findings?: Finding[];
  facts?: Record<string, unknown> | null;
}
export interface RunOutput {
  run: RunRecord;
  lines: OutputLine[];
  firstSeq: number;
  truncated: boolean;
  active: boolean;
}
export interface TaskInfo {
  id: string;
  label: string;
  description: string;
}
export interface RunOutputEvent {
  runId: number;
  lines: OutputLine[];
}

export const listRunnerTasks = () => invoke<TaskInfo[]>("list_runner_tasks");
export const startRun = (projectId: number, task: string) => invoke<RunRecord>("start_run", { projectId, task });
export const cancelRun = (runId: number) => invoke<RunRecord>("cancel_run", { runId });
export const listRuns = (projectId: number, limit = 10) => invoke<RunRecord[]>("list_runs", { projectId, limit });
export const getActiveRuns = () => invoke<RunRecord[]>("get_active_runs");
export const getRunOutput = (runId: number) => invoke<RunOutput>("get_run_output", { runId });

/** Subscribes to run output batches from Rust. Returns an unsubscribe function. */
export function onRunOutput(cb: (e: RunOutputEvent) => void): () => void {
  return subscribe<RunOutputEvent>("run-output", cb);
}
/** Subscribes to run state changes (started, cancel requested, finished). */
export function onRunState(cb: (r: RunRecord) => void): () => void {
  return subscribe<RunRecord>("run-state", cb);
}

function subscribe<T>(event: string, cb: (payload: T) => void): () => void {
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  listen<T>(event, (e) => cb(e.payload))
    .then((u) => {
      if (cancelled) u();
      else unlisten = u;
    })
    .catch(() => {
      // Not running inside Tauri (e.g. a plain browser): no live events.
    });
  return () => {
    cancelled = true;
    unlisten?.();
  };
}

// ---- M4.2: environment and diagnostics ----
export type ToolState = "ready" | "warning" | "missing";
export type ToolSource = "configured" | "detected" | "notFound";
export interface ToolCandidate {
  path: string;
  version: string | null;
  label: string;
  meetsRequirement: boolean;
}
export interface ToolStatus {
  id: "node" | "ffmpeg" | "ffprobe" | "chrome" | "vscode";
  label: string;
  purpose: string;
  required: boolean;
  state: ToolState;
  source: ToolSource;
  path: string | null;
  version: string | null;
  detail: string;
  remedy: string | null;
  candidates: ToolCandidate[];
}
export interface ExplainrooInfo extends ExplainrooStatus {
  testedVersion: string;
  versionMatches: boolean | null;
  suggestion: string | null;
  remedy: string | null;
}
export interface EnvironmentReport {
  explainroo: ExplainrooInfo;
  tools: ToolStatus[];
  platform: string;
  durationMs: number;
  readyToRun: boolean;
}
export interface DoctorCheck {
  name: string;
  state: string | null;
  ok: boolean;
  detail: string | null;
  info: boolean;
}
export interface DoctorReport {
  ok: boolean;
  exitCode: number | null;
  checks: DoctorCheck[];
  command: string[];
  durationMs: number;
  error: string | null;
}
export interface DependencyBrief {
  id: string;
  label: string;
  state: ToolState;
  required: boolean;
}

/** Tools whose path the user can choose (VS Code is detection-only). */
export const CONFIGURABLE_TOOLS = ["node", "ffmpeg", "ffprobe", "chrome"] as const;

export const getEnvironment = (refresh = false) => invoke<EnvironmentReport>("get_environment", { refresh });
export const setToolPath = (tool: string, path: string | null) => invoke<EnvironmentReport>("set_tool_path", { tool, path });
export const chooseToolPath = (tool: string) => invoke<EnvironmentReport | null>("choose_tool_path", { tool });
export const setExplainrooFolder = (path: string) => invoke<EnvironmentReport>("set_explainroo_folder", { path });
export const chooseExplainrooFolder = () => invoke<EnvironmentReport | null>("choose_explainroo_folder");
export const runExplainrooDoctor = () => invoke<DoctorReport>("run_explainroo_doctor");
export const openProjectInEditor = (id: number) => invoke<void>("open_project_in_editor", { id });

// ---- M4.3: stages, preflight, cost gate ----
export interface StageOption {
  id: string;
  flag: string;
  label: string;
  confirm: string | null;
}
export interface StageRow {
  id: string;
  label: string;
  description: string;
  args: string[];
  json: boolean;
  order: number;
  inBatches: boolean;
  mayBuySpeech: boolean;
  needs: string[];
  outputs: string[];
  verify: string;
  options: StageOption[];
  runnable: boolean;
  latestRun: RunRecord | null;
}
export interface StagesView {
  explainrooVersion: string;
  stages: StageRow[];
}
export type PreflightAction = "diagnostics" | "acknowledgeVersion" | "settings" | "providers";
export interface PreflightItem {
  code: string;
  message: string;
  action: PreflightAction | null;
}
export interface CostAssessment {
  voice: "free" | "paid" | "unknown";
  providers: string[];
  maySpend: boolean;
  explanation: string;
}
export interface PreflightReport {
  stage: string;
  ready: boolean;
  blockers: PreflightItem[];
  warnings: PreflightItem[];
  confirmations: PreflightItem[];
  cost: CostAssessment;
  command: string[];
}

export const listStages = (projectId: number) => invoke<StagesView>("list_stages", { projectId });
export const preflightStage = (projectId: number, stage: string, options: string[] = []) =>
  invoke<PreflightReport>("preflight_stage", { projectId, stage, options });
export const startStage = (projectId: number, stage: string, options: string[], confirmed: string[]) =>
  invoke<RunRecord>("start_stage", { projectId, stage, options, confirmed });
export const acknowledgeExplainrooVersion = () => invoke<string>("acknowledge_explainroo_version");

// ---- M4.4: console ----
export const saveRunLog = (runId: number) => invoke<string | null>("save_run_log", { runId });

// ---- M4.5: new project via explainroo init ----
export interface CatalogChoice {
  id: string;
  label: string;
  description: string;
}
export interface VoiceChoice {
  id: string;
  description: string;
  language: string;
  isDefault: boolean;
}
export interface CreateCatalog {
  themes: CatalogChoice[];
  sizes: CatalogChoice[];
  languages: CatalogChoice[];
  voices: VoiceChoice[];
}
export interface NewProjectRequest {
  parent: string;
  folder: string;
  title: string;
  theme: string;
  size: string;
  language: string;
  voice: string;
}
export const getCreateCatalog = () => invoke<CreateCatalog>("get_create_catalog");
export const pickLocation = () => invoke<string | null>("pick_location");
export const createProject = (r: NewProjectRequest) => invoke<Project>("create_project", { ...r });

// ---- M5.1: spend from explainroo history ----
export interface Spend {
  usd: number;
  attempts: number;
  unknownPrice: number;
  mayHaveCostUsd: number;
  openJobs: number;
  versions: number;
  /** Characters bought per provider, as [provider, count]. */
  characters: [string, number][];
}
export const getProjectSpend = (projectId: number) => invoke<Spend>("get_project_spend", { projectId });

// ---- M5.3: stage output images ----
export interface OutputImage {
  relPath: string;
  label: string;
  exists: boolean;
  sizeBytes: number | null;
  modified: number | null;
}
export const listStageImages = (projectId: number, stage: string) => invoke<OutputImage[]>("list_stage_images", { projectId, stage });
export const readOutputImage = (projectId: number, relPath: string) => invoke<string>("read_output_image", { projectId, relPath });
export const openOutputImage = (projectId: number, relPath: string) => invoke<void>("open_output_image", { projectId, relPath });

// ---- M5.4: rendered video ----
export interface MediaInfo {
  durationSeconds: number;
  width: number | null;
  height: number | null;
  videoCodec: string | null;
  audioCodec: string | null;
}
export interface VideoPreview {
  path: string;
  /** Loopback URL served by Studio's media server for this file only. */
  url: string;
  relPath: string;
  sizeBytes: number;
  media: MediaInfo | null;
  mediaError: string | null;
}
export const videoPreview = (projectId: number, draft: boolean) => invoke<VideoPreview | null>("video_preview", { projectId, draft });
export const openVideo = (projectId: number, draft: boolean) => invoke<void>("open_video", { projectId, draft });

// ---- M5.5: automatic runs ----
export interface BatchStep {
  stage: string;
  options: string[];
}
export interface BatchPreflight {
  ready: boolean;
  steps: BatchStep[];
  blockers: PreflightItem[];
  warnings: PreflightItem[];
  confirmations: PreflightItem[];
}
export type BatchStatus = "running" | "paused" | "halted" | "completed" | "cancelled";
export interface BatchView {
  id: string;
  projectId: number;
  status: BatchStatus;
  reason: string | null;
  position: number;
  steps: (BatchStep & { run: RunRecord | null })[];
  startedAt: string;
  /** Null while the batch is running or waiting for a decision. */
  finishedAt: string | null;
}
export type BatchDecision = "continue" | "retry" | "stop";
export const preflightBatch = (projectId: number, steps: BatchStep[]) => invoke<BatchPreflight>("preflight_batch", { projectId, steps });
export const startBatch = (projectId: number, steps: BatchStep[], confirmed: string[]) =>
  invoke<BatchView>("start_batch", { projectId, steps, confirmed });
export const getBatch = (projectId: number) => invoke<BatchView | null>("get_batch", { projectId });
export const decideBatch = (batchId: string, decision: BatchDecision) => invoke<void>("decide_batch", { batchId, decision });
export const cancelBatch = (batchId: string) => invoke<void>("cancel_batch", { batchId });
export function onBatchState(cb: (b: BatchView) => void): () => void {
  return subscribe<BatchView>("batch-state", cb);
}

// ---- Phase D: project files ----
export interface FileStamp {
  sha256: string;
  size: number;
  modifiedMs: number;
}
export interface FileEntry {
  relPath: string;
  size: number;
  language: string;
  main: boolean;
}
export interface FileContent {
  relPath: string;
  text: string;
  stamp: FileStamp;
  language: string;
}
export type SaveOutcome = { kind: "saved"; stamp: FileStamp; backupId: number | null } | { kind: "conflict"; current: FileStamp };
export interface BackupEntry {
  id: number;
  relPath: string;
  reason: "save" | "restore";
  createdAt: string;
  size: number | null;
}
export const listProjectFiles = (projectId: number) => invoke<FileEntry[]>("list_project_files", { projectId });
export const readProjectFile = (projectId: number, relPath: string) => invoke<FileContent>("read_project_file", { projectId, relPath });
export const projectFileStamp = (projectId: number, relPath: string) => invoke<FileStamp>("project_file_stamp", { projectId, relPath });
export const saveProjectFile = (projectId: number, relPath: string, text: string, expected: string) =>
  invoke<SaveOutcome>("save_project_file", { projectId, relPath, text, expected });
export const listFileBackups = (projectId: number, relPath: string) => invoke<BackupEntry[]>("list_file_backups", { projectId, relPath });
export const restoreFileBackup = (projectId: number, backupId: number, expected: string) =>
  invoke<SaveOutcome>("restore_file_backup", { projectId, backupId, expected });

// ---- Phase D.2: assets (read-only) ----
export type AssetKind = "image" | "audio" | "video" | "font" | "other";
export interface RefSite {
  file: string;
  line: number;
}
export interface DynamicRef {
  file: string;
  line: number;
  pattern: string;
  scope: string | null;
}
export type AssetUsage =
  | { state: "referenced"; sites: RefSite[]; viaFolder: string | null }
  | { state: "unknown"; builtBy: DynamicRef[] }
  | { state: "noReferenceFound" };
export interface AssetEntry {
  relPath: string;
  kind: AssetKind;
  ext: string;
  size: number;
  modifiedMs: number;
  link: boolean;
  usage: AssetUsage;
}
export interface MissingAsset {
  relPath: string;
  kind: AssetKind;
  sites: RefSite[];
}
export interface AssetListing {
  hasAssetsDir: boolean;
  entries: AssetEntry[];
  missing: MissingAsset[];
  sources: string[];
  dynamic: DynamicRef[];
  truncated: boolean;
  signature: string;
}
export interface AssetDetails {
  relPath: string;
  size: number;
  modifiedMs: number;
  format: string | null;
  width: number | null;
  height: number | null;
  durationSeconds: number | null;
  videoCodec: string | null;
  audioCodec: string | null;
  note: string | null;
}
export const listProjectAssets = (projectId: number) => invoke<AssetListing>("list_project_assets", { projectId });
export const projectAssetsSignature = (projectId: number) => invoke<string>("project_assets_signature", { projectId });
export const assetDetails = (projectId: number, relPath: string) => invoke<AssetDetails>("asset_details", { projectId, relPath });
export const assetThumbnail = (projectId: number, relPath: string) => invoke<string | null>("asset_thumbnail", { projectId, relPath });
export const assetMediaUrl = (projectId: number, relPath: string) => invoke<string>("asset_media_url", { projectId, relPath });
export const openAsset = (projectId: number, relPath: string) => invoke<void>("open_asset", { projectId, relPath });
export const revealAsset = (projectId: number, relPath: string) => invoke<void>("reveal_asset", { projectId, relPath });

// ---------- Provider keys (Phase F.1): names and states only; a key is sent once, never returned ----------
export interface ProviderStep {
  id: string;
  name: string;
  what: string;
}
export interface ProviderUse {
  step: string;
  cost: string | null;
  dataLeaves: string | null;
}
export interface ProviderService {
  id: string;
  name: string;
  about: string | null;
  free: boolean;
  status: string;
  uses: ProviderUse[];
  env: string[];
  login: string | null;
  url: string | null;
  /** Explainroo finds a key of its own (its settings file or source checkout). */
  explainrooHasKey: boolean | null;
  /** Studio can check and keep this key. */
  storable: boolean;
}
export type KeyCheckResult = "ok" | "untested" | "refused";
export interface KeyMeta {
  providerId: string;
  savedAt: string;
  checkedAt: string | null;
  checkResult: KeyCheckResult;
}
export type KeyRow = { env: string; providerId: string } & (
  | { state: "notSet" }
  | { state: "saved"; meta: KeyMeta }
  | { state: "savedNoRecord" }
);
export interface ProvidersView {
  store: { available: boolean; message: string | null };
  catalogue: { steps: ProviderStep[]; services: ProviderService[]; skipped: number } | null;
  catalogueError: string | null;
  keys: KeyRow[];
  keysError: string | null;
}
export interface KeyReply {
  outcome: "saved" | "refused" | "unreachable" | "failed";
  message: string;
  saved: { replaced: boolean; warning: string | null } | null;
}
export const getProviders = () => invoke<ProvidersView>("get_providers");
/** The key goes to Rust once and is never sent back. */
export const saveProviderKey = (providerId: string, key: string, saveUntested: boolean) =>
  invoke<KeyReply>("save_provider_key", { providerId, key, saveUntested });
export const checkProviderKey = (providerId: string) => invoke<KeyReply>("check_provider_key", { providerId });
export const removeProviderKey = (providerId: string) => invoke<void>("remove_provider_key", { providerId });
export const credentialSummary = () => invoke<string[]>("credential_summary");
export interface ProviderVoice {
  name: string;
  id: string;
  labels: string[];
}
export const listProviderVoices = (providerId: string) => invoke<ProviderVoice[]>("list_provider_voices", { providerId });
