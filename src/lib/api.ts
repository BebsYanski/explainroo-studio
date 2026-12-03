import { invoke } from "@tauri-apps/api/core";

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
}
export interface Dashboard {
  counts: ProjectCounts;
  recentlyOpened: Project[];
  recentlyAdded: Project[];
  scanRootCount: number;
  explainroo: ExplainrooStatus;
  production: { tracked: boolean; runsRecorded: number };
}
export const getDashboard = () => invoke<Dashboard>("get_dashboard");
export const markProjectOpened = (id: number) => invoke<void>("mark_project_opened", { id });
