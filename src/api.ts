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
}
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
