import { Link } from "react-router-dom";
import { AlertTriangle, Info, ShieldAlert, XCircle } from "lucide-react";
import type { PreflightItem } from "../../lib/api";
import { cn } from "../../lib/cn";

/** Preflight blockers or warnings, each with the action that resolves it. */
export function ItemList({ items, kind, onAcknowledge }: { items: PreflightItem[]; kind: "blocker" | "warning"; onAcknowledge?: () => void }) {
  if (items.length === 0) return null;
  return (
    <ul className="space-y-1.5" aria-label={kind === "blocker" ? "Blockers" : "Warnings"}>
      {items.map((i, n) => (
        <li key={`${i.code}-${n}`} className={cn("flex items-start gap-2 text-xs", kind === "blocker" ? "text-danger" : "text-warning")}>
          {kind === "blocker" ? (
            i.code === "paidVoiceBlocked" ? (
              <ShieldAlert size={14} className="mt-px shrink-0" aria-hidden />
            ) : (
              <XCircle size={14} className="mt-px shrink-0" aria-hidden />
            )
          ) : i.code === "externalUnchecked" || i.code === "variants" ? (
            <Info size={14} className="mt-px shrink-0" aria-hidden />
          ) : (
            <AlertTriangle size={14} className="mt-px shrink-0" aria-hidden />
          )}
          <span className="flex-1 text-fg/90">{i.message}</span>
          {i.action === "diagnostics" && (
            <Link to="/diagnostics" className="shrink-0 text-accent hover:underline">
              Open Diagnostics
            </Link>
          )}
          {i.action === "settings" && (
            <Link to="/settings" className="shrink-0 text-accent hover:underline">
              Open Settings
            </Link>
          )}
          {i.action === "providers" && (
            <Link to="/settings/providers" className="shrink-0 text-accent hover:underline">
              Open Provider keys
            </Link>
          )}
          {i.action === "acknowledgeVersion" && onAcknowledge && (
            <button type="button" onClick={onAcknowledge} className="shrink-0 text-accent hover:underline">
              Acknowledge
            </button>
          )}
        </li>
      ))}
    </ul>
  );
}
