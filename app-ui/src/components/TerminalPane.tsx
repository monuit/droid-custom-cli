import { useEffect, useMemo, useState } from "react";
import { readLogSlice } from "../api";
import type { RunDetails, RunSummary } from "../types";

interface Props {
  run: RunSummary | null;
  details: RunDetails | null;
  isLoading: boolean;
  error: string | null;
}

type StreamKind = "stdout" | "stderr";

function stepStatusBadgeClasses(status: string) {
  switch (status.toLowerCase()) {
    case "succeeded":
      return "bg-emerald-500/10 text-emerald-300 border border-emerald-500/30";
    case "failed":
      return "bg-rose-500/10 text-rose-300 border border-rose-500/30";
    case "running":
      return "bg-amber-500/10 text-amber-300 border border-amber-500/30";
    case "pending":
      return "bg-slate-700/40 text-slate-300 border border-slate-600/60";
    case "skipped":
      return "bg-slate-700/30 text-slate-400 border border-slate-600/60";
    default:
      return "bg-slate-700/40 text-slate-300 border border-slate-600/60";
  }
}

function formatTimestamp(value?: string | null) {
  return value ? new Date(value).toLocaleString() : "-";
}

function formatEventMessage(message: unknown) {
  try {
    return JSON.stringify(message, null, 2);
  } catch {
    return String(message);
  }
}

const TerminalPane = ({ run, details, isLoading, error }: Props) => {
  const [activeStepId, setActiveStepId] = useState<string | null>(null);
  const [activeStream, setActiveStream] = useState<StreamKind>("stdout");
  const [logContent, setLogContent] = useState("");
  const [logOffset, setLogOffset] = useState(0);
  const [logError, setLogError] = useState<string | null>(null);
  const [isLogLoading, setIsLogLoading] = useState(false);

  useEffect(() => {
    if (!details) {
      setActiveStepId(null);
      setLogContent("");
      setLogError(null);
      setLogOffset(0);
      return;
    }
    setActiveStepId((prev) => {
      if (prev && details.steps.some((step) => step.id === prev)) {
        return prev;
      }
      return details.steps.at(0)?.id ?? null;
    });
  }, [details]);

  useEffect(() => {
    if (!details || !activeStepId) {
      return;
    }
    const step = details.steps.find((item) => item.id === activeStepId);
    if (!step) {
      return;
    }
    const streamAvailable =
      activeStream === "stdout" ? !!step.stdout_ref : !!step.stderr_ref;
    if (!streamAvailable) {
      const fallback = activeStream === "stdout" ? step.stderr_ref : step.stdout_ref;
      if (fallback) {
        setActiveStream((prev) => (prev === "stdout" ? "stderr" : "stdout"));
      }
    }
  }, [details, activeStepId, activeStream]);

  useEffect(() => {
    if (!details || !activeStepId) {
      setLogContent("");
      setLogError(null);
      setLogOffset(0);
      setIsLogLoading(false);
      return;
    }

    const step = details.steps.find((item) => item.id === activeStepId);
    if (!step) {
      setLogContent("");
      setLogError("Selected step is unavailable.");
      setLogOffset(0);
      setIsLogLoading(false);
      return;
    }

    const path =
      activeStream === "stdout" ? step.stdout_ref ?? null : step.stderr_ref ?? null;

    if (!path) {
      setLogContent("Stream not available for this step.");
      setLogError(null);
      setLogOffset(0);
      setIsLogLoading(false);
      return;
    }

    let cancelled = false;
    let offset = 0;
    setLogContent("");
    setLogError(null);
    setLogOffset(0);
    setIsLogLoading(true);

    const fetchChunk = async () => {
      try {
        let chunk = await readLogSlice(path, offset);
        if (cancelled) {
          return;
        }

        if (chunk.file_size < offset) {
          offset = 0;
          setLogContent("");
          chunk = await readLogSlice(path, 0);
          if (cancelled) {
            return;
          }
        }

        const previousOffset = offset;
        const newText = chunk.content;

        if (previousOffset === 0) {
          setLogContent(newText);
        } else if (newText.length > 0) {
          setLogContent((prev) => prev + newText);
        }

        if (chunk.next_offset != previousOffset) {
          offset = chunk.next_offset;
          setLogOffset(chunk.next_offset);
        }

        setLogError(null);
      } catch (err) {
        if (!cancelled) {
          setLogError(err instanceof Error ? err.message : String(err));
        }
      } finally {
        if (!cancelled) {
          setIsLogLoading(false);
        }
      }
    };

    fetchChunk();
    const intervalId = window.setInterval(fetchChunk, 1000);

    return () => {
      cancelled = true;
      window.clearInterval(intervalId);
    };
  }, [details, activeStepId, activeStream]);

  const selectedStep = useMemo(() => {
    if (!details || !activeStepId) {
      return null;
    }
    return details.steps.find((step) => step.id === activeStepId) ?? null;
  }, [details, activeStepId]);

  const stdoutAvailable = !!selectedStep?.stdout_ref;
  const stderrAvailable = !!selectedStep?.stderr_ref;

  return (
    <div className="w-full h-full flex flex-col">
      <header className="p-4 border-b border-slate-800">
        <div className="flex items-start justify-between gap-3">
          <div>
            <h2 className="text-sm font-semibold uppercase tracking-wide text-slate-400">
              Run Timeline
            </h2>
            <p className="text-xs text-slate-500 truncate">
              {run ? run.command : "Select a run to view details"}
            </p>
          </div>
          {run && (
            <code className="text-[10px] bg-slate-800/80 border border-slate-700 rounded px-2 py-0.5">
              {run.status}
            </code>
          )}
        </div>
        {run && (
          <p className="text-[11px] text-slate-600 mt-1">
            Started {new Date(run.created_at).toLocaleString()} - Run ID: {run.id}
          </p>
        )}
      </header>
      <div className="flex-1 p-4 text-sm text-slate-200 overflow-y-auto space-y-6">
        {!run && <p>Pick a run from the sidebar to inspect logs.</p>}
        {run && isLoading && !details && (
          <p className="text-slate-500">Loading run details...</p>
        )}
        {run && error && !isLoading && <p className="text-rose-400">{error}</p>}
        {run && details && (
          <>
            <section className="space-y-3">
              <header className="flex items-center justify-between">
                <div>
                  <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">
                    Live Logs
                  </h3>
                  <p className="text-[11px] text-slate-500">
                    {selectedStep
                      ? `Step ${selectedStep.idx}. ${selectedStep.name}`
                      : "No step selected"}
                  </p>
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    disabled={!stdoutAvailable}
                    className={`px-3 py-1 text-xs rounded border ${
                      activeStream === "stdout"
                        ? "border-emerald-500/60 bg-emerald-500/10 text-emerald-200"
                        : "border-slate-700 bg-slate-900/60 text-slate-300"
                    } ${stdoutAvailable ? "cursor-pointer" : "opacity-40 cursor-not-allowed"}`}
                    onClick={() => setActiveStream("stdout")}
                  >
                    STDOUT
                  </button>
                  <button
                    type="button"
                    disabled={!stderrAvailable}
                    className={`px-3 py-1 text-xs rounded border ${
                      activeStream === "stderr"
                        ? "border-emerald-500/60 bg-emerald-500/10 text-emerald-200"
                        : "border-slate-700 bg-slate-900/60 text-slate-300"
                    } ${stderrAvailable ? "cursor-pointer" : "opacity-40 cursor-not-allowed"}`}
                    onClick={() => setActiveStream("stderr")}
                  >
                    STDERR
                  </button>
                </div>
              </header>
              <div className="rounded border border-slate-800 bg-slate-950/80 p-3 font-mono text-xs text-slate-100 h-64 overflow-y-auto whitespace-pre-wrap break-words">
                {logError ? (
                  <p className="text-rose-400">{logError}</p>
                ) : logContent ? (
                  logContent
                ) : isLogLoading ? (
                  "Starting stream..."
                ) : (
                  "No output yet."
                )}
              </div>
              <div className="flex items-center justify-between text-[11px] text-slate-500">
                <span>
                  Stream: {activeStream.toUpperCase()}{" "}
                  {selectedStep ? `(step ${selectedStep.idx})` : ""}
                </span>
                <span>Bytes read: {logOffset}</span>
              </div>
            </section>

            <section className="space-y-3">
              <header className="flex items-center justify-between">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">
                  Steps
                </h3>
                <span className="text-[11px] text-slate-500">
                  {details.steps.length} recorded
                </span>
              </header>
              {details.steps.length === 0 ? (
                <p className="text-slate-500 text-sm">No steps recorded yet.</p>
              ) : (
                <ul className="space-y-2">
                  {details.steps.map((step) => {
                    const isActive = step.id === activeStepId;
                    return (
                      <li
                        key={step.id}
                        className={`rounded border p-3 transition-colors ${
                          isActive
                            ? "border-emerald-500/50 bg-emerald-500/10"
                            : "border-slate-800 bg-slate-900/70 hover:bg-slate-900/50 cursor-pointer"
                        }`}
                        onClick={() => setActiveStepId(step.id)}
                      >
                        <div className="flex items-center justify-between gap-3">
                          <div>
                            <p className="text-sm font-semibold text-slate-200">
                              {step.idx}. {step.name}
                            </p>
                            <p className="text-[11px] text-slate-500">
                              Started {formatTimestamp(step.started_at)} - Finished{" "}
                              {formatTimestamp(step.finished_at)}
                            </p>
                          </div>
                          <span
                            className={`text-[10px] uppercase tracking-wide px-2 py-0.5 rounded-full ${stepStatusBadgeClasses(
                              step.status
                            )}`}
                          >
                            {step.status}
                          </span>
                        </div>
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>

            <section className="space-y-3">
              <header className="flex items-center justify-between">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">
                  Events
                </h3>
                <span className="text-[11px] text-slate-500">
                  {details.events.length} messages
                </span>
              </header>
              {details.events.length === 0 ? (
                <p className="text-slate-500 text-sm">No events recorded.</p>
              ) : (
                <ul className="space-y-2">
                  {details.events.map((event) => (
                    <li
                      key={event.id}
                      className="rounded border border-slate-800 bg-slate-900/70 p-3"
                    >
                      <div className="flex items-center justify-between text-[11px] text-slate-500 mb-2">
                        <span>{new Date(event.ts).toLocaleString()}</span>
                        <span className="uppercase">{event.level}</span>
                      </div>
                      <pre className="text-xs text-slate-300 whitespace-pre-wrap break-words">
                        {formatEventMessage(event.message_json)}
                      </pre>
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </>
        )}
      </div>
    </div>
  );
};

export default TerminalPane;
