import { useCallback, useEffect, useState } from "react";
import { getRunDetails, listRuns } from "./api";
import type { GuardExecSummary, RunDetails, RunSummary } from "./types";
import StepsSidebar from "./components/StepsSidebar";
import TerminalPane from "./components/TerminalPane";
import DiffDrawer from "./components/DiffDrawer";
import CommandLauncher from "./components/CommandLauncher";

function App() {
  const [runs, setRuns] = useState<RunSummary[]>([]);
  const [selectedRun, setSelectedRun] = useState<RunSummary | null>(null);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [detailsLoading, setDetailsLoading] = useState(false);
  const [detailsError, setDetailsError] = useState<string | null>(null);
  const [runDetails, setRunDetails] = useState<RunDetails | null>(null);

  const refreshRuns = useCallback((selectRunId?: string) => {
    setIsLoading(true);
    listRuns()
      .then((fetched) => {
        setRuns(fetched);
        setSelectedRun((current) => {
          if (selectRunId) {
            const preferred = fetched.find((run) => run.id === selectRunId);
            if (preferred) {
              return preferred;
            }
          }
          if (!current) {
            return fetched.at(0) ?? null;
          }
          return (
            fetched.find((run) => run.id === current.id) ??
            fetched.at(0) ??
            null
          );
        });
        setError(null);
      })
      .catch((err: unknown) => {
        console.error(err);
        setError(
          err instanceof Error ? err.message : "Unable to load run history"
        );
      })
      .finally(() => setIsLoading(false));
  }, []);

  useEffect(() => {
    refreshRuns();
  }, [refreshRuns]);

  useEffect(() => {
    if (!selectedRun) {
      setRunDetails(null);
      setDetailsError(null);
      setDetailsLoading(false);
      return;
    }
    const runId = selectedRun.id;
    let cancelled = false;
    setRunDetails(null);
    setDetailsLoading(true);
    setDetailsError(null);
    getRunDetails(runId)
      .then((details) => {
        if (!cancelled) {
          setRunDetails(details);
        }
      })
      .catch((err: unknown) => {
        console.error(err);
        if (!cancelled) {
          setDetailsError(
            err instanceof Error
              ? err.message
              : "Unable to load run details for the selected run"
          );
        }
      })
      .finally(() => {
        if (!cancelled) {
          setDetailsLoading(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [selectedRun]);

  const handleRunSelect = useCallback((run: RunSummary | null) => {
    setSelectedRun(run);
  }, []);

  const handleRunComplete = useCallback(
    (summary: GuardExecSummary | null) => {
      refreshRuns(summary?.run_id);
    },
    [refreshRuns]
  );

  return (
    <div className="h-screen w-screen grid grid-cols-[320px,1fr] grid-rows-[auto,1fr,320px] gap-2 p-2 bg-slate-950">
      <aside className="col-span-1 row-span-3 bg-slate-900/70 rounded-lg border border-slate-800 overflow-hidden">
        <StepsSidebar
          runs={runs}
          selectedRun={selectedRun}
          onSelect={handleRunSelect}
          isLoading={isLoading}
          error={error}
          onRefresh={refreshRuns}
        />
      </aside>
      <section className="col-start-2 row-start-1 bg-slate-900/70 rounded-lg border border-slate-800 overflow-hidden">
        <CommandLauncher onRunComplete={handleRunComplete} />
      </section>
      <main className="col-start-2 row-start-2 bg-slate-900/70 rounded-lg border border-slate-800 overflow-hidden">
        <TerminalPane
          run={selectedRun}
          details={runDetails}
          isLoading={detailsLoading}
          error={detailsError}
        />
      </main>
      <section className="col-start-2 row-start-3 bg-slate-900/70 rounded-lg border border-slate-800 overflow-hidden">
        <DiffDrawer
          run={selectedRun}
          details={runDetails}
          isLoading={detailsLoading}
          error={detailsError}
        />
      </section>
    </div>
  );
}

export default App;
