import { useCallback, useEffect, useState } from "react";
import { listRuns } from "./api";
import type { RunSummary } from "./types";
import StepsSidebar from "./components/StepsSidebar";
import TerminalPane from "./components/TerminalPane";
import DiffDrawer from "./components/DiffDrawer";

function App() {
  const [runs, setRuns] = useState<RunSummary[]>([]);
  const [selectedRun, setSelectedRun] = useState<RunSummary | null>(null);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const refreshRuns = useCallback(() => {
    setIsLoading(true);
    listRuns()
      .then((fetched) => {
        setRuns(fetched);
        setSelectedRun((current) => current ?? fetched.at(0) ?? null);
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

  return (
    <div className="h-screen w-screen grid grid-cols-[320px,1fr] grid-rows-[1fr,320px] gap-2 p-2 bg-slate-950">
      <aside className="col-span-1 row-span-2 bg-slate-900/70 rounded-lg border border-slate-800 overflow-hidden">
        <StepsSidebar
          runs={runs}
          selectedRun={selectedRun}
          onSelect={setSelectedRun}
          isLoading={isLoading}
          error={error}
          onRefresh={refreshRuns}
        />
      </aside>
      <main className="col-start-2 row-start-1 bg-slate-900/70 rounded-lg border border-slate-800 overflow-hidden">
        <TerminalPane run={selectedRun} />
      </main>
      <section className="col-start-2 row-start-2 bg-slate-900/70 rounded-lg border border-slate-800 overflow-hidden">
        <DiffDrawer run={selectedRun} />
      </section>
    </div>
  );
}

export default App;
