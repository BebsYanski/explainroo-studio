import type { ReactNode } from "react";
import { cn } from "../../lib/cn";

export type Tone = "neutral" | "accent" | "success" | "warning" | "danger" | "info";

const soft: Record<Tone, string> = {
  neutral: "bg-hover text-muted",
  accent: "bg-accent-soft text-accent",
  success: "bg-success-soft text-success",
  warning: "bg-warning-soft text-warning",
  danger: "bg-danger-soft text-danger",
  info: "bg-info-soft text-info",
};

export function Badge({
  tone = "neutral",
  icon,
  children,
  className,
  title,
}: {
  tone?: Tone;
  icon?: ReactNode;
  children: ReactNode;
  className?: string;
  title?: string;
}) {
  return (
    <span
      title={title}
      className={cn(
        "inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] leading-4 font-medium whitespace-nowrap",
        soft[tone],
        className,
      )}
    >
      {icon}
      {children}
    </span>
  );
}

const dot: Record<Tone, string> = {
  neutral: "bg-subtle",
  accent: "bg-accent",
  success: "bg-success",
  warning: "bg-warning",
  danger: "bg-danger",
  info: "bg-info",
};

/** A coloured dot with a label: used for states (production status), distinct from pill badges. */
export function StatusDot({
  tone,
  label,
  pulse = false,
  className,
  title,
}: {
  tone: Tone;
  label: ReactNode;
  pulse?: boolean;
  className?: string;
  title?: string;
}) {
  return (
    <span title={title} className={cn("inline-flex items-center gap-1.5 text-xs whitespace-nowrap text-muted", className)}>
      <span className={cn("h-2 w-2 shrink-0 rounded-full", dot[tone], pulse && "animate-pulse")} aria-hidden />
      {label}
    </span>
  );
}
