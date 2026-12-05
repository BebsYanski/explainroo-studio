import { StatusDot, type Tone } from "../../components/ui";
import type { RunRecord, RunStatus } from "../../lib/api";

export const runStatusLabel: Record<RunStatus, string> = {
  running: "Running",
  succeeded: "Succeeded",
  failed: "Failed",
  findings: "Review required",
  cancelled: "Cancelled",
  interrupted: "Interrupted",
  unverified: "Unverified",
};

const tone: Record<RunStatus, Tone> = {
  running: "accent",
  succeeded: "success",
  failed: "danger",
  findings: "warning",
  cancelled: "warning",
  interrupted: "warning",
  unverified: "danger",
};

const taskLabels: Record<string, string> = {
  "diagnostic:output": "Output test",
  "diagnostic:long": "Long task",
  "diagnostic:stubborn": "Stubborn task",
  "diagnostic:fail": "Failing task",
};

const stageNames: Record<string, string> = {
  estimate: "Estimate",
  voice: "Voice",
  check: "Check",
  sheet: "Contact sheet",
  still: "Stills",
  render: "Render",
  verify: "Verify",
};

export function stageLabel(stage: string): string {
  if (stage.startsWith("stage:")) return stageNames[stage.slice(6)] ?? stage.slice(6);
  return taskLabels[stage] ?? stage;
}

export function RunStatusDot({ run }: { run: Pick<RunRecord, "status" | "cancelRequested"> }) {
  const label = run.status === "running" && run.cancelRequested ? "Cancelling…" : runStatusLabel[run.status];
  return <StatusDot tone={tone[run.status]} pulse={run.status === "running"} label={label} />;
}
