import type { ComponentProps, ReactNode } from "react";
import { cn } from "../../lib/cn";

const field =
  "w-full rounded-md border border-line bg-surface text-fg placeholder:text-subtle transition-colors hover:border-line-strong focus:border-accent focus:outline-none disabled:opacity-50";

export interface InputProps extends ComponentProps<"input"> {
  leading?: ReactNode;
}

export function Input({ className, leading, ...rest }: InputProps) {
  if (!leading) return <input className={cn(field, "h-8 px-3 text-sm", className)} {...rest} />;
  return (
    <div className={cn("relative", className)}>
      <span className="pointer-events-none absolute inset-y-0 left-2.5 flex items-center text-subtle">{leading}</span>
      <input className={cn(field, "h-8 pr-3 pl-8 text-sm")} {...rest} />
    </div>
  );
}

export function Textarea({ className, ...rest }: ComponentProps<"textarea">) {
  return <textarea className={cn(field, "px-3 py-2 text-sm", className)} {...rest} />;
}

export function Field({
  label,
  hint,
  htmlFor,
  children,
}: {
  label: string;
  hint?: ReactNode;
  htmlFor: string;
  children: ReactNode;
}) {
  return (
    <div className="space-y-1.5">
      <label htmlFor={htmlFor} className="block text-sm font-medium">
        {label}
      </label>
      {children}
      {hint && <p className="text-xs text-muted">{hint}</p>}
    </div>
  );
}

export function Select({ className, children, ...rest }: ComponentProps<"select">) {
  return (
    <select className={cn(field, "h-8 px-2.5 text-sm", className)} {...rest}>
      {children}
    </select>
  );
}
