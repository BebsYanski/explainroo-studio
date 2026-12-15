import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { CircleDollarSign, KeyRound, Keyboard, Monitor, Moon, Palette, Sun, TerminalSquare } from "lucide-react";
import { Card, CardBody, CardHeader, ConfirmDialog, Kbd, PageHeader, Segmented, modKey, useToast } from "../../components/ui";
import { errorMessage, getSettings, setSetting } from "../../lib/api";
import { useTheme, type Theme } from "../../lib/theme";

export const shortcuts: [string, string][] = [
  [`${modKey}+B`, "Collapse or expand the sidebar"],
  [`${modKey}+K`, "Search projects"],
  [`${modKey}+,`, "Open settings"],
  ["Esc", "Close a dialog or cancel renaming"],
];

export default function SettingsPage() {
  const { theme, setTheme } = useTheme();
  const { push } = useToast();
  const [paidAllowed, setPaidAllowed] = useState<boolean | null>(null);
  const [confirmPaid, setConfirmPaid] = useState(false);

  useEffect(() => {
    getSettings()
      .then((s) => setPaidAllowed(s["allow_paid_voice"] === "true"))
      .catch((e) => push("error", errorMessage(e)));
  }, [push]);

  const savePaid = (allowed: boolean) => {
    setSetting("allow_paid_voice", String(allowed))
      .then(() => {
        setPaidAllowed(allowed);
        push(allowed ? "info" : "success", allowed ? "Paid voices allowed. Each run that could buy speech will still ask you first." : "Paid voices blocked.");
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setConfirmPaid(false));
  };
  return (
    <div className="max-w-3xl">
      <PageHeader title="Settings" description="Stored locally in Studio's database." />
      <div className="space-y-4">
        <Card>
          <CardHeader title="Appearance" icon={<Palette size={16} />} />
          <CardBody className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <div className="text-sm font-medium">Theme</div>
              <div className="text-xs text-muted">Dark is the default.</div>
            </div>
            <Segmented<Theme>
              label="Theme"
              value={theme}
              onChange={setTheme}
              options={[
                { id: "dark", label: <><Moon size={13} aria-hidden /> Dark</> },
                { id: "light", label: <><Sun size={13} aria-hidden /> Light</> },
                { id: "system", label: <><Monitor size={13} aria-hidden /> System</> },
              ]}
            />
          </CardBody>
        </Card>

        <Card>
          <CardHeader
            title="Paid voices"
            icon={<CircleDollarSign size={16} />}
            description="Projects with an ElevenLabs or Cartesia voice can buy speech whenever narration is missing. Free voices (Kokoro, recordings) are never affected."
          />
          <CardBody className="flex flex-wrap items-center justify-between gap-3">
            <div className="max-w-md text-xs text-muted">
              {paidAllowed
                ? "Allowed: every run that could buy speech asks you to confirm first."
                : "Blocked: Studio refuses to run any stage that could buy speech. This is the safe default."}
            </div>
            {paidAllowed !== null && (
              <Segmented<"blocked" | "allowed">
                label="Paid voices"
                value={paidAllowed ? "allowed" : "blocked"}
                onChange={(v) => (v === "allowed" ? setConfirmPaid(true) : savePaid(false))}
                options={[
                  { id: "blocked", label: "Blocked" },
                  { id: "allowed", label: "Allowed with confirmation" },
                ]}
              />
            )}
          </CardBody>
        </Card>
        <ConfirmDialog
          open={confirmPaid}
          title="Allow paid voices?"
          description="Stages that make missing narration (Voice, Check, Contact sheet, Stills, Render) may then buy speech from your provider. Studio will still ask you to confirm each such run, and it cannot show prices. You can block paid voices again at any time."
          confirmLabel="Allow paid voices"
          onConfirm={() => savePaid(true)}
          onCancel={() => setConfirmPaid(false)}
        />

        <Card>
          <CardHeader
            title="Provider keys"
            icon={<KeyRound size={16} />}
            description="Keys for ElevenLabs and Cartesia, kept in your operating system's key store (never in plain text). A key never allows spending on its own: paid voices stay blocked, or confirmed per run, as set above."
            actions={
              <Link to="/settings/providers" className="text-xs text-accent hover:underline">
                Manage keys
              </Link>
            }
          />
        </Card>

        <Card>
          <CardHeader
            title="Explainroo and tools"
            icon={<TerminalSquare size={16} />}
            description="The Explainroo folder, Node.js, FFmpeg and Chrome are found and chosen on the Diagnostics page."
            actions={
              <Link to="/diagnostics" className="text-xs text-accent hover:underline">
                Open Diagnostics
              </Link>
            }
          />
        </Card>

        <Card>
          <CardHeader title="Keyboard shortcuts" icon={<Keyboard size={16} />} />
          <ul className="divide-y divide-line">
            {shortcuts.map(([keys, what]) => (
              <li key={keys} className="flex items-center justify-between px-4 py-2 text-sm">
                <span className="text-muted">{what}</span>
                <Kbd>{keys}</Kbd>
              </li>
            ))}
          </ul>
        </Card>
      </div>
    </div>
  );
}
