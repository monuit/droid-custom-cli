export interface RunSummary {
  id: string;
  created_at: string;
  status: string;
  command: string;
}

export interface StepViewModel {
  id: string;
  idx: number;
  name: string;
  status: string;
  started_at?: string | null;
  finished_at?: string | null;
  stdout_ref?: string | null;
  stderr_ref?: string | null;
}

export interface ApprovalRecord {
  id: string;
  gate: string;
  decision: string;
  decided_by: string | null;
  decided_at: string | null;
  reason: string | null;
  metadata: Record<string, unknown> | null;
  step_id: string | null;
}

export interface DiffSummary {
  additions: number;
  deletions: number;
  lines_changed: number;
}

export interface DiffArtifactView {
  path: string;
  summary: DiffSummary | null;
  patch: string | null;
  step_id: string | null;
}

export interface FileChangeView {
  path: string;
  kind: string;
  hash_before: string | null;
  hash_after: string | null;
  source: string;
  step_id: string | null;
}

export interface RunEvent {
  id: string;
  step_id: string | null;
  level: string;
  ts: string;
  message_json: unknown;
}

export interface RunDetails {
  summary: RunSummary;
  steps: StepViewModel[];
  approvals: ApprovalRecord[];
  diffs: DiffArtifactView[];
  file_changes: FileChangeView[];
  events: RunEvent[];
}

export interface LogSlice {
  content: string;
  next_offset: number;
  file_size: number;
}

export interface GuardSessionRequest {
  command_line: string;
  agent_mode?: string;
  auto_approve?: boolean;
  operator?: string;
  approval_note?: string;
}

export interface GuardSessionStart {
  session_id: string;
}

export interface GuardExecSummary {
  run_id: string;
  status: string;
  exit_code: number;
  stdout: string;
  stderr: string;
}

export type GuardSessionEventPayload =
  | { type: "stdout"; chunk: string }
  | { type: "stderr"; chunk: string }
  | {
      type: "completed";
      success: boolean;
      exit_code: number | null;
      summary?: GuardExecSummary | null;
    }
  | { type: "error"; message: string };

export interface GuardSessionEvent {
  session_id: string;
  event: GuardSessionEventPayload;
}
