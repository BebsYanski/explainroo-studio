import { Link } from "react-router-dom";
import { Keyboard, Monitor, Moon, Palette, Sun, TerminalSquare } from "lucide-react";
import { Card, CardBody, CardHeader, Kbd, PageHeader, Segmented, modKey } from "../../components/ui";
import { useTheme, type Theme } from "../../lib/theme";

export const shortcuts: [string, string][] = [
  [`${modKey}+B`, "Collapse or expand the sidebar"],
  [`${modKey}+K`, "Search projects"],
  [`${modKey}+,`, "Open settings"],
  ["Esc", "Close a dialog or cancel renaming"],
];

export default function SettingsPage() {
  const { theme, setTheme } = useTheme();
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
