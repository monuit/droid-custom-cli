import type { RunDetails, RunSummary } from "../types";

interface Props {
  run: RunSummary | null;
  details: RunDetails | null;
  isLoading: boolean;
  error: string | null;
}

function decisionBadgeClasses(decision: string) {
  switch (decision.toLowerCase()) {
    case "approved":
      return "bg-emerald-500/10 text-emerald-300 border border-emerald-500/30";
    case "rejected":
      return "bg-rose-500/10 text-rose-300 border border-rose-500/30";
    default:
      return "bg-slate-700/40 text-slate-300 border border-slate-600/60";
  }
}

function formatTimestamp(value?: string | null) {
  return value ? new Date(value).toLocaleString() : "—";
}

function hashPreview(value: string | null) {
  if (!value) {
    return "-";
  }
  return value.slice(0, 8);
}

function metadataPrompt(metadata: Record<string, unknown> | null) {
  if (!metadata) {
    return undefined;
  }
  const prompt = metadata["prompt"];
  return typeof prompt === "string" ? prompt : undefined;
}

const DiffDrawer = ({ run, details, isLoading, error }: Props) => {
  return (
    <div className="w-full h-full flex flex-col">
      <header className="p-4 border-b border-slate-800 flex items-start justify-between gap-3">
        <div>
          <h2 className="text-sm font-semibold uppercase tracking-wide text-slate-400">
            Diffs &amp; Artifacts
          </h2>
          {run ? (
            <div className="mt-1 text-[11px] text-slate-500 space-y-0.5">
              <p>Run ID: {run.id}</p>
              <p>Started {new Date(run.created_at).toLocaleString()}</p>
            </div>
          ) : (
            <p className="text-xs text-slate-500">Select a run to view artifacts</p>
          )}
        </div>
      </header>
      <div className="flex-1 overflow-y-auto p-4 text-sm text-slate-300 space-y-6">
        {!run && <p>No run selected.</p>}
        {run && isLoading && !details && (
          <p className="text-slate-500">Loading artifacts…</p>
        )}
        {run && error && !isLoading && <p className="text-rose-400">{error}</p>}
        {run && details && (
          <>
            <section className="space-y-3">
              <header className="flex items-center justify-between">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">
                  Diffs
                </h3>
                <span className="text-[11px] text-slate-500">
                  {details.diffs.length} captured
                </span>
              </header>
              {details.diffs.length === 0 ? (
                <p className="text-slate-500 text-sm">
                  No diff summaries recorded for this run.
                </p>
              ) : (
                <div className="space-y-3">
                  {details.diffs.map((diff) => (
                    <article
                      key={`${diff.path}-${diff.step_id ?? "none"}`}
                      className="rounded border border-slate-800 bg-slate-900/80 p-3"
                    >
                      <div className="flex items-start justify-between gap-4">
                        <div>
                          <h4 className="font-mono text-xs text-slate-200 break-all">
                            {diff.path}
                          </h4>
                          {diff.summary && (
                            <p className="text-[11px] text-slate-500 mt-1">
                              +{diff.summary.additions} / -{diff.summary.deletions} ·{" "}
                              {diff.summary.lines_changed} lines changed
                            </p>
                          )}
                        </div>
                        {diff.summary && (
                          <span className="text-[10px] uppercase tracking-wide text-slate-500">
                            Step {diff.step_id ? diff.step_id.slice(0, 8) : "—"}
                          </span>
                        )}
                      </div>
                      {diff.patch && (
                        <pre className="mt-3 rounded bg-slate-950/80 border border-slate-800 text-xs text-slate-200 p-3 max-h-56 overflow-auto whitespace-pre-wrap">
                          {diff.patch.trimEnd()}
                        </pre>
                      )}
                    </article>
                  ))}
                </div>
              )}
            </section>

            <section className="space-y-3">
              <header className="flex items-center justify-between">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">
                  File Changes
                </h3>
                <span className="text-[11px] text-slate-500">
                  {details.file_changes.length} tracked
                </span>
              </header>
              {details.file_changes.length === 0 ? (
                <p className="text-slate-500 text-sm">No file changes recorded.</p>
              ) : (
                <ul className="space-y-2">
                  {details.file_changes.map((change, idx) => (
                    <li
                      key={`${change.source}-${change.path}-${change.step_id ?? idx}`}
                      className="rounded border border-slate-800 bg-slate-900/80 p-3"
                    >
                      <div className="flex items-center justify-between gap-3">
                        <span className="font-mono text-xs text-slate-200 break-all">
                          {change.path}
                        </span>
                        <span className="text-[10px] uppercase tracking-wide text-slate-500">
                          {change.source}
                        </span>
                      </div>
                      <p className="text-[11px] text-slate-500 mt-1">
                        {change.kind} · {hashPreview(change.hash_before)} →{" "}
                        {hashPreview(change.hash_after)}
                      </p>
                    </li>
                  ))}
                </ul>
              )}
            </section>

            <section className="space-y-3">
              <header className="flex items-center justify-between">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">
                  Approvals
                </h3>
                <span className="text-[11px] text-slate-500">
                  {details.approvals.length} gates
                </span>
              </header>
              {details.approvals.length === 0 ? (
                <p className="text-slate-500 text-sm">
                  No approvals were requested for this run.
                </p>
              ) : (
                <ul className="space-y-2">
                  {details.approvals.map((approval) => {
                    const prompt = metadataPrompt(approval.metadata);
                    return (
                      <li
                        key={approval.id}
                        className="rounded border border-slate-800 bg-slate-900/80 p-3 space-y-1"
                      >
                        <div className="flex items-center justify-between gap-3">
                          <p className="text-sm font-semibold text-slate-200">
                            {approval.gate}
                          </p>
                          <span
                            className={`text-[10px] uppercase tracking-wide px-2 py-0.5 rounded-full ${decisionBadgeClasses(
                              approval.decision
                            )}`}
                          >
                            {approval.decision}
                          </span>
                        </div>
                        {prompt && (
                          <p className="text-xs text-slate-400 italic">{prompt}</p>
                        )}
                        <p className="text-[11px] text-slate-500">
                          Operator: {approval.decided_by ?? "—"} · Decided{" "}
                          {formatTimestamp(approval.decided_at)}
                        </p>
                        {approval.reason && (
                          <p className="text-[11px] text-slate-400">
                            Notes: {approval.reason}
                          </p>
                        )}
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>
          </>
        )}
      </div>
    </div>
  );
};

export default DiffDrawer;
