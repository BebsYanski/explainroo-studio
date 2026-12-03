import { useEffect, useState } from "react";
import { NavLink, Outlet, useLocation, useNavigate } from "react-router-dom";
import { Clapperboard, FolderKanban, Info, LayoutDashboard, PanelLeftClose, PanelLeftOpen, Settings, Stethoscope } from "lucide-react";
import { cn } from "../../lib/cn";
import { useNarrow, useShortcuts } from "../../lib/hooks";
import { loadStoredPreferences, readCachedPreference, savePreference } from "../../lib/preferences";
import { Kbd, modKey } from "../ui";
import { useActiveRuns } from "../../features/runs/hooks";

const NARROW_PX = 960;

const nav = [
  { to: "/", label: "Dashboard", icon: LayoutDashboard, end: true },
  { to: "/projects", label: "Projects", icon: FolderKanban, end: false },
];
const navBottom = [
  { to: "/diagnostics", label: "Diagnostics", icon: Stethoscope, end: false },
  { to: "/settings", label: "Settings", icon: Settings, end: false },
  { to: "/about", label: "About", icon: Info, end: false },
];

/** Event the Projects page listens to, so Ctrl+K can focus its search box. */
export const FOCUS_SEARCH_EVENT = "studio:focus-search";

export default function AppShell() {
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const narrow = useNarrow(NARROW_PX);
  const [userCollapsed, setUserCollapsed] = useState(() => readCachedPreference("sidebar_collapsed") === "true");
  // Narrow windows always use the icon rail; the user's choice returns when the window widens.
  const collapsed = narrow || userCollapsed;
  const activeRuns = useActiveRuns();

  useEffect(() => {
    let alive = true;
    loadStoredPreferences().then((p) => {
      if (alive && p.sidebar_collapsed) setUserCollapsed(p.sidebar_collapsed === "true");
    });
    return () => {
      alive = false;
    };
  }, []);

  const toggle = () => {
    if (narrow) return;
    setUserCollapsed((c) => {
      void savePreference("sidebar_collapsed", String(!c));
      return !c;
    });
  };

  useShortcuts([
    { combo: "mod+b", handler: toggle },
    { combo: "mod+,", handler: () => navigate("/settings") },
    {
      combo: "mod+k",
      handler: () => {
        if (pathname !== "/projects") navigate("/projects");
        // Let the page mount before asking it to focus.
        window.setTimeout(() => window.dispatchEvent(new Event(FOCUS_SEARCH_EVENT)), 0);
      },
    },
  ]);

  const item = ({ to, label, icon: Icon, end }: (typeof nav)[number]) => (
    <NavLink
      key={to}
      to={to}
      end={end}
      title={collapsed ? label : undefined}
      className={({ isActive }) =>
        cn(
          "group flex h-8 items-center gap-2.5 rounded-md text-sm transition-colors",
          collapsed ? "justify-center px-0" : "px-2.5",
          isActive || (to === "/projects" && pathname.startsWith("/projects"))
            ? "bg-hover font-medium text-fg"
            : "text-muted hover:bg-hover/60 hover:text-fg",
        )
      }
    >
      <Icon size={17} className="shrink-0" aria-hidden />
      <span className={cn(collapsed && "sr-only")}>{label}</span>
    </NavLink>
  );

  return (
    <div className="flex h-full">
      <nav
        aria-label="Main"
        data-collapsed={collapsed}
        className={cn(
          "flex shrink-0 flex-col border-r border-line bg-surface transition-[width] duration-150",
          collapsed ? "w-14" : "w-56",
        )}
      >
        <div className={cn("flex h-14 items-center gap-2.5 border-b border-line", collapsed ? "justify-center" : "px-4")}>
          <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-accent text-accent-fg">
            <Clapperboard size={15} aria-hidden />
          </span>
          {!collapsed && (
            <div className="min-w-0 leading-tight">
              <div className="truncate text-sm font-semibold">Explainroo Studio</div>
              <div className="text-[11px] text-subtle">Local workspace</div>
            </div>
          )}
        </div>
        <div className="flex flex-1 flex-col gap-0.5 p-2">{nav.map(item)}</div>
        {activeRuns.length > 0 && (
          <div className="px-2 pb-2">
            <NavLink
              to={`/projects/${activeRuns[0].projectId}`}
              title={`${activeRuns.length} run${activeRuns.length === 1 ? "" : "s"} active`}
              aria-label={`${activeRuns.length} run${activeRuns.length === 1 ? "" : "s"} active`}
              className={cn(
                "flex h-8 items-center gap-2.5 rounded-md bg-accent-soft text-xs font-medium text-accent",
                collapsed ? "justify-center" : "px-2.5",
              )}
            >
              <span className="h-2 w-2 shrink-0 animate-pulse rounded-full bg-accent" aria-hidden />
              {!collapsed && (
                <span>
                  {activeRuns.length} run{activeRuns.length === 1 ? "" : "s"} active
                </span>
              )}
            </NavLink>
          </div>
        )}
        <div className="flex flex-col gap-0.5 border-t border-line p-2">
          {navBottom.map(item)}
          <button
            type="button"
            onClick={toggle}
            disabled={narrow}
            aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
            title={narrow ? "The sidebar stays compact in narrow windows" : `${collapsed ? "Expand" : "Collapse"} sidebar (${modKey}+B)`}
            className={cn(
              "flex h-8 items-center gap-2.5 rounded-md text-sm text-muted transition-colors hover:bg-hover/60 hover:text-fg disabled:opacity-40",
              collapsed ? "justify-center" : "px-2.5",
            )}
          >
            {collapsed ? <PanelLeftOpen size={17} aria-hidden /> : <PanelLeftClose size={17} aria-hidden />}
            {!collapsed && (
              <>
                <span className="flex-1 text-left">Collapse</span>
                <Kbd>{modKey}+B</Kbd>
              </>
            )}
          </button>
        </div>
      </nav>
      <main className="min-w-0 flex-1 overflow-y-auto">
        {/* Bottom padding keeps the last controls scrollable clear of the toast stack. */}
        <div className="mx-auto w-full max-w-6xl px-5 pt-6 pb-40 lg:px-8">
          <Outlet />
        </div>
      </main>
    </div>
  );
}
