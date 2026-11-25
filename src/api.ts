import { invoke } from "@tauri-apps/api/core";

export interface DbInfo {
  path: string;
  schemaVersion: number;
}

export const getSettings = () => invoke<Record<string, string>>("get_settings");
export const setSetting = (key: string, value: string) => invoke<void>("set_setting", { key, value });
export const getDbInfo = () => invoke<DbInfo>("get_db_info");

export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Unknown error";
}
