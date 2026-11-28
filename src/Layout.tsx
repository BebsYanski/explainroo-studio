import { Link, Outlet, useLocation } from "react-router-dom";
import { Folder, Info, Settings } from "lucide-react";

const links = [
  { to: "/", label: "Projects", icon: Folder, active: (p: string) => p === "/" || p.startsWith("/projects/") },
  { to: "/settings", label: "Settings", icon: Settings, active: (p: string) => p === "/settings" },
  { to: "/about", label: "About", icon: Info, active: (p: string) => p === "/about" },
];

export default function Layout() {
  const { pathname } = useLocation();
  return (
    <div className="flex h-screen bg-white text-zinc-900 dark:bg-zinc-900 dark:text-zinc-100">
      <nav className="flex w-52 shrink-0 flex-col gap-1 border-r border-zinc-200 bg-zinc-50 p-3 dark:border-zinc-800 dark:bg-zinc-950">
        <div className="mb-3 px-2 text-sm font-semibold tracking-tight">Explainroo Studio</div>
        {links.map(({ to, label, icon: Icon, active }) => (
          <Link
            key={to}
            to={to}
            className={`flex items-center gap-2 rounded-md px-2 py-1.5 text-sm ${
              active(pathname)
                ? "bg-zinc-200 font-medium dark:bg-zinc-800"
                : "text-zinc-600 hover:bg-zinc-100 dark:text-zinc-400 dark:hover:bg-zinc-900"
            }`}
          >
            <Icon size={16} />
            {label}
          </Link>
        ))}
      </nav>
      <main className="flex-1 overflow-auto p-6">
        <Outlet />
      </main>
    </div>
  );
}
