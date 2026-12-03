import { useCallback, useEffect, useMemo, useState } from "react";
import { FlaskConical, Play } from "lucide-react";
import { Button, Card, CardBody, CardHeader, ErrorState, useToast } from "../../components/ui";
import { errorMessage, listRunnerTasks, startRun, type TaskInfo } from "../../lib/api";
import { formatDuration, relativeTime } from "../../lib/format";
import { cn } from "../../lib/cn";
import { useProjectRuns } from "./hooks";
import { RunConsole } from "./RunConsole";
import { RunStatusDot, stageLabel } from "./labels";

/**
 * Harmless built-in tasks for checking the runner (live output, cancellation, one run per project).
 * They do not run Explainroo and never touch project files.
 */
export function DiagnosticsCard({ projectId, disabled }: { projectId: number; disabled: boolean }) {
  const { push } = useToast();
  const [tasks, setTasks] = useState<TaskInfo[]>([]);
  const { runs, error, reload } = useProjectRuns(projectId, 10);
  const [selected, setSelected] = useState<number | null>(null);
  const [starting, setStarting] = useState<string | null>(null);

  useEffect(() => {
    listRunnerTasks()
      .then(setTasks)
      .catch((e) => push("error", errorMessage(e)));
  }, [push]);

  const active = useMemo(() => runs?.find((r) => r.status === "running") ?? null, [runs]);
  // Show the chosen run, else the active one, else the most recent.
  const shown = selected ?? active?.id ?? runs?.[0]?.id ?? null;

  const start = useCallback(
    (task: string) => {
      setStarting(task);
      startRun(projectId, task)
        .then((r) => {
          setSelected(r.id);
          reload();
        })
        .catch((e) => push("error", errorMessage(e)))
        .finally(() => setStarting(null));
    },
    [projectId, push, reload],
  );

  return (
    <Card>
      <CardHeader
        title="Runner diagnostics"
        icon={<FlaskConical size={16} />}
        description="Harmless built-in tasks that check how Studio runs, streams and stops processes. They do not run Explainroo and never touch project files."
      />
      <CardBody className="space-y-4">
        <div className="flex flex-wrap gap-2">
          {tasks.map((t) => (
            <Button
              key={t.id}
              size="sm"
              icon={<Play size={12} />}
              title={t.description}
              loading={starting === t.id}
              disabled={disabled || active != null || starting != null}
              onClick={() => start(t.id)}
            >
              {t.label}
            </Button>
          ))}
        </div>
        {active && (
          <p className="text-xs text-muted" role="status">
            Run #{active.id} is active. Studio allows one run per project at a time.
          </p>
        )}
        {disabled && <p className="text-xs text-muted">Unavailable while the project folder is missing.</p>}

        {error && <ErrorState title="Could not load runs" message={error} onRetry={reload} />}
        {shown != null && <RunConsole key={shown} runId={shown} />}

        {runs && runs.length > 0 && (
          <div>
            <h3 className="mb-1.5 text-xs font-medium text-muted">Recent runs</h3>
            <ul className="divide-y divide-line rounded-lg border border-line" aria-label="Recent runs">
              {runs.map((r) => (
                <li key={r.id}>
                  <button
                    type="button"
                    onClick={() => setSelected(r.id)}
                    aria-current={r.id === shown ? "true" : undefined}
                    className={cn(
                      "grid w-full grid-cols-[3rem_1fr_7rem_5rem] items-center gap-3 px-3 py-1.5 text-left text-xs hover:bg-hover/60",
                      r.id === shown && "bg-hover",
                    )}
                  >
                    <span className="text-subtle">#{r.id}</span>
                    <span className="truncate">
                      {stageLabel(r.stage)} <span className="text-subtle">· {relativeTime(r.startedAt)}</span>
                    </span>
                    <RunStatusDot run={r} />
                    <span className="text-right text-muted tabular-nums">
                      {r.status === "running" ? "…" : formatDuration(r.durationMs)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
        {runs && runs.length === 0 && (
          <p className="text-xs text-subtle">No runs yet. Start a task above to see its live output here.</p>
        )}
      </CardBody>
    </Card>
  );
}
