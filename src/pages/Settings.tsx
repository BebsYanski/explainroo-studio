import { Monitor, Moon, Sun } from "lucide-react";
import { useTheme, type Theme } from "../theme";
import { useToast } from "../toast";

const options: { value: Theme; label: string; icon: typeof Sun }[] = [
  { value: "system", label: "System", icon: Monitor },
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
];

export default function Settings() {
  const { theme, setTheme } = useTheme();
  const { push } = useToast();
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

      <h2 className="mt-6 text-sm font-medium">Toast test (temporary)</h2>
      <div className="mt-2 flex gap-2">
        <button
          onClick={() => push("info", "This is an info toast.")}
          className="rounded-md border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        >
          Info
        </button>
        <button
          onClick={() => push("success", "This is a success toast.")}
          className="rounded-md border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        >
          Success
        </button>
        <button
          onClick={() => push("error", "This is an error toast.")}
          className="rounded-md border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        >
          Error
        </button>
      </div>
    </div>
  );
}
