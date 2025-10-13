import type { RunSummary } from "../types";

interface Props {
  runs: RunSummary[];
  selectedRun: RunSummary | null;
  onSelect: (run: RunSummary | null) => void;
  isLoading: boolean;
  error: string | null;
  onRefresh: () => void;
}

function statusBadgeClasses(status: string) {
  switch (status.toLowerCase()) {
    case "succeeded":
    case "completed":
      return "bg-emerald-500/20 text-emerald-300 border-emerald-500/40";
    case "failed":
    case "error":
      return "bg-rose-500/20 text-rose-300 border-rose-500/40";
    case "running":
    case "in_progress":
      return "bg-amber-500/20 text-amber-300 border-amber-500/40";
    default:
      return "bg-slate-700/40 text-slate-300 border-slate-600/60";
  }
}

const StepsSidebar = ({
  runs,
  selectedRun,
  onSelect,
  isLoading,
  error,
  onRefresh
}: Props) => {
  return (
    <div className="h-full flex flex-col">
      <header className="p-4 border-b border-slate-800 flex items-center justify-between gap-3">
        <div className="space-y-1">
          <h1 className="text-lg font-semibold">Runs</h1>
          <p className="text-xs text-slate-400">Latest executions</p>
        </div>
        <div className="flex items-center gap-2">
          <button
            className="px-3 py-1 text-xs rounded bg-slate-800 border border-slate-700 hover:bg-slate-700"
            onClick={onRefresh}
          >
            Refresh
          </button>
          <button
            className="px-3 py-1 text-xs rounded bg-emerald-600 hover:bg-emerald-500"
            onClick={() => onSelect(null)}
          >
            Deselect
          </button>
        </div>
      </header>
      <div className="flex-1 overflow-y-auto">
        {isLoading && (
          <p className="p-4 text-sm text-slate-500">Loading runs…</p>
        )}
        {error && !isLoading && (
          <p className="p-4 text-sm text-rose-400">{error}</p>
        )}
        {runs.length === 0 && !isLoading && !error && (
          <p className="p-4 text-sm text-slate-500">No runs recorded yet.</p>
        )}
        <ul>
          {runs.map((run) => (
            <li
              key={run.id}
              className={`px-4 py-3 border-b border-slate-800 cursor-pointer hover:bg-slate-800/50 ${
                selectedRun?.id === run.id ? "bg-slate-800" : ""
              }`}
              onClick={() => onSelect(run)}
            >
              <div className="flex items-center justify-between gap-2">
                <p className="text-sm font-medium truncate">{run.command}</p>
                <span
                  className={`text-[10px] uppercase tracking-wide px-2 py-0.5 rounded-full border ${statusBadgeClasses(
                    run.status
                  )}`}
                >
                  {run.status}
                </span>
              </div>
              <p className="text-xs text-slate-500">
                {new Date(run.created_at).toLocaleString()}
              </p>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
};

export default StepsSidebar;
