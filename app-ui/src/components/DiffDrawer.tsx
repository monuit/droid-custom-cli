import type { RunSummary } from "../types";

interface Props {
  run: RunSummary | null;
}

const DiffDrawer = ({ run }: Props) => {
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
            <p className="text-xs text-slate-500">Select a run to view diffs</p>
          )}
        </div>
        {run && (
          <div className="flex gap-2">
            <button className="px-3 py-1 text-xs rounded bg-slate-800 border border-slate-700">
              Tighten Scope
            </button>
            <button className="px-3 py-1 text-xs rounded bg-slate-800 border border-slate-700">
              Replay Step
            </button>
          </div>
        )}
      </header>
      <div className="flex-1 overflow-y-auto p-4 text-sm text-slate-300">
        {run ? (
          <div className="space-y-4">
            <section className="space-y-2">
              <header className="flex items-center justify-between">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">
                  File Changes
                </h3>
                <span className="text-[10px] text-slate-600">
                  Nothing captured yet
                </span>
              </header>
              <div className="rounded border border-slate-800 bg-slate-900/90 p-3 font-mono text-[13px] text-slate-200">
                <p>No diff captured yet. Once guard runs execute, we&apos;ll render unified diffs here.</p>
              </div>
            </section>
            <section className="space-y-2">
              <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">
                Artifacts
              </h3>
              <div className="grid gap-2">
                <div className="rounded border border-slate-800 bg-slate-900/90 p-3 text-sm text-slate-400">
                  Attachments, approvals, and manual notes will land in this tray.
                </div>
              </div>
            </section>
          </div>
        ) : (
          <p>No run selected.</p>
        )}
      </div>
    </div>
  );
};

export default DiffDrawer;
