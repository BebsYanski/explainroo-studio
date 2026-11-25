import { useEffect, useState } from "react";
import { Monitor, Moon, Sun } from "lucide-react";
import { useTheme, type Theme } from "../theme";
import { useToast } from "../toast";
import { errorMessage, getSettings, setSetting } from "../api";

const options: { value: Theme; label: string; icon: typeof Sun }[] = [
  { value: "system", label: "System", icon: Monitor },
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
];

export default function Settings() {
  const { theme, setTheme } = useTheme();
  const { push } = useToast();
  const [explainrooPath, setExplainrooPath] = useState("");

  useEffect(() => {
    getSettings()
      .then((s) => setExplainrooPath(s["explainroo_path"] ?? ""))
      .catch((e) => push("error", errorMessage(e)));
  }, [push]);

  const save = () => {
    setSetting("explainroo_path", explainrooPath.trim())
      .then(() => push("success", "Explainroo location saved."))
      .catch((e) => push("error", errorMessage(e)));
  };

  return (
    <div>
      <h1 className="text-xl font-semibold">Settings</h1>

      <h2 className="mt-6 text-sm font-medium">Theme</h2>
      <div className="mt-2 flex gap-2">
        {options.map(({ value, label, icon: Icon }) => (
          <button
            key={value}
            onClick={() => setTheme(value)}
            className={`flex items-center gap-2 rounded-md border px-3 py-1.5 text-sm ${
              theme === value
                ? "border-sky-500 bg-sky-50 dark:bg-sky-950"
                : "border-zinc-300 hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
            }`}
          >
            <Icon size={16} />
            {label}
          </button>
        ))}
      </div>

      <h2 className="mt-6 text-sm font-medium">Explainroo location</h2>
      <p className="mt-1 text-xs text-zinc-500">
        Path to the Explainroo repository. Studio only stores it for now and does not run anything from it yet.
      </p>
      <div className="mt-2 flex max-w-xl gap-2">
        <input
          value={explainrooPath}
          onChange={(e) => setExplainrooPath(e.target.value)}
          placeholder="/home/you/Projects/AI-Video-Projects/explainroo"
          className="flex-1 rounded-md border border-zinc-300 bg-transparent px-3 py-1.5 text-sm dark:border-zinc-700"
        />
        <button
          onClick={save}
          className="rounded-md border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        >
          Save
        </button>
      </div>
    </div>
  );
}
