import type { RunSummary } from "../types";

interface Props {
  run: RunSummary | null;
}

const TerminalPane = ({ run }: Props) => {
  return (
    <div className="w-full h-full flex flex-col">
      <header className="p-4 border-b border-slate-800">
        <div className="flex items-start justify-between gap-3">
          <div>
            <h2 className="text-sm font-semibold uppercase tracking-wide text-slate-400">
              Terminal Output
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
            Started {new Date(run.created_at).toLocaleString()} · Run ID: {run.id}
          </p>
        )}
      </header>
      <div className="flex-1 p-4 font-mono text-sm text-slate-300 overflow-y-auto">
        {run ? (
          <p>Live log streaming will appear here.</p>
        ) : (
          <p>Pick a run from the sidebar to inspect logs.</p>
        )}
      </div>
    </div>
  );
};

export default TerminalPane;
