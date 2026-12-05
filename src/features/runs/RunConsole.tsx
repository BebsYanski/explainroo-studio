import { useLayoutEffect, useRef, useState } from "react";
import { ArrowDownToLine, Copy, Download, Square } from "lucide-react";
import { Button, ErrorState, useToast } from "../../components/ui";
import { cancelRun, errorMessage, saveRunLog, type OutputLine } from "../../lib/api";
import { formatDuration, parseDbTime } from "../../lib/format";
import { cn } from "../../lib/cn";
import { copyText } from "../../lib/clipboard";
import { useRunOutput, useTicker } from "./hooks";
import { RunStatusDot, stageLabel } from "./labels";
import { VerificationPanel } from "./VerificationPanel";

/**
 * Colour by meaning, not by stream: Explainroo writes its normal progress to stderr, so stderr
 * alone is not a warning. Studio's own lines are blue; lines that read as errors or warnings
 * are red or amber.
 */
export function lineClass(l: OutputLine): string {
  if (l.stream === "studio") return "text-info";
  if (/^\s*(error\b|fatal\b|✗)/i.test(l.text)) return "text-danger";
  if (/^\s*(warn(ing)?\b|!)/i.test(l.text)) return "text-warning";
  return l.stream === "stderr" ? "text-fg/85" : "text-fg";
}

/** Live console for one run: status, elapsed time, exit code, output, copy and cancel. */
export function RunConsole({ runId }: { runId: number }) {
  const { run, lines, truncated, error } = useRunOutput(runId);
  const { push } = useToast();
  const [cancelling, setCancelling] = useState(false);
  const [follow, setFollow] = useState(true);
  const body = useRef<HTMLDivElement>(null);
  const running = run?.status === "running";
  const now = useTicker(running);

  // `cancelling` only matters while the Cancel button is shown, i.e. while the run is running.
  // Keep the newest line in view while following; stop following when the user scrolls up.
  useLayoutEffect(() => {
    if (follow && body.current) body.current.scrollTop = body.current.scrollHeight;
  }, [lines, follow]);

  if (error) return <ErrorState title="Could not load this run" message={error} />;
  if (!run) return <div className="h-48 animate-pulse rounded-lg bg-hover" aria-hidden />;

  const started = parseDbTime(run.startedAt);
  const elapsed = running && started ? now - started.getTime() : run.durationMs;

  const cancel = () => {
    setCancelling(true);
    cancelRun(run.id).catch((e) => {
      setCancelling(false);
      push("error", errorMessage(e));
    });
  };

  const save = () => {
    saveRunLog(run.id)
      .then((path) => path && push("success", `Log saved to ${path}`))
      .catch((e) => push("error", errorMessage(e)));
  };

  const copy = () => {
    const text = lines.map((l) => (l.stream === "stdout" ? l.text : `[${l.stream}] ${l.text}`)).join("\n");
    copyText(text).then((ok) => push(ok ? "success" : "error", ok ? "Output copied." : "Could not copy the output."));
  };

  return (
    <section aria-label={`Run ${run.id}`} className="overflow-hidden rounded-lg border border-line bg-canvas">
      <header className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-line bg-surface px-3 py-2">
        <div className="flex min-w-0 items-center gap-2">
          <span className="truncate text-sm font-medium">{stageLabel(run.stage)}</span>
          <span className="text-xs text-subtle">#{run.id}</span>
        </div>
        <RunStatusDot run={run} />
        <span className="text-xs text-muted tabular-nums" title="Elapsed time">
          {formatDuration(elapsed)}
        </span>
        {run.exitCode != null && <span className="text-xs text-muted">exit code {run.exitCode}</span>}
        <div className="ml-auto flex items-center gap-1.5">
          <Button size="sm" variant="ghost" icon={<Copy size={13} />} onClick={copy} disabled={lines.length === 0}>
            Copy
          </Button>
          <Button
            size="sm"
            variant="ghost"
            icon={<Download size={13} />}
            onClick={save}
            disabled={running}
            title={running ? "Available when the run has finished" : "Save the full log to a file"}
          >
            Save log…
          </Button>
          {running && (
            <Button
              size="sm"
              variant="danger"
              icon={<Square size={12} />}
              loading={cancelling || run.cancelRequested}
              onClick={cancel}
            >
              {cancelling || run.cancelRequested ? "Cancelling…" : "Cancel"}
            </Button>
          )}
        </div>
      </header>
      <div className="relative">
        <div
          ref={body}
          role="log"
          aria-label="Run output"
          tabIndex={0}
          onScroll={(e) => {
            const el = e.currentTarget;
            setFollow(el.scrollHeight - el.scrollTop - el.clientHeight < 24);
          }}
          className="h-72 overflow-auto px-3 py-2 font-mono text-xs leading-5"
        >
          {truncated && (
            <div className="text-subtle">… earlier output is not shown here (it is kept in the run's log file where the size limit allows)</div>
          )}
          {lines.length === 0 && <div className="text-subtle">{running ? "Waiting for output…" : "No output."}</div>}
          {lines.map((l) => (
            <div key={l.seq} className={cn("break-all whitespace-pre-wrap", lineClass(l))} data-stream={l.stream}>
              {l.text || " "}
            </div>
          ))}
        </div>
        {!follow && (
          <Button
            size="sm"
            className="absolute right-3 bottom-2 shadow-(--shadow-overlay)"
            icon={<ArrowDownToLine size={13} />}
            onClick={() => setFollow(true)}
          >
            Jump to latest
          </Button>
        )}
      </div>
      {run.result && !running && <VerificationPanel result={run.result} />}
      {run.summary && !running && (
        <footer className="border-t border-line bg-surface px-3 py-1.5 text-xs text-muted">{run.summary}</footer>
      )}
    </section>
  );
}
