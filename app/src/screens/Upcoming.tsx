import type { ReactNode } from "react";
import { strings } from "../strings";

interface Props {
  title: string;
  body: string;
  icon: ReactNode;
}

/** A finished-looking screen for a section that arrives in a later version. */
export function Upcoming({ title, body, icon }: Props) {
  return (
    <section className="flex flex-col items-center gap-3 rounded-card border border-border bg-surface px-6 py-12 text-center">
      <span className="flex size-12 items-center justify-center rounded-full bg-accent-soft text-accent">
        {icon}
      </span>
      <h2 className="text-lg font-semibold">{title}</h2>
      <p className="max-w-sm text-sm text-muted">{body}</p>
      <p className="mt-2 rounded-full bg-track px-3 py-1 text-xs text-muted">{strings.upcoming.soon}</p>
    </section>
  );
}
