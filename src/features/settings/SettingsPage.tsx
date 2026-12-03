import { useCallback, useEffect, useState } from "react";
import { Keyboard, Monitor, Moon, Palette, Sun, TerminalSquare } from "lucide-react";
import { Button, Card, CardBody, CardHeader, Field, Input, Kbd, PageHeader, Segmented, modKey, useToast } from "../../components/ui";
import { useTheme, type Theme } from "../../lib/theme";
import { errorMessage, getDashboard, getSettings, setSetting, type ExplainrooStatus } from "../../lib/api";

const explainrooText: Record<ExplainrooStatus["state"], string> = {
  notConfigured: "Not set",
  folderMissing: "Folder not found",
  notExplainroo: "Not an Explainroo folder",
  found: "Explainroo found",
};

export const shortcuts: [string, string][] = [
  [`${modKey}+B`, "Collapse or expand the sidebar"],
  [`${modKey}+K`, "Search projects"],
  [`${modKey}+,`, "Open settings"],
  ["Esc", "Close a dialog or cancel renaming"],
];

export default function SettingsPage() {
  const { theme, setTheme } = useTheme();
  const { push } = useToast();
  const [explainrooPath, setExplainrooPath] = useState("");
  const [saved, setSaved] = useState("");
  const [status, setStatus] = useState<ExplainrooStatus | null>(null);
  const [saving, setSaving] = useState(false);

  const refreshStatus = useCallback(() => {
    getDashboard()
      .then((d) => setStatus(d.explainroo))
      .catch(() => setStatus(null));
  }, []);

  useEffect(() => {
    getSettings()
      .then((s) => {
        const v = s["explainroo_path"] ?? "";
        setExplainrooPath(v);
        setSaved(v);
      })
      .catch((e) => push("error", errorMessage(e)));
    refreshStatus();
  }, [push, refreshStatus]);

  const save = () => {
    setSaving(true);
    const v = explainrooPath.trim();
    setSetting("explainroo_path", v)
      .then(() => {
        setSaved(v);
        push("success", "Explainroo location saved.");
        refreshStatus();
      })
      .catch((e) => push("error", errorMessage(e)))
      .finally(() => setSaving(false));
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
          <CardHeader title="Explainroo" icon={<TerminalSquare size={16} />} description="The production engine. Studio only checks this folder; it does not run anything from it yet." />
          <CardBody>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                save();
              }}
            >
              <Field
                label="Explainroo folder"
                htmlFor="explainroo-path"
                hint={
                  status && saved === explainrooPath.trim() ? (
                    <span className={status.state === "found" ? "text-success" : "text-warning"}>
                      {explainrooText[status.state]}
                      {status.version ? `, version ${status.version}` : ""}
                      {status.detail ? `: ${status.detail}` : ""}
                    </span>
                  ) : (
                    "The folder that contains bin/explainroo.js."
                  )
                }
              >
                <div className="flex gap-2">
                  <Input
                    id="explainroo-path"
                    value={explainrooPath}
                    onChange={(e) => setExplainrooPath(e.target.value)}
                    placeholder="/home/you/Projects/explainroo"
                    className="flex-1 font-mono text-xs"
                    spellCheck={false}
                  />
                  <Button type="submit" variant="primary" loading={saving} disabled={explainrooPath.trim() === saved}>
                    Save
                  </Button>
                </div>
              </Field>
            </form>
          </CardBody>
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
