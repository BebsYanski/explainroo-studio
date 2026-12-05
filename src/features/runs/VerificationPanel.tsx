import { CheckCircle2, XCircle } from "lucide-react";
import { Badge, type Tone } from "../../components/ui";
import type { Finding, RunResult } from "../../lib/api";
import { cn } from "../../lib/cn";

const levelTone: Record<string, Tone> = { error: "danger", warn: "warning", hint: "info" };
const levelLabel: Record<string, string> = { error: "Error", warn: "Warning", hint: "Hint" };
const order = ["error", "warn", "hint"];

function where(f: Finding): string {
  const parts = [f.scene, f.t != null ? `${f.t}s` : null].filter(Boolean);
  return parts.length ? parts.join(" @ ") : "whole video";
}

/** How Studio verified a stage run, and any findings (check issues, verify warnings). */
export function VerificationPanel({ result }: { result: RunResult }) {
  const checks = result.checks ?? [];
  // Errors first, then warnings, then hints; unknown levels last.
  const rank = (level: string) => (order.includes(level) ? order.indexOf(level) : order.length);
  const findings = [...(result.findings ?? [])].sort((a, b) => rank(a.level) - rank(b.level));
  if (checks.length === 0 && findings.length === 0) return null;
  const counts = order.map((l) => [l, findings.filter((f) => f.level === l).length] as const).filter(([, n]) => n > 0);

  return (
    <div className="space-y-3 border-t border-line bg-surface px-3 py-2.5">
      {checks.length > 0 && (
        <div>
          <h4 className="mb-1 text-[11px] font-medium text-subtle uppercase">How Studio verified this run</h4>
          <ul className="space-y-0.5" aria-label="Verification checks">
            {checks.map((c) => (
              <li key={c.name} className="flex items-start gap-2 text-xs">
                {c.passed ? (
                  <CheckCircle2 size={13} className="mt-0.5 shrink-0 text-success" aria-label="passed" />
                ) : (
                  <XCircle size={13} className="mt-0.5 shrink-0 text-danger" aria-label="failed" />
                )}
                <span className="font-medium">{c.name}</span>
                <span className="text-muted">{c.detail}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {findings.length > 0 && (
        <div>
          <div className="mb-1 flex flex-wrap items-center gap-2">
            <h4 className="text-[11px] font-medium text-subtle uppercase">Findings</h4>
            {counts.map(([l, n]) => (
              <Badge key={l} tone={levelTone[l] ?? "neutral"}>
                {n} {levelLabel[l]?.toLowerCase() ?? l}
                {n === 1 ? "" : "s"}
              </Badge>
            ))}
          </div>
          <ul className="divide-y divide-line rounded-md border border-line" aria-label="Findings">
            {findings.map((f, i) => (
              <li key={i} className="grid grid-cols-[4.5rem_9rem_1fr] gap-2 px-2.5 py-1.5 text-xs">
                <Badge tone={levelTone[f.level] ?? "neutral"} className="justify-self-start">
                  {levelLabel[f.level] ?? f.level}
                </Badge>
                <span className={cn("truncate font-mono text-[11px] text-muted")} title={where(f)}>
                  {where(f)}
                </span>
                <span className="break-words">{f.message}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
