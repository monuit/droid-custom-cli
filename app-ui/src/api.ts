import { invoke } from "@tauri-apps/api/tauri";
import type { RunSummary } from "./types";

export async function listRuns(): Promise<RunSummary[]> {
  return invoke<RunSummary[]>("list_runs");
}
