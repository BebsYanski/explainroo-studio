import { useEffect, useState } from "react";
import { ListVideo, Play, Square } from "lucide-react";
import { Badge, Button, Skeleton, useToast, type Tone } from "../../components/ui";
import {
  acknowledgeExplainrooVersion,
  cancelBatch,
  decideBatch,
  errorMessage,
  getBatch,
  onBatchState,
  preflightBatch,
  startBatch,
  type BatchDecision,
  type BatchPreflight,
  type BatchStatus,
  type BatchStep,
  type BatchView,
  type StageRow,
} from "../../lib/api";
import { relativeTime } from "../../lib/format";
import { RunStatusDot, stageLabel } from "../runs/labels";
import { ItemList } from "./ItemList";

const statusLabel: Record<BatchStatus, string> = {
  running: "Running",
  paused: "Waiting for your decision",
  halted: "Stopped by a problem",
  completed: "Completed",
  cancelled: "Cancelled",
};
const statusTone: Record<BatchStatus, Tone> = {
  running: "accent",
  paused: "warning",
  halted: "danger",
  completed: "success",
  cancelled: "warning",
};
const name = (stage: string) => stageLabel(`stage:${stage}`);

/**
 * Automatic mode: the owner ticks stages, Studio runs them in order. It stops on a failure, and
 * pauses on Check findings until the owner decides. Nothing is skipped or resumed by itself.
 */
export function BatchPanel({ projectId, stages, onRun }: { projectId: number; stages: StageRow[]; onRun: (runId: number) => void }) {
  const [batch, setBatch] = useState<BatchView | null | undefined>(undefined);
  const [setup, setSetup] = useState(false);

  useEffect(() => {
    let alive = true;
    // Events are newer than the first load, so a late answer never replaces one.
    const off = onBatchState((b) => {
      if (b.projectId !== projectId) return;
      setBatch(b);
      const running = b.steps.find((s) => s.run?.status === "running")?.run;
      if (running) onRun(running.id);
    });
    getBatch(projectId)
      .then((b) => alive && setBatch((now) => (now === undefined ? b : now)))
      .catch(() => alive && setBatch((now) => now ?? null));
    return () => {
      alive = false;
      off();
    };
  }, [projectId, onRun]);

  if (batch === undefined) return <Skeleton className="m-4 h-8" />;
  const open = batch != null && batch.finishedAt == null;

  return (
    <section className="border-b border-line px-4 py-3" aria-label="Automatic run">
      <div className="flex flex-wrap items-center gap-2">
        <ListVideo size={16} className="text-muted" aria-hidden />
        <h3 className="text-sm font-medium">Automatic run</h3>
        {batch && <Badge tone={statusTone[batch.status]}>{statusLabel[batch.status]}</Badge>}
        {batch && !open && <span className="text-xs text-subtle">last run {relativeTime(batch.startedAt)}</span>}
        {!open && (
          <Button size="sm" className="ml-auto" aria-expanded={setup} onClick={() => setSetup((v) => !v)}>
            {setup ? "Close" : "Set up…"}
          </Button>
        )}
      </div>
      {batch && (open || !setup) && <Progress batch={batch} open={open} />}
      {!open && setup && (
        <Setup
          projectId={projectId}
          stages={stages}
          onStarted={(b) => {
            setSetup(false);
            // The batch may already have moved on by the time this answer arrives.
            setBatch((now) => (now?.id === b.id ? now : b));
          }}
        />
      )}
    </section>
  );
}

function Progress({ batch, open }: { batch: BatchView; open: boolean }) {
  const { push } = useToast();
  const [busy, setBusy] = useState(false);
  const act = (fn: () => Promise<void>) => {
    setBusy(true);
    fn()
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setBusy(false));
  };
  const decide = (d: BatchDecision) => act(() => decideBatch(batch.id, d));
  const current = batch.steps[batch.position];

  return (
    <div className="mt-2 space-y-2">
      <ol className="flex flex-wrap gap-x-5 gap-y-1.5" aria-label="Automatic run steps">
        {batch.steps.map((s, i) => (
          <li key={s.stage} className="flex items-center gap-1.5 text-xs">
            <span className="font-medium">{name(s.stage)}</span>
            {s.run ? <RunStatusDot run={s.run} /> : <span className="text-subtle">{open ? (i === batch.position ? "Starting…" : "Waiting") : "Not run"}</span>}
          </li>
        ))}
      </ol>
      {batch.reason && <p className="text-xs text-muted">{batch.reason}</p>}
      {open && (
        <div className="flex flex-wrap items-center gap-2" role="group" aria-label="Automatic run actions">
          {batch.status === "running" && (
            <Button size="sm" variant="danger" icon={<Square size={12} />} loading={busy} onClick={() => act(() => cancelBatch(batch.id))}>
              Cancel automatic run
            </Button>
          )}
          {batch.status === "paused" && (
            <>
              <Button size="sm" variant="primary" disabled={busy} onClick={() => decide("retry")}>
                Run Check again
              </Button>
              <Button size="sm" disabled={busy} onClick={() => decide("continue")}>
                Continue anyway
              </Button>
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => decide("stop")}>
                Stop
              </Button>
              <span className="text-xs text-subtle">The findings are listed below. Continuing does not fix them; your choice is recorded.</span>
            </>
          )}
          {batch.status === "halted" && (
            <>
              <Button size="sm" variant="primary" disabled={busy} onClick={() => decide("retry")}>
                Retry {current ? name(current.stage) : "stage"}
              </Button>
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => decide("stop")}>
                End automatic run
              </Button>
              <span className="text-xs text-subtle">A failed stage is never skipped.</span>
            </>
          )}
        </div>
      )}
    </div>
  );
}

function Setup({ projectId, stages, onStarted }: { projectId: number; stages: StageRow[]; onStarted: (b: BatchView) => void }) {
  const { push } = useToast();
  const [picked, setPicked] = useState<Record<string, string[]>>({});
  const [report, setReport] = useState<BatchPreflight | null>(null);
  const [accepted, setAccepted] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState<"check" | "start" | null>(null);

  const choices = stages.filter((s) => s.inBatches && s.runnable).sort((a, b) => a.order - b.order);
  const steps: BatchStep[] = choices.filter((s) => picked[s.id]).map((s) => ({ stage: s.id, options: picked[s.id] }));

  // Any change makes the last check out of date.
  const change = (next: Record<string, string[]>) => {
    setPicked(next);
    setReport(null);
  };
  const toggle = (id: string, on: boolean) => {
    const next = { ...picked };
    if (on) next[id] = [];
    else delete next[id];
    change(next);
  };

  const check = () => {
    setBusy("check");
    preflightBatch(projectId, steps)
      .then((r) => {
        setReport(r);
        setAccepted(new Set());
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setBusy(null));
  };
  const acknowledge = () => {
    acknowledgeExplainrooVersion()
      .then(check)
      .catch((e) => push("error", errorMessage(e)));
  };
  const start = () => {
    setBusy("start");
    startBatch(projectId, steps, [...accepted])
      .then(onStarted)
      .catch((e) => {
        push("error", errorMessage(e));
        setReport(null);
      })
      .finally(() => setBusy(null));
  };

  const allAccepted = report?.confirmations.every((c) => accepted.has(c.code)) ?? false;

  return (
    <div className="mt-3 space-y-3">
      <fieldset className="space-y-1.5" disabled={busy !== null}>
        <legend className="mb-1 text-xs text-muted">
          Tick the stages to run, one after another. Studio stops if one fails and pauses if Check finds errors.
        </legend>
        {choices.map((s) => (
          <div key={s.id}>
            <label className="flex items-center gap-2 text-sm">
              <input type="checkbox" className="accent-(--c-accent)" checked={!!picked[s.id]} onChange={(e) => toggle(s.id, e.target.checked)} />
              {s.label}
            </label>
            {picked[s.id] &&
              s.options.map((o) => (
                <label key={o.id} className="mt-0.5 ml-6 flex items-center gap-2 text-xs text-muted">
                  <input
                    type="checkbox"
                    className="accent-(--c-accent)"
                    checked={picked[s.id].includes(o.id)}
                    onChange={(e) =>
                      change({ ...picked, [s.id]: e.target.checked ? [...picked[s.id], o.id] : picked[s.id].filter((x) => x !== o.id) })
                    }
                  />
                  {o.label}
                </label>
              ))}
          </div>
        ))}
      </fieldset>
      {!report && (
        <Button size="sm" disabled={steps.length === 0} loading={busy === "check"} onClick={check}>
          Check readiness
        </Button>
      )}
      {report && (
        <div className="space-y-3 rounded-lg border border-line bg-raised p-3" aria-label="Automatic run readiness">
          <div className="flex flex-wrap items-center gap-2 text-sm">
            {report.ready ? (
              <Badge tone="success">Ready</Badge>
            ) : (
              <Badge tone="danger">
                {report.blockers.length} thing{report.blockers.length === 1 ? "" : "s"} to fix
              </Badge>
            )}
            <span className="text-xs text-muted">Order: {report.steps.map((s) => name(s.stage)).join(" → ")}</span>
          </div>
          <ItemList items={report.blockers} kind="blocker" onAcknowledge={acknowledge} />
          <ItemList items={report.warnings} kind="warning" />
          {report.confirmations.length > 0 && (
            <fieldset className="space-y-1.5">
              <legend className="text-xs font-medium">Before running, confirm:</legend>
              {report.confirmations.map((c) => (
                <label key={`${c.code}-${c.message}`} className="flex items-start gap-2 text-xs">
                  <input
                    type="checkbox"
                    className="mt-0.5 accent-(--c-accent)"
                    checked={accepted.has(c.code)}
                    onChange={(e) =>
                      setAccepted((prev) => {
                        const next = new Set(prev);
                        if (e.target.checked) next.add(c.code);
                        else next.delete(c.code);
                        return next;
                      })
                    }
                  />
                  <span>{c.message}</span>
                </label>
              ))}
            </fieldset>
          )}
          <div className="flex gap-2">
            <Button size="sm" variant="ghost" loading={busy === "check"} onClick={check}>
              Re-check
            </Button>
            <Button size="sm" variant="primary" icon={<Play size={12} />} loading={busy === "start"} disabled={!report.ready || !allAccepted || busy !== null} onClick={start}>
              Start automatic run
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
