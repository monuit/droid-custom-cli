import { invoke } from "@tauri-apps/api/tauri";
import type {
  GuardSessionRequest,
  GuardSessionStart,
  LogSlice,
  RunDetails,
  RunSummary,
} from "./types";

export async function listRuns(): Promise<RunSummary[]> {
  return invoke<RunSummary[]>("list_runs");
}

export async function getRunDetails(runId: string): Promise<RunDetails> {
  return invoke<RunDetails>("run_details", { run_id: runId });
}

export async function readLogSlice(
  path: string,
  offset = 0
): Promise<LogSlice> {
  return invoke<LogSlice>("read_log_slice", { path, offset });
}

export async function startGuardSession(
  payload: GuardSessionRequest
): Promise<GuardSessionStart> {
  return invoke<GuardSessionStart>("start_guard_session", payload);
}

export async function sendGuardInput(
  sessionId: string,
  line: string
): Promise<void> {
  await invoke("send_guard_input", { session_id: sessionId, line });
}

export async function terminateGuardSession(sessionId: string): Promise<void> {
  await invoke("terminate_guard_session", { session_id: sessionId });
}
