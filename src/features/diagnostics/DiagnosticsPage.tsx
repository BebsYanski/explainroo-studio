import { useCallback, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ClipboardCopy,
  FolderOpen,
  MinusCircle,
  RotateCw,
  Stethoscope,
  TerminalSquare,
  Wrench,
  XCircle,
} from "lucide-react";
import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  ErrorState,
  Input,
  LoadingRegion,
  PageHeader,
  Skeleton,
  useToast,
} from "../../components/ui";
import {
  CONFIGURABLE_TOOLS,
  chooseExplainrooFolder,
  credentialSummary,
  chooseToolPath,
  errorMessage,
  getEnvironment,
  runExplainrooDoctor,
  setExplainrooFolder,
  setToolPath,
  type DoctorReport,
  type EnvironmentReport,
  type ToolStatus,
} from "../../lib/api";
import { useAsync } from "../../lib/hooks";
import { formatDuration } from "../../lib/format";
import { cn } from "../../lib/cn";
import { copyText } from "../../lib/clipboard";

const explainrooText = {
  notConfigured: "Location not set",
  folderMissing: "Folder not found",
  notExplainroo: "Not an Explainroo folder",
  found: "Found",
} as const;

function StateIcon({ tool }: { tool: Pick<ToolStatus, "state" | "required"> }) {
  if (tool.state === "ready") return <CheckCircle2 size={18} className="text-success" aria-label="Ready" />;
  if (tool.state === "warning") return <AlertTriangle size={18} className="text-warning" aria-label="Needs attention" />;
  return tool.required ? (
    <XCircle size={18} className="text-danger" aria-label="Missing" />
  ) : (
    <MinusCircle size={18} className="text-subtle" aria-label="Not installed (optional)" />
  );
}

/** Plain-text summary for support or notes. Contains paths and versions, never credentials. */
export function reportText(env: EnvironmentReport, doctor: DoctorReport | null, keys: string[] = []): string {
  const lines = [
    `Explainroo Studio diagnostics (${env.platform})`,
    `Explainroo: ${explainrooText[env.explainroo.state]}${env.explainroo.version ? ` ${env.explainroo.version}` : ""}${env.explainroo.path ? ` at ${env.explainroo.path}` : ""} (tested with ${env.explainroo.testedVersion})`,
    ...env.tools.map(
      (t) => `${t.label}: ${t.state}${t.version ? ` ${t.version}` : ""}${t.path ? ` at ${t.path}` : ""} [${t.source}]`,
    ),
    `Ready to run stages: ${env.readyToRun ? "yes" : "no"}`,
  ];
  if (doctor) {
    lines.push("", `explainroo doctor: ${doctor.ok ? "ok" : "not ok"}${doctor.error ? ` (${doctor.error})` : ""}`);
    for (const c of doctor.checks) lines.push(`  ${c.name}: ${c.info ? "info" : (c.state ?? (c.ok ? "ok" : "problem"))}${c.detail ? ` - ${c.detail}` : ""}`);
  }
  // Provider keys: names and states from Rust, never a value.
  if (keys.length) lines.push("", "Provider keys:", ...keys.map((k) => `  ${k}`));
  return lines.join("\n");
}

export default function DiagnosticsPage() {
  const { push } = useToast();
  const load = useCallback(() => getEnvironment(false), []);
  const { data: loaded, error, loading, reload } = useAsync(load);
  const [override, setOverride] = useState<EnvironmentReport | null>(null);
  const env = override ?? loaded;
  const [busy, setBusy] = useState<string | null>(null);
  const [pathDraft, setPathDraft] = useState("");
  const [doctor, setDoctor] = useState<DoctorReport | null>(null);
  const [doctorBusy, setDoctorBusy] = useState(false);

  const act = (key: string, fn: () => Promise<EnvironmentReport | null>, success?: string) => {
    setBusy(key);
    fn()
      .then((r) => {
        if (r) {
          setOverride(r);
          if (success) push("success", success);
        }
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setBusy(null));
  };

  const recheck = () => act("recheck", () => getEnvironment(true), "Re-checked.");

  const runDoctor = () => {
    setDoctorBusy(true);
    runExplainrooDoctor()
      .then(setDoctor)
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setDoctorBusy(false));
  };

  const copyReport = () => {
    if (!env) return;
    credentialSummary()
      .catch(() => ["(key store state unavailable)"])
      .then((keys) => copyText(reportText(env, doctor, keys)))
      .then((ok) => push(ok ? "success" : "error", ok ? "Report copied." : "Could not copy."));
  };

  return (
    <div className="max-w-4xl">
      <PageHeader
        title="Diagnostics"
        description="What Studio found on this computer. Studio only looks: it never installs anything or changes system settings."
        actions={
          <>
            <Button icon={<ClipboardCopy size={15} />} onClick={copyReport} disabled={!env}>
              Copy report
            </Button>
            <Button icon={<RotateCw size={15} />} loading={busy === "recheck"} onClick={recheck}>
              Re-check
            </Button>
          </>
        }
      />
      {error && !env && <ErrorState title="Could not check the environment" message={error} onRetry={reload} />}
      {loading && !env && !error && (
        <LoadingRegion label="Checking tools">
          <Skeleton className="h-16 rounded-(--radius-card)" />
          <Skeleton className="mt-4 h-40 rounded-(--radius-card)" />
          <Skeleton className="mt-4 h-72 rounded-(--radius-card)" />
        </LoadingRegion>
      )}
      {env && (
        <div className="space-y-4">
          <div
            role="status"
            className={cn(
              "flex items-center gap-3 rounded-(--radius-card) border p-4 text-sm",
              env.readyToRun ? "border-success/30 bg-success-soft" : "border-warning/30 bg-warning-soft",
            )}
          >
            {env.readyToRun ? (
              <CheckCircle2 size={18} className="shrink-0 text-success" aria-hidden />
            ) : (
              <AlertTriangle size={18} className="shrink-0 text-warning" aria-hidden />
            )}
            <span>
              {env.readyToRun
                ? "Everything Explainroo needs was found."
                : `${[env.explainroo.state !== "found", ...env.tools.filter((t) => t.required).map((t) => t.state !== "ready")].filter(Boolean).length} item(s) need attention before Studio can run Explainroo stages.`}
            </span>
            <span className="ml-auto text-xs text-subtle">
              {env.platform} · checked in {formatDuration(env.durationMs)}
            </span>
          </div>

          <Card>
            <CardHeader
              title="Explainroo"
              icon={<TerminalSquare size={16} />}
              description="The production engine. Studio reads its folder and will run it in later versions."
              actions={
                <Button size="sm" icon={<FolderOpen size={14} />} loading={busy === "folder"} onClick={() => act("folder", chooseExplainrooFolder, "Explainroo folder saved.")}>
                  Choose folder…
                </Button>
              }
            />
            <CardBody className="space-y-3 text-sm">
              <div className="flex flex-wrap items-center gap-2">
                <span className={cn("font-medium", env.explainroo.state === "found" ? "text-success" : "text-warning")}>
                  {explainrooText[env.explainroo.state]}
                </span>
                {env.explainroo.version && <span className="text-muted">version {env.explainroo.version}</span>}
                {env.explainroo.versionMatches === true && <Badge tone="success">Tested version</Badge>}
                {env.explainroo.versionMatches === false && (
                  <Badge tone="warning" title={`Studio was tested with ${env.explainroo.testedVersion}`}>
                    Untested version (tested with {env.explainroo.testedVersion})
                  </Badge>
                )}
                {env.explainroo.nodeRequirement && <span className="text-xs text-subtle">needs Node {env.explainroo.nodeRequirement}</span>}
              </div>
              {env.explainroo.path && <div className="font-mono text-xs break-all text-muted">{env.explainroo.path}</div>}
              {env.explainroo.detail && <div className="text-xs text-subtle">{env.explainroo.detail}</div>}
              {env.explainroo.remedy && <Remedy text={env.explainroo.remedy} />}
              {env.explainroo.suggestion && (
                <div className="flex flex-wrap items-center gap-2 rounded-md border border-line bg-raised p-2.5">
                  <span className="text-xs text-muted">Found Explainroo at</span>
                  <span className="font-mono text-xs break-all">{env.explainroo.suggestion}</span>
                  <Button
                    size="sm"
                    variant="primary"
                    className="ml-auto"
                    loading={busy === "suggest"}
                    onClick={() => act("suggest", () => setExplainrooFolder(env.explainroo.suggestion!), "Explainroo folder saved.")}
                  >
                    Use this folder
                  </Button>
                </div>
              )}
              <form
                className="flex gap-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (pathDraft.trim()) act("typed", () => setExplainrooFolder(pathDraft), "Explainroo folder saved.");
                }}
              >
                <label htmlFor="explainroo-path" className="sr-only">
                  Explainroo folder path
                </label>
                <Input
                  id="explainroo-path"
                  value={pathDraft}
                  onChange={(e) => setPathDraft(e.target.value)}
                  placeholder="or paste a folder path"
                  className="flex-1 font-mono text-xs"
                  spellCheck={false}
                />
                <Button type="submit" loading={busy === "typed"} disabled={!pathDraft.trim()}>
                  Save
                </Button>
              </form>
            </CardBody>
          </Card>

          <Card>
            <CardHeader title="Tools" icon={<Wrench size={16} />} description="Detected paths are proposals: confirm them, or choose your own." />
            <ul className="divide-y divide-line">
              {env.tools.map((t) => (
                <ToolRow key={t.id} tool={t} busy={busy} act={act} />
              ))}
            </ul>
          </Card>

          <Card>
            <CardHeader
              title="Explainroo doctor"
              icon={<Stethoscope size={16} />}
              description="Runs `explainroo doctor --json` with the Node above. It only checks tools and models; it downloads nothing and changes nothing."
              actions={
                <Button
                  size="sm"
                  variant="primary"
                  loading={doctorBusy}
                  disabled={env.explainroo.state !== "found" || !env.tools.some((t) => t.id === "node" && t.state === "ready")}
                  onClick={runDoctor}
                >
                  {doctorBusy ? "Running…" : "Run doctor"}
                </Button>
              }
            />
            <CardBody>
              {!doctor && !doctorBusy && <p className="text-sm text-muted">Not run yet in this session.</p>}
              {doctor && <DoctorResult report={doctor} />}
            </CardBody>
          </Card>
        </div>
      )}
    </div>
  );
}

function Remedy({ text }: { text: string }) {
  return (
    <div className="rounded-md border border-line bg-raised p-2.5 text-xs text-muted">
      <span className="font-medium text-fg">How to fix: </span>
      {text}
    </div>
  );
}

function ToolRow({
  tool: t,
  busy,
  act,
}: {
  tool: ToolStatus;
  busy: string | null;
  act: (key: string, fn: () => Promise<EnvironmentReport | null>, success?: string) => void;
}) {
  const configurable = (CONFIGURABLE_TOOLS as readonly string[]).includes(t.id);
  return (
    <li className="px-4 py-3" aria-label={t.label}>
      <div className="flex flex-wrap items-start gap-3">
        <span className="mt-0.5">
          <StateIcon tool={t} />
        </span>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm font-medium">{t.label}</span>
            {t.version && <span className="text-xs text-muted">{t.version}</span>}
            {t.source === "configured" && <Badge tone="accent">Chosen in Studio</Badge>}
            {t.source === "detected" && t.state === "ready" && <Badge>Detected</Badge>}
            {!t.required && <Badge>Optional</Badge>}
          </div>
          <div className="text-xs text-subtle">{t.purpose}</div>
          {t.path && <div className="mt-1 font-mono text-xs break-all text-muted">{t.path}</div>}
          <div className="mt-1 text-xs text-muted">{t.detail}</div>
        </div>
        {configurable && (
          <div className="flex shrink-0 flex-wrap gap-1.5">
            {t.source === "detected" && t.state === "ready" && t.path && (
              <Button size="sm" variant="primary" loading={busy === `confirm-${t.id}`} onClick={() => act(`confirm-${t.id}`, () => setToolPath(t.id, t.path), `${t.label} confirmed.`)}>
                Confirm
              </Button>
            )}
            <Button size="sm" loading={busy === `choose-${t.id}`} onClick={() => act(`choose-${t.id}`, () => chooseToolPath(t.id), `${t.label} saved.`)}>
              Choose…
            </Button>
            {t.source === "configured" && (
              <Button size="sm" variant="ghost" loading={busy === `clear-${t.id}`} onClick={() => act(`clear-${t.id}`, () => setToolPath(t.id, null), "Using detection again.")}>
                Use detection
              </Button>
            )}
          </div>
        )}
      </div>
      {t.remedy && (
        <div className="mt-2 ml-8">
          <Remedy text={t.remedy} />
        </div>
      )}
      {t.candidates.length > 1 && (
        <details className="mt-2 ml-8 text-xs">
          <summary className="cursor-pointer text-muted hover:text-fg">{t.candidates.length} copies found</summary>
          <ul className="mt-1.5 divide-y divide-line rounded-md border border-line">
            {t.candidates.map((c) => (
              <li key={c.path} className="flex flex-wrap items-center gap-2 px-2.5 py-1.5">
                <span className={cn("w-16 shrink-0 tabular-nums", c.meetsRequirement ? "text-fg" : "text-subtle line-through")}>
                  {c.version ?? "?"}
                </span>
                <span className="min-w-0 flex-1 font-mono break-all text-muted">{c.path}</span>
                <span className="text-subtle">{c.label}</span>
                {c.meetsRequirement && c.path !== t.path && (
                  <Button size="sm" variant="ghost" loading={busy === `pick-${c.path}`} onClick={() => act(`pick-${c.path}`, () => setToolPath(t.id, c.path), `Using Node ${c.version}.`)}>
                    Use this
                  </Button>
                )}
                {c.path === t.path && <Badge tone="success">In use</Badge>}
              </li>
            ))}
          </ul>
        </details>
      )}
    </li>
  );
}

function DoctorResult({ report }: { report: DoctorReport }) {
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-2 text-sm">
        {report.error ? (
          <Badge tone="danger">Could not read doctor's answer</Badge>
        ) : report.ok ? (
          <Badge tone="success">All checks passed</Badge>
        ) : (
          <Badge tone="warning">Some checks need attention</Badge>
        )}
        <span className="text-xs text-subtle">
          {formatDuration(report.durationMs)}
          {report.exitCode != null && ` · exit code ${report.exitCode}`}
        </span>
      </div>
      {report.error && <ErrorState title="doctor did not give a usable result" message={report.error} />}
      {report.checks.length > 0 && (
        <ul className="divide-y divide-line rounded-lg border border-line" aria-label="Doctor checks">
          {report.checks.map((c) => (
            <li key={c.name} className="grid grid-cols-[9rem_6.5rem_1fr] gap-3 px-3 py-2 text-xs">
              <span className="font-medium">{c.name}</span>
              <span>
                {c.info ? (
                  <Badge tone="info">info</Badge>
                ) : (
                  <Badge tone={c.ok ? (c.state === "not needed" ? "neutral" : "success") : "danger"}>{c.state ?? (c.ok ? "ok" : "problem")}</Badge>
                )}
              </span>
              <span className="break-words text-muted">{c.detail}</span>
            </li>
          ))}
        </ul>
      )}
      <p className="font-mono text-[11px] break-all text-subtle">$ {report.command.join(" ")}</p>
    </div>
  );
}
