import type { ReactNode } from "react";
import { strings } from "../strings";

export const card = "rounded-card border border-border bg-surface";

/** A titled card section. */
export function Section({ title, children, aside }: { title: string; children: ReactNode; aside?: ReactNode }) {
  return (
    <section className={`${card} px-4 py-4`}>
      <div className="mb-3 flex items-baseline justify-between gap-3">
        <h3 className="text-sm font-semibold">{title}</h3>
        {aside && <span className="text-sm text-muted">{aside}</span>}
      </div>
      {children}
    </section>
  );
}

/** A small labeled number. */
export function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className={`${card} px-4 py-3`}>
      <p className="text-xs text-muted">{label}</p>
      <p className="mt-1 text-xl font-semibold tracking-tight">{value}</p>
    </div>
  );
}

export function Empty({ children }: { children: string }) {
  return (
    <p className="rounded-card border border-dashed border-border px-4 py-8 text-center text-sm text-muted">
      {children}
    </p>
  );
}

export function LoadError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div role="alert" className={`${card} px-4 py-3 text-sm`}>
      <p>{message}</p>
      <button type="button" className="mt-2 font-medium text-accent" onClick={onRetry}>
        {strings.retry}
      </button>
    </div>
  );
}

/** A titled group of setting rows, divided by hairlines. */
export function SettingsGroup({ title, id, children }: { title: string; id?: string; children: ReactNode }) {
  return (
    <section id={id} aria-labelledby={id ? `${id}-title` : undefined} className="scroll-mt-4">
      <h2 id={id ? `${id}-title` : undefined} className="px-1 pb-2 text-sm font-semibold">
        {title}
      </h2>
      <div className={`${card} divide-y divide-border overflow-hidden`}>{children}</div>
    </section>
  );
}

/** A setting row: label and help on the left, the control on the right. */
export function Row({
  label,
  help,
  htmlFor,
  children,
}: {
  label: string;
  help?: string;
  htmlFor?: string;
  children?: ReactNode;
}) {
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2 px-4 py-3">
      <div className="min-w-0 flex-1 basis-48">
        <label htmlFor={htmlFor} className="block text-[15px]">
          {label}
        </label>
        {help && <p className="mt-0.5 text-sm text-muted">{help}</p>}
      </div>
      {children}
    </div>
  );
}

/** Secondary button styles shared by settings and onboarding. */
export const button =
  "rounded-full border border-border bg-surface px-3.5 py-1.5 text-sm font-medium text-text hover:bg-track disabled:opacity-60";
export const primaryButton =
  "rounded-full bg-accent px-4 py-2 text-sm font-semibold text-surface hover:opacity-90 disabled:opacity-60";
