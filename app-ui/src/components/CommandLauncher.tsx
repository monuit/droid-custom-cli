import { FormEvent, useCallback, useEffect, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  sendGuardInput,
  startGuardSession,
  terminateGuardSession,
} from "../api";
import type {
  GuardExecSummary,
  GuardSessionEvent,
  GuardSessionEventPayload,
  GuardSessionRequest,
} from "../types";

interface Props {
  onRunComplete: (summary: GuardExecSummary | null) => void;
}

type LogEntry = {
  id: number;
  type: "stdout" | "stderr" | "system";
  text: string;
};

const agentModeOptions = [
  { value: "assist", label: "Assist" },
  { value: "auto", label: "Auto" },
  { value: "off", label: "Off" },
];

const CommandLauncher = ({ onRunComplete }: Props) => {
  const [commandLine, setCommandLine] = useState("--version");
  const [agentMode, setAgentMode] = useState("assist");
  const autoApprove = true;
  const [operator, setOperator] = useState("desktop-ui");
  const [approvalNote, setApprovalNote] = useState(
    "Auto-approved from Desktop UI"
  );
  const [isLaunching, setIsLaunching] = useState(false);
  const [sessionId, setSessionId] = useState<string | null>(null);
  const sessionIdRef = useRef<string | null>(null);
  const [isRunning, setIsRunning] = useState(false);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const [sessionError, setSessionError] = useState<string | null>(null);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const logCounter = useRef(0);
  const unlistenRef = useRef<UnlistenFn | null>(null);
  const [lastSummary, setLastSummary] = useState<GuardExecSummary | null>(null);
  const [inputLine, setInputLine] = useState("");
  const logContainerRef = useRef<HTMLDivElement | null>(null);

  const cleanupListener = useCallback(() => {
    if (unlistenRef.current) {
      unlistenRef.current();
      unlistenRef.current = null;
    }
  }, []);

  const resetSessionState = useCallback(() => {
    setLogs([]);
    logCounter.current = 0;
    setSessionError(null);
  }, []);

  const appendLog = useCallback((type: LogEntry["type"], text: string) => {
    const id = logCounter.current++;
    setLogs((prev) => [...prev, { id, type, text }]);
  }, []);

  const handleSessionEvent = useCallback(
    (payload: GuardSessionEventPayload) => {
      switch (payload.type) {
        case "stdout":
          appendLog("stdout", payload.chunk);
          break;
        case "stderr":
          appendLog("stderr", payload.chunk);
          break;
        case "error":
          appendLog("system", `[error] ${payload.message}`);
          setSessionError(payload.message);
          break;
        case "completed":
          cleanupListener();
          setIsRunning(false);
          setSessionId(null);
          sessionIdRef.current = null;
          if (payload.summary) {
            setLastSummary(payload.summary);
            appendLog(
              "system",
              `Run ${payload.summary.run_id} finished with status ${payload.summary.status}`
            );
            onRunComplete(payload.summary);
          } else {
            appendLog(
              "system",
              `Guard session ended (exit code ${
                payload.exit_code ?? "unknown"
              }).`
            );
            onRunComplete(null);
          }
          break;
        default:
          break;
      }
    },
    [appendLog, cleanupListener, onRunComplete]
  );

  useEffect(() => {
    return () => {
      cleanupListener();
      const active = sessionIdRef.current;
      if (active) {
        void terminateGuardSession(active).catch(() => {});
      }
    };
  }, [cleanupListener]);

  useEffect(() => {
    const container = logContainerRef.current;
    if (container) {
      container.scrollTop = container.scrollHeight;
    }
  }, [logs]);

  const registerListener = useCallback(async () => {
    cleanupListener();
    const unlisten = await listen<GuardSessionEvent>(
      "guard://session-event",
      (event) => {
        const payload = event.payload;
        if (!payload) {
          return;
        }
        if (payload.session_id !== sessionIdRef.current) {
          return;
        }
        handleSessionEvent(payload.event);
      }
    );
    unlistenRef.current = unlisten;
  }, [cleanupListener, handleSessionEvent]);

  const handleSubmit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (isLaunching || isRunning) {
      return;
    }

    setIsLaunching(true);
    setLaunchError(null);
    resetSessionState();

    const payload: GuardSessionRequest = {
      command_line: commandLine,
      agent_mode: agentMode,
      auto_approve: autoApprove,
    };

    const trimmedOperator = operator.trim();
    if (trimmedOperator.length > 0) {
      payload.operator = trimmedOperator;
    }

    const trimmedNote = approvalNote.trim();
    if (trimmedNote.length > 0) {
      payload.approval_note = trimmedNote;
    }

    try {
      const { session_id } = await startGuardSession(payload);
      setSessionId(session_id);
      sessionIdRef.current = session_id;
      setIsRunning(true);
      appendLog("system", `Session ${session_id} started.`);
      await registerListener();
    } catch (err) {
      console.error(err);
      const message =
        err instanceof Error
          ? err.message
          : "Failed to start guard session";
      setLaunchError(message);
      appendLog("system", `[error] ${message}`);
    } finally {
      setIsLaunching(false);
    }
  };

  const handleSendInput = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!sessionIdRef.current || inputLine.trim().length === 0) {
      return;
    }
    const line = inputLine;
    setInputLine("");
    appendLog("system", `→ ${line}`);
    try {
      await sendGuardInput(sessionIdRef.current, line);
    } catch (err) {
      console.error(err);
      const message =
        err instanceof Error
          ? err.message
          : "Failed to send input to guard";
      setSessionError(message);
      appendLog("system", `[error] ${message}`);
    }
  };

  const handleTerminate = async () => {
    if (!sessionIdRef.current) {
      return;
    }
    try {
      await terminateGuardSession(sessionIdRef.current);
      appendLog("system", "Termination requested…");
    } catch (err) {
      console.error(err);
      const message =
        err instanceof Error
          ? err.message
          : "Failed to terminate guard session";
      setSessionError(message);
      appendLog("system", `[error] ${message}`);
    }
  };

  return (
    <section className="bg-slate-900/70 border border-slate-800 rounded-lg p-4 space-y-4">
      <header className="flex items-center justify-between">
        <div>
          <h2 className="text-sm font-semibold uppercase tracking-wide text-slate-400">
            Launch Droid Run
          </h2>
          <p className="text-xs text-slate-500">
            Commands stream through the guard with live approvals and policy checks.
          </p>
        </div>
      </header>
      <form className="space-y-4" onSubmit={handleSubmit}>
        <div className="flex flex-col gap-2">
          <label className="text-xs font-semibold uppercase text-slate-500">
            Droid command arguments
          </label>
          <input
            type="text"
            className="bg-slate-950/80 border border-slate-800 rounded px-3 py-2 text-sm text-slate-100 focus:outline-none focus:ring-2 focus:ring-emerald-500/60"
            placeholder="e.g. project deploy --env staging"
            value={commandLine}
            onChange={(event) => setCommandLine(event.target.value)}
            disabled={isLaunching || isRunning}
            required
          />
          <p className="text-[11px] text-slate-500">
            Arguments are passed directly to <code>droid</code>; guard options are applied
            automatically.
          </p>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
          <label className="flex flex-col gap-1 text-xs font-semibold uppercase text-slate-500">
            Agent mode
            <select
              className="bg-slate-950/80 border border-slate-800 rounded px-3 py-2 text-sm text-slate-100 focus:outline-none focus:ring-2 focus:ring-emerald-500/60"
              value={agentMode}
              onChange={(event) => setAgentMode(event.target.value)}
              disabled={isLaunching || isRunning}
            >
              {agentModeOptions.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
          </label>
          <div className="flex flex-col gap-1 text-xs font-semibold uppercase text-slate-500">
            Policy gates
            <div className="text-[11px] text-slate-400 bg-slate-950/70 border border-slate-800 rounded px-3 py-2">
              Desktop runs auto-approve policy prompts. Adjust the note below to annotate the
              decision.
            </div>
          </div>
          <div className="flex flex-col gap-1 text-xs font-semibold uppercase text-slate-500">
            Operator
            <input
              type="text"
              className="bg-slate-950/80 border border-slate-800 rounded px-3 py-2 text-sm text-slate-100 focus:outline-none focus:ring-2 focus:ring-emerald-500/60"
              value={operator}
              onChange={(event) => setOperator(event.target.value)}
              disabled={isLaunching || isRunning}
            />
          </div>
        </div>

        <div className="flex flex-col gap-1 text-xs font-semibold uppercase text-slate-500">
          Approval note
          <input
            type="text"
            className="bg-slate-950/80 border border-slate-800 rounded px-3 py-2 text-sm text-slate-100 focus:outline-none focus:ring-2 focus:ring-emerald-500/60"
            value={approvalNote}
            onChange={(event) => setApprovalNote(event.target.value)}
            disabled={isLaunching || isRunning}
            placeholder="Auto-approved from Desktop UI"
          />
        </div>

        <div className="flex flex-wrap items-center gap-3">
          <button
            type="submit"
            className="bg-emerald-600 hover:bg-emerald-500 text-sm font-semibold text-white px-4 py-2 rounded disabled:opacity-60 disabled:cursor-not-allowed"
            disabled={isLaunching || isRunning}
          >
            {isLaunching ? "Launching..." : "Run Droid"}
          </button>
          {isRunning && (
            <button
              type="button"
              className="bg-rose-500 hover:bg-rose-400 text-sm font-semibold text-white px-4 py-2 rounded disabled:opacity-60 disabled:cursor-not-allowed"
              onClick={handleTerminate}
            >
              Stop Run
            </button>
          )}
          {launchError && <span className="text-sm text-rose-400">{launchError}</span>}
          {sessionError && !launchError && (
            <span className="text-sm text-amber-300">{sessionError}</span>
          )}
        </div>
      </form>

      <div className="space-y-2">
        <div className="flex items-center justify-between text-xs text-slate-500">
          <span>
            {isRunning
              ? "Guard session running…"
              : sessionId
              ? "Waiting for session events…"
              : "No active guard session"}
          </span>
          {sessionId && (
            <span className="font-mono text-slate-400">{sessionId}</span>
          )}
        </div>
        <div
          ref={logContainerRef}
          className="h-52 bg-slate-950/70 border border-slate-800 rounded p-3 overflow-y-auto font-mono text-[12px] leading-relaxed whitespace-pre-wrap break-words"
        >
          {logs.length === 0 ? (
            <span className="text-slate-500">
              Output will stream here once the guard session starts…
            </span>
          ) : (
            logs.map((entry) => {
              let color = "text-slate-200";
              if (entry.type === "stderr") {
                color = "text-rose-300";
              } else if (entry.type === "system") {
                color = "text-sky-300";
              }
              return (
                <div key={entry.id} className={color}>
                  {entry.text}
                </div>
              );
            })
          )}
        </div>
        {isRunning && (
          <form className="flex items-center gap-2" onSubmit={handleSendInput}>
            <input
              type="text"
              className="flex-1 bg-slate-950/80 border border-slate-800 rounded px-3 py-2 text-sm text-slate-100 focus:outline-none focus:ring-2 focus:ring-emerald-500/60"
              placeholder="Type a response for Droid (e.g. yes/no, command inputs)"
              value={inputLine}
              onChange={(event) => setInputLine(event.target.value)}
            />
            <button
              type="submit"
              className="bg-emerald-600 hover:bg-emerald-500 text-sm font-semibold text-white px-4 py-2 rounded disabled:opacity-60 disabled:cursor-not-allowed"
              disabled={inputLine.trim().length === 0}
            >
              Send
            </button>
          </form>
        )}
      </div>

      {lastSummary && (
        <div className="border border-emerald-500/40 bg-emerald-500/5 rounded px-3 py-3 text-sm text-emerald-200">
          <p className="font-semibold">
            Run {lastSummary.run_id} finished with status {lastSummary.status}
          </p>
          <p className="text-[11px] text-emerald-100/80">
            Exit code: {lastSummary.exit_code}
          </p>
          <p className="text-[11px] text-emerald-100/80">
            Stdout bytes: {lastSummary.stdout.length} • Stderr bytes: {lastSummary.stderr.length}
          </p>
        </div>
      )}
    </section>
  );
};

export default CommandLauncher;
