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
