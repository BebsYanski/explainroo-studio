import { useCallback, useEffect, useId, useState } from "react";
import { Link } from "react-router-dom";
import { AudioLines, Copy, KeyRound, LockKeyhole, RefreshCw, ShieldAlert, Terminal, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  ConfirmDialog,
  Dialog,
  ErrorState,
  Field,
  Input,
  PageHeader,
  Skeleton,
  useToast,
  type Tone,
} from "../../components/ui";
import { copyText } from "../../lib/clipboard";
import {
  checkProviderKey,
  errorMessage,
  getProviders,
  listProviderVoices,
  removeProviderKey,
  saveProviderKey,
  type KeyReply,
  type KeyRow,
  type ProviderService,
  type ProviderVoice,
  type ProvidersView,
} from "../../lib/api";

/** What a key row looks like to the owner. Values never come back from Rust; only states. */
export function keyStatus(row: KeyRow | undefined): { label: string; tone: Tone; detail: string | null } {
  if (!row || row.state === "notSet") return { label: "Not set", tone: "neutral", detail: null };
  if (row.state === "savedNoRecord") return { label: "Saved, not checked", tone: "warning", detail: "Saved in your key store, but no check is recorded. Use Check now." };
  const m = row.meta;
  if (m.checkResult === "ok") return { label: "Saved and checked", tone: "success", detail: `Checked ${m.checkedAt ?? m.savedAt}` };
  if (m.checkResult === "refused") return { label: "Refused", tone: "danger", detail: `The provider refused this key on ${m.checkedAt ?? "the last check"}. Replace it or remove it.` };
  return { label: "Saved, not checked", tone: "warning", detail: `Saved ${m.savedAt} without a check because the provider could not be reached.` };
}

function useProviders() {
  const [view, setView] = useState<ProvidersView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const reload = useCallback(() => {
    getProviders()
      .then((v) => {
        setView(v);
        setError(null);
      })
      .catch((e) => setError(errorMessage(e)));
  }, []);
  useEffect(reload, [reload]);
  return { view, error, reload };
}

function KeyDialog({
  service,
  replacing,
  onClose,
  onSaved,
}: {
  service: ProviderService;
  replacing: boolean;
  onClose: () => void;
  onSaved: (reply: KeyReply) => void;
}) {
  const inputId = useId();
  // The key lives only here, only while the dialog is open.
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [reply, setReply] = useState<KeyReply | null>(null);

  const close = () => {
    setKey("");
    onClose();
  };
  const submit = (saveUntested: boolean) => {
    if (!key.trim() || busy) return;
    setBusy(true);
    saveProviderKey(service.id, key, saveUntested)
      .then((r) => {
        if (r.outcome === "saved") {
          setKey("");
          onSaved(r);
        } else {
          setReply(r);
          // A refused key is wrong: clear it. An unreachable provider keeps it for "Save without checking".
          if (r.outcome !== "unreachable") setKey("");
        }
      })
      .catch((e) => {
        setKey("");
        setReply({ outcome: "failed", message: errorMessage(e), saved: null });
      })
      .finally(() => setBusy(false));
  };
  const voice = service.uses.find((u) => u.step === "voice") ?? service.uses[0];

  return (
    <Dialog
      open
      onClose={close}
      title={`${replacing ? "Replace" : "Add"} ${service.name} key`}
      description="Studio checks the key for free (it lists the voices your key can use) and keeps it only if the check passes. It is stored in your operating system's key store, never in a file or Studio's database."
      footer={
        <>
          <Button variant="ghost" onClick={close}>
            Cancel
          </Button>
          {reply?.outcome === "unreachable" && (
            <Button variant="secondary" loading={busy} onClick={() => submit(true)}>
              Save without checking
            </Button>
          )}
          <Button variant="primary" loading={busy} disabled={!key.trim()} onClick={() => submit(false)}>
            Check and save
          </Button>
        </>
      }
    >
      <form
        className="space-y-3"
        onSubmit={(e) => {
          e.preventDefault();
          submit(false);
        }}
      >
        <Field label={`${service.name} API key`} htmlFor={inputId} hint={replacing ? "Your current key stays until the new one passes its check." : undefined}>
          <Input
            id={inputId}
            type="password"
            autoComplete="off"
            spellCheck={false}
            autoCapitalize="off"
            value={key}
            onChange={(e) => setKey(e.target.value)}
            placeholder="Paste the key"
            autoFocus
          />
        </Field>
        {voice?.cost && <p className="text-xs text-muted">Cost: {voice.cost} Checking the key costs nothing.</p>}
        {reply && (
          <p role="alert" className={reply.outcome === "unreachable" ? "text-xs text-warning" : "text-xs text-danger"}>
            {reply.message}
          </p>
        )}
      </form>
    </Dialog>
  );
}

/** The setting to paste into a project's video.json (Studio does not edit projects on its own). */
export function voiceSetting(provider: string, id: string): string {
  return `"voice": { "provider": "${provider}", "id": "${id}" }`;
}

function VoicesDialog({ service, onClose }: { service: ProviderService; onClose: () => void }) {
  const { push } = useToast();
  const [voices, setVoices] = useState<ProviderVoice[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    listProviderVoices(service.id)
      .then(setVoices)
      .catch((e) => setError(errorMessage(e)));
  }, [service.id]);
  return (
    <Dialog
      open
      wide
      onClose={onClose}
      title={`${service.name} voices`}
      description="The voices your key may use. Listing them is free. To use one, copy its setting and paste it into the project's video.json on the Files page (Studio backs the file up before saving)."
      footer={
        <Button variant="ghost" onClick={onClose}>
          Close
        </Button>
      }
    >
      {error && <p role="alert" className="text-xs text-danger">{error}</p>}
      {!voices && !error && <Skeleton className="h-24" />}
      {voices && voices.length === 0 && <p className="text-xs text-muted">No voices came back.</p>}
      {voices && voices.length > 0 && (
        <ul aria-label="Voices" className="max-h-80 divide-y divide-line overflow-y-auto rounded-md border border-line">
          {voices.map((v) => (
            <li key={v.id} className="flex items-center justify-between gap-3 px-3 py-2 text-sm">
              <div className="min-w-0">
                <div className="font-medium">{v.name}</div>
                <div className="truncate text-xs text-subtle">
                  <span className="font-mono">{v.id}</span>
                  {v.labels.length > 0 && <> · {v.labels.join(", ")}</>}
                </div>
              </div>
              <Button
                size="sm"
                variant="ghost"
                icon={<Copy size={13} />}
                aria-label={`Copy the voice setting for ${v.name}`}
                onClick={() =>
                  copyText(voiceSetting(service.id, v.id)).then((ok) => push(ok ? "success" : "error", ok ? `Voice setting for ${v.name} copied.` : "Could not copy."))
                }
              >
                Copy setting
              </Button>
            </li>
          ))}
        </ul>
      )}
    </Dialog>
  );
}

function ServiceCard({
  service,
  row,
  storeAvailable,
  onChanged,
}: {
  service: ProviderService;
  row: KeyRow | undefined;
  storeAvailable: boolean;
  onChanged: () => void;
}) {
  const { push } = useToast();
  const [dialog, setDialog] = useState(false);
  const [voicesOpen, setVoicesOpen] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [busy, setBusy] = useState<"check" | "remove" | null>(null);
  const status = keyStatus(row);
  const saved = !!row && row.state !== "notSet";
  const use = service.uses.find((u) => u.step === "voice") ?? service.uses[0];

  const check = () => {
    setBusy("check");
    checkProviderKey(service.id)
      .then((r) => push(r.outcome === "saved" ? "success" : r.outcome === "refused" ? "error" : "info", r.message))
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => {
        setBusy(null);
        onChanged();
      });
  };
  const remove = () => {
    setBusy("remove");
    removeProviderKey(service.id)
      .then(() => push("success", `${service.name} key removed from your key store.`))
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => {
        setBusy(null);
        setConfirmRemove(false);
        onChanged();
      });
  };

  return (
    <Card>
      <CardHeader
        title={service.name}
        icon={<KeyRound size={16} />}
        description={service.about ?? undefined}
        actions={<Badge tone={status.tone}>{status.label}</Badge>}
      />
      <CardBody className="space-y-3">
        <dl className="grid gap-x-4 gap-y-1 text-xs sm:grid-cols-[8rem_1fr]">
          {use?.cost && (
            <>
              <dt className="text-subtle">Cost</dt>
              <dd className="text-muted">{use.cost}</dd>
            </>
          )}
          {use?.dataLeaves && (
            <>
              <dt className="text-subtle">What leaves</dt>
              <dd className="text-muted">{use.dataLeaves}</dd>
            </>
          )}
          <dt className="text-subtle">Variable</dt>
          <dd className="font-mono text-muted">{row?.env ?? service.env[0]}</dd>
        </dl>
        {status.detail && <p className="text-xs text-muted">{status.detail}</p>}
        {service.explainrooHasKey && (
          <p className="rounded-md border border-line bg-surface px-3 py-2 text-xs text-muted">
            Explainroo also has its own {service.name} key (in its settings file).{" "}
            {service.id === "elevenlabs"
              ? "Runs started in Studio never use it: they use only the key saved here. Runs in a terminal keep using Explainroo's own key. Studio never reads or changes that file."
              : "Runs in a terminal use it. Studio never reads or changes that file."}
          </p>
        )}
        <div className="flex flex-wrap gap-2">
          <Button size="sm" variant="primary" icon={<KeyRound size={14} />} disabled={!storeAvailable} onClick={() => setDialog(true)}>
            {saved ? "Replace key" : "Add key"}
          </Button>
          {saved && (
            <>
              <Button size="sm" variant="secondary" icon={<RefreshCw size={14} />} loading={busy === "check"} onClick={check}>
                Check now
              </Button>
              <Button size="sm" variant="secondary" icon={<AudioLines size={14} />} onClick={() => setVoicesOpen(true)}>
                Voices
              </Button>
              <Button size="sm" variant="ghost" icon={<Trash2 size={14} />} onClick={() => setConfirmRemove(true)}>
                Remove
              </Button>
            </>
          )}
        </div>
      </CardBody>
      {voicesOpen && <VoicesDialog service={service} onClose={() => setVoicesOpen(false)} />}
      {dialog && (
        <KeyDialog
          service={service}
          replacing={saved}
          onClose={() => setDialog(false)}
          onSaved={(r) => {
            setDialog(false);
            push("success", r.message);
            if (r.saved?.warning) push("info", r.saved.warning);
            onChanged();
          }}
        />
      )}
      <ConfirmDialog
        open={confirmRemove}
        danger
        busy={busy === "remove"}
        title={`Remove the ${service.name} key?`}
        description={`The key is deleted from your operating system's key store. Explainroo's own key file is not touched${service.explainrooHasKey ? ", so terminal runs keep using Explainroo's own key" : ""}. You can add a key again at any time.`}
        confirmLabel="Remove key"
        onConfirm={remove}
        onCancel={() => setConfirmRemove(false)}
      />
    </Card>
  );
}

export default function ProvidersPage() {
  const { view, error, reload } = useProviders();
  const services = view?.catalogue?.services ?? [];
  const storable = services.filter((s) => s.storable);
  const others = services.filter((s) => !s.storable && !s.free);
  // Keys Studio keeps whose service the installed Explainroo no longer lists still appear.
  const orphanRows = (view?.keys ?? []).filter((k) => k.state !== "notSet" && !storable.some((s) => s.id === k.providerId));

  return (
    <div className="max-w-3xl">
      <PageHeader
        title="Provider keys"
        description="Keys for paid services, kept in your operating system's key store; Studio never saves a key in plain text. Saving a key never spends money. A saved ElevenLabs key is passed only to a run that uses an ElevenLabs voice, after you have allowed paid voices and confirmed that run, and only when Explainroo can be kept from reading its own key files."
        actions={
          <Button size="sm" variant="ghost" icon={<RefreshCw size={14} />} onClick={reload}>
            Refresh
          </Button>
        }
      />
      {error && <ErrorState message={error} onRetry={reload} />}
      {!view && !error && <Skeleton className="h-40" />}
      {view && (
        <div className="space-y-4">
          {!view.store.available && (
            <div role="alert" className="flex gap-3 rounded-lg border border-warning/40 bg-warning-soft px-4 py-3 text-sm">
              <LockKeyhole size={18} className="mt-0.5 shrink-0 text-warning" aria-hidden />
              <div>
                <div className="font-medium">No key can be saved right now</div>
                <div className="text-xs text-muted">{view.store.message}</div>
              </div>
            </div>
          )}
          {view.keysError && (
            <div role="alert" className="rounded-lg border border-warning/40 bg-warning-soft px-4 py-3 text-xs">
              {view.keysError}
            </div>
          )}
          {view.catalogueError && (
            <div role="alert" className="flex gap-3 rounded-lg border border-line bg-surface px-4 py-3 text-sm">
              <ShieldAlert size={18} className="mt-0.5 shrink-0 text-warning" aria-hidden />
              <div>
                <div className="font-medium">Explainroo's services could not be listed</div>
                <div className="text-xs text-muted">
                  {view.catalogueError}{" "}
                  <Link to="/diagnostics" className="text-accent hover:underline">
                    Open Diagnostics
                  </Link>
                </div>
              </div>
            </div>
          )}
          {view.catalogue && view.catalogue.skipped > 0 && (
            <p className="text-xs text-muted">{view.catalogue.skipped} entries in Explainroo's service list could not be read and are not shown.</p>
          )}

          {storable.map((s) => (
            <ServiceCard
              key={s.id}
              service={s}
              row={view.keys.find((k) => k.providerId === s.id)}
              storeAvailable={view.store.available}
              onChanged={reload}
            />
          ))}

          {orphanRows.map((k) => (
            <Card key={k.env}>
              <CardHeader title={k.providerId || k.env} icon={<KeyRound size={16} />} actions={<Badge tone="warning">{keyStatus(k).label}</Badge>} />
              <CardBody className="text-xs text-muted">
                Studio keeps a key in <span className="font-mono">{k.env}</span>, but the installed Explainroo does not list this service now. It is not used anywhere.
              </CardBody>
            </Card>
          ))}

          {others.length > 0 && (
            <Card>
              <CardHeader
                title="Other services"
                icon={<Terminal size={16} />}
                description="Studio cannot keep keys for these yet. Set them up with Explainroo in a terminal if you need them."
              />
              <ul className="divide-y divide-line">
                {others.map((s) => (
                  <li key={s.id} className="flex flex-wrap items-center justify-between gap-2 px-4 py-2 text-sm">
                    <div>
                      <span className="font-medium">{s.name}</span>{" "}
                      <span className="text-xs text-subtle">{s.uses.map((u) => u.step).join(", ")}</span>
                      {s.status !== "available" && <span className="ml-2 text-xs text-subtle">({s.status})</span>}
                    </div>
                    <div className="flex items-center gap-2">
                      {s.explainrooHasKey && <Badge tone="info">Explainroo has a key</Badge>}
                      <code className="rounded bg-surface px-1.5 py-0.5 text-xs text-muted">
                        {s.login === "oauth" ? `explainroo connect ${s.id} (browser sign-in)` : `explainroo connect ${s.id}`}
                      </code>
                    </div>
                  </li>
                ))}
              </ul>
            </Card>
          )}
        </div>
      )}
    </div>
  );
}
