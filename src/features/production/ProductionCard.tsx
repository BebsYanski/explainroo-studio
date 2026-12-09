import { useCallback, useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { AlertTriangle, ChevronDown, ChevronRight, Clapperboard, Info, Play, ShieldAlert, XCircle } from "lucide-react";
import { Badge, Button, Card, CardHeader, ErrorState, Skeleton, useToast } from "../../components/ui";
import {
  acknowledgeExplainrooVersion,
  errorMessage,
  getProjectSpend,
  listStages,
  onRunState,
  preflightStage,
  startStage,
  type PreflightItem,
  type PreflightReport,
  type RunRecord,
  type Spend,
  type StageRow,
  type StagesView,
} from "../../lib/api";
import { relativeTime } from "../../lib/format";
import { cn } from "../../lib/cn";
import { RunConsole } from "../runs/RunConsole";
import { OutputGallery } from "./OutputGallery";
import { VideoPanel } from "./VideoPanel";
import { RunStatusDot } from "../runs/labels";

/**
 * The project's Explainroo stages in order, each with its latest run and a readiness check.
 * Only stages marked runnable can be started; the rest show readiness until the production
 * milestones. Nothing runs without a fresh preflight in Rust.
 */
export function ProductionCard({ projectId }: { projectId: number }) {
  const [view, setView] = useState<StagesView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [liveRun, setLiveRun] = useState<number | null>(null);

  const reload = useCallback(() => {
    listStages(projectId)
      .then((v) => {
        setView(v);
        setError(null);
      })
      .catch((e) => setError(errorMessage(e)));
  }, [projectId]);

  useEffect(() => {
    reload();
    return onRunState((r) => {
      if (r.projectId === projectId && r.stage.startsWith("stage:")) reload();
    });
  }, [projectId, reload]);

  return (
    <Card>
      <CardHeader
        title="Production stages"
        icon={<Clapperboard size={16} />}
        description="Explainroo's stages for this project, in order. Studio checks readiness before a run and verifies every result. Every stage can run from here, after its readiness check."
      />
      <SpendLine projectId={projectId} refreshKey={view?.stages.map((s) => s.latestRun?.id ?? 0).join(",") ?? ""} />
      {error && <ErrorState className="m-4" title="Could not load the stages" message={error} onRetry={reload} />}
      {!view && !error && <Skeleton className="m-4 h-40" />}
      {view && (
        <ol className="divide-y divide-line">
          {view.stages.map((s) => (
            <StageItem
              key={s.id}
              projectId={projectId}
              stage={s}
              open={open === s.id}
              onToggle={() => setOpen((o) => (o === s.id ? null : s.id))}
              onStarted={(runId) => {
                setLiveRun(runId);
                reload();
              }}
              onView={(runId) => setLiveRun(runId)}
              latestVerify={view.stages.find((x) => x.id === "verify")?.latestRun ?? null}
              viewing={liveRun != null && liveRun === s.latestRun?.id}
            />
          ))}
        </ol>
      )}
      {liveRun != null && (
        <div className="border-t border-line p-4">
          <RunConsole key={liveRun} runId={liveRun} />
        </div>
      )}
    </Card>
  );
}

function StageItem({
  projectId,
  stage: s,
  open,
  onToggle,
  onStarted,
  onView,
  viewing,
  latestVerify,
}: {
  projectId: number;
  stage: StageRow;
  open: boolean;
  onToggle: () => void;
  onStarted: (runId: number) => void;
  onView: (runId: number) => void;
  viewing: boolean;
  latestVerify: RunRecord | null;
}) {
  const run = s.latestRun;
  const hasImages = s.id === "sheet" || s.id === "still";
  const [showImages, setShowImages] = useState(false);
  const hasVideo = s.id === "render";
  const [showVideo, setShowVideo] = useState(false);
  return (
    <li aria-label={s.label}>
      <div className="flex flex-wrap items-start gap-3 px-4 py-3">
        <span className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-hover text-xs text-muted tabular-nums">
          {s.order}
        </span>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm font-medium">{s.label}</span>
            {s.mayBuySpeech ? (
              <Badge tone="neutral" title="This stage makes any missing narration first. With a paid voice that can cost money.">
                can make narration
              </Badge>
            ) : (
              <Badge tone="success">never costs money</Badge>
            )}
            {!s.runnable && <Badge>readiness only</Badge>}
          </div>
          <p className="mt-0.5 text-xs text-muted">{s.description}</p>
          {run ? (
            <div className="mt-1 flex flex-wrap items-center gap-2 text-xs">
              <RunStatusDot run={run} />
              <span className="text-subtle">{relativeTime(run.startedAt)}</span>
              {run.summary && <span className="text-muted">· {run.summary}</span>}
            </div>
          ) : (
            <p className="mt-1 text-xs text-subtle">Not run from Studio yet.</p>
          )}
        </div>
        {hasVideo && (
          <Button size="sm" variant="ghost" aria-expanded={showVideo} onClick={() => setShowVideo((v) => !v)}>
            {showVideo ? "Hide video" : "Video"}
          </Button>
        )}
        {hasImages && (
          <Button size="sm" variant="ghost" aria-expanded={showImages} onClick={() => setShowImages((v) => !v)}>
            {showImages ? "Hide images" : "Images"}
          </Button>
        )}
        {run && !viewing && (
          <Button size="sm" variant="ghost" onClick={() => onView(run.id)}>
            View run
          </Button>
        )}
        <Button
          size="sm"
          variant="ghost"
          icon={open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
          aria-expanded={open}
          onClick={onToggle}
        >
          {s.runnable ? "Prepare" : "Check readiness"}
        </Button>
      </div>
      {hasVideo && showVideo && (
        <div className="mx-4 mb-4">
          <VideoPanel projectId={projectId} latestVerify={latestVerify} refreshKey={`${run?.id ?? 0}-${run?.status ?? ""}-${latestVerify?.id ?? 0}`} />
        </div>
      )}
      {hasImages && showImages && (
        <div className="mx-4 mb-4">
          <OutputGallery projectId={projectId} stage={s.id as "sheet" | "still"} refreshKey={`${run?.id ?? 0}-${run?.status ?? ""}`} />
        </div>
      )}
      {open && <Readiness projectId={projectId} stage={s} onStarted={onStarted} />}
    </li>
  );
}

function Readiness({ projectId, stage, onStarted }: { projectId: number; stage: StageRow; onStarted: (runId: number) => void }) {
  const { push } = useToast();
  const [report, setReport] = useState<PreflightReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [accepted, setAccepted] = useState<Set<string>>(new Set());
  const [options, setOptions] = useState<string[]>([]);
  const [starting, setStarting] = useState(false);
  const [tick, setTick] = useState(0);

  useEffect(() => {
    let alive = true;
    preflightStage(projectId, stage.id, options)
      .then((r) => {
        if (!alive) return;
        setReport(r);
        setError(null);
        setAccepted(new Set());
      })
      .catch((e) => alive && setError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [projectId, stage.id, tick, options]);

  const recheck = () => setTick((t) => t + 1);

  const acknowledge = () => {
    acknowledgeExplainrooVersion()
      .then((v) => {
        push("success", `Explainroo ${v} acknowledged.`);
        recheck();
      })
      .catch((e) => push("error", errorMessage(e)));
  };

  const run = () => {
    if (!report) return;
    setStarting(true);
    startStage(projectId, stage.id, options, [...accepted])
      .then((r) => onStarted(r.id))
      .catch((e) => {
        push("error", errorMessage(e));
        recheck();
      })
      .finally(() => setStarting(false));
  };

  if (error) return <ErrorState className="mx-4 mb-4" title="Readiness check failed" message={error} onRetry={recheck} />;
  if (!report) return <Skeleton className="mx-4 mb-4 h-24" />;

  const allAccepted = report.confirmations.every((c) => accepted.has(c.code));

  return (
    <div className="mx-4 mb-4 space-y-3 rounded-lg border border-line bg-raised p-3" aria-label={`${stage.label} readiness`}>
      <div className="flex items-center gap-2 text-sm">
        {report.ready ? (
          <Badge tone="success">Ready</Badge>
        ) : (
          <Badge tone="danger">
            {report.blockers.length} thing{report.blockers.length === 1 ? "" : "s"} to fix
          </Badge>
        )}
        <span className="text-xs text-muted">{report.cost.explanation}</span>
      </div>
      {stage.runnable && stage.options.length > 0 && (
        <fieldset className="space-y-1">
          <legend className="text-xs font-medium">Options</legend>
          {stage.options.map((o) => (
            <label key={o.id} className="flex items-center gap-2 text-xs">
              <input
                type="checkbox"
                className="accent-(--c-accent)"
                checked={options.includes(o.id)}
                onChange={(e) => setOptions((prev) => (e.target.checked ? [...prev, o.id] : prev.filter((x) => x !== o.id)))}
              />
              <span>{o.label}</span>
              <code className="font-mono text-[11px] text-subtle">{o.flag}</code>
            </label>
          ))}
        </fieldset>
      )}
      <ItemList items={report.blockers} kind="blocker" onAcknowledge={acknowledge} />
      <ItemList items={report.warnings} kind="warning" />
      {report.confirmations.length > 0 && (
        <fieldset className="space-y-1.5">
          <legend className="text-xs font-medium">Before running, confirm:</legend>
          {report.confirmations.map((c) => (
            <label key={c.code} className="flex items-start gap-2 text-xs">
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
      <div>
        <div className="text-[11px] text-subtle">Command</div>
        <code className="block font-mono text-[11px] break-all text-muted">{report.command.join(" ")}</code>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="ghost" onClick={recheck}>
          Re-check
        </Button>
        {stage.runnable ? (
          <Button size="sm" variant="primary" icon={<Play size={12} />} loading={starting} disabled={!report.ready || !allAccepted} onClick={run}>
            Run {stage.label}
          </Button>
        ) : (
          <span className="text-xs text-subtle">Running this stage from Studio arrives in a later version.</span>
        )}
      </div>
    </div>
  );
}

function ItemList({ items, kind, onAcknowledge }: { items: PreflightItem[]; kind: "blocker" | "warning"; onAcknowledge?: () => void }) {
  if (items.length === 0) return null;
  return (
    <ul className="space-y-1.5" aria-label={kind === "blocker" ? "Blockers" : "Warnings"}>
      {items.map((i, n) => (
        <li key={`${i.code}-${n}`} className={cn("flex items-start gap-2 text-xs", kind === "blocker" ? "text-danger" : "text-warning")}>
          {kind === "blocker" ? (
            i.code === "paidVoiceBlocked" ? (
              <ShieldAlert size={14} className="mt-px shrink-0" aria-hidden />
            ) : (
              <XCircle size={14} className="mt-px shrink-0" aria-hidden />
            )
          ) : i.code === "externalUnchecked" || i.code === "variants" ? (
            <Info size={14} className="mt-px shrink-0" aria-hidden />
          ) : (
            <AlertTriangle size={14} className="mt-px shrink-0" aria-hidden />
          )}
          <span className="flex-1 text-fg/90">{i.message}</span>
          {i.action === "diagnostics" && (
            <Link to="/diagnostics" className="shrink-0 text-accent hover:underline">
              Open Diagnostics
            </Link>
          )}
          {i.action === "settings" && (
            <Link to="/settings" className="shrink-0 text-accent hover:underline">
              Open Settings
            </Link>
          )}
          {i.action === "acknowledgeVersion" && onAcknowledge && (
            <button type="button" onClick={onAcknowledge} className="shrink-0 text-accent hover:underline">
              Acknowledge
            </button>
          )}
        </li>
      ))}
    </ul>
  );
}

/** Spend Explainroo recorded for this project (read from its history). Never estimated by Studio. */
function SpendLine({ projectId, refreshKey }: { projectId: number; refreshKey: string }) {
  const [spend, setSpend] = useState<Spend | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    getProjectSpend(projectId)
      .then((s) => {
        if (!alive) return;
        setSpend(s);
        setError(null);
      })
      .catch((e) => alive && setError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [projectId, refreshKey]);
  // Always render the line (with a placeholder while loading) so the stage rows never jump down.
  return (
    <div className="border-b border-line px-4 py-2 text-xs text-muted" aria-label="Recorded spend">
      {!spend && !error ? (
        <span className="text-subtle">Reading recorded spend…</span>
      ) : error ? (
        <span>Spend unknown: {error}</span>
      ) : spend && spend.attempts === 0 ? (
        <span>No paid speech or images recorded in this project's Explainroo history.</span>
      ) : (
        spend && (
          <span>
            Recorded spend: <span className="font-medium text-fg">${spend.usd.toFixed(2)}</span> over {spend.attempts} paid attempt{spend.attempts === 1 ? "" : "s"}
            {spend.unknownPrice > 0 && <> · {spend.unknownPrice} with unknown price</>}
            {spend.mayHaveCostUsd > 0 && <> · up to ${spend.mayHaveCostUsd.toFixed(2)} more may have been charged</>}
            {spend.openJobs > 0 && <> · {spend.openJobs} unfinished paid job{spend.openJobs === 1 ? "" : "s"}</>}
          </span>
        )
      )}
    </div>
  );
}
