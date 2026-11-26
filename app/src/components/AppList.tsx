import type { ReactNode } from "react";
import type { AppKind, AppRow, BackgroundRow, Reason } from "../lib/api";
import { categoryColor, type Category } from "../lib/categories";
import { formatDuration } from "../lib/format";
import { strings } from "../strings";
import { AppIcon } from "./AppIcon";
import { CategoryChip } from "./CategoryChip";
import { AudioIcon, CpuIcon, NetworkIcon } from "./Icons";

/** Opens App detail for an app. */
export type OpenApp = (appId: string) => void;

interface RowProps {
  appId: string;
  name: string;
  kind: AppKind;
  category: Category;
  ms: number;
  /** The largest value in the list; bars are drawn relative to it. */
  maxMs: number;
  extra?: ReactNode;
  onOpen?: OpenApp;
}

function Row({ appId, name, kind, category, ms, maxMs, extra, onOpen }: RowProps) {
  const width = maxMs > 0 ? Math.max((ms / maxMs) * 100, 2) : 0;
  const isApp = kind === "app";
  const body = (
    <>
      <AppIcon appId={appId} name={name} kind={kind} />
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline justify-between gap-3">
          <span className="flex min-w-0 items-center gap-2">
            <span className={`truncate text-[15px] ${isApp ? "" : "text-muted"}`}>{name}</span>
            {isApp && <CategoryChip category={category} />}
          </span>
          <span className="shrink-0 text-sm text-muted tabular-nums">{formatDuration(ms)}</span>
        </div>
        <div className="mt-1.5 flex items-center gap-2">
          <div className="h-1 flex-1 overflow-hidden rounded-full bg-track" aria-hidden="true">
            <div
              className="bar-fill h-full rounded-full"
              style={{ width: `${width}%`, background: isApp ? categoryColor(category) : "var(--series-other)" }}
            />
          </div>
          {extra}
        </div>
      </div>
    </>
  );
  // System and Unknown app have no details to open.
  return (
    <li>
      {onOpen && isApp ? (
        <button
          type="button"
          onClick={() => onOpen(appId)}
          className="flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-track/60"
        >
          {body}
        </button>
      ) : (
        <div className="flex items-center gap-3 px-4 py-3">{body}</div>
      )}
    </li>
  );
}

const card = "divide-y divide-border overflow-hidden rounded-card border border-border bg-surface";

export function ScreenTimeList({ rows, onOpen, label }: { rows: AppRow[]; onOpen?: OpenApp; label?: string }) {
  const maxMs = Math.max(0, ...rows.map((r) => r.ms));
  return (
    <ul className={card} aria-label={label ?? strings.list.appsLabel}>
      {rows.map((row) => (
        <Row key={row.appId} {...row} maxMs={maxMs} onOpen={onOpen} />
      ))}
    </ul>
  );
}

const reasonIcons: Record<Reason, typeof AudioIcon> = {
  audio: AudioIcon,
  cpu: CpuIcon,
  net: NetworkIcon,
};

function Reasons({ reasons }: { reasons: Reason[] }) {
  return (
    <span className="flex shrink-0 gap-1">
      {reasons.map((reason) => {
        const ReasonIcon = reasonIcons[reason];
        return (
          <span
            key={reason}
            className="flex items-center gap-1 rounded-full bg-track px-1.5 py-0.5 text-[11px] text-muted"
          >
            <ReasonIcon width={12} height={12} />
            {strings.reasons[reason]}
          </span>
        );
      })}
    </span>
  );
}

export function BackgroundList({ rows, onOpen }: { rows: BackgroundRow[]; onOpen?: OpenApp }) {
  const maxMs = Math.max(0, ...rows.map((r) => r.ms));
  return (
    <ul className={card} aria-label={strings.list.backgroundLabel}>
      {rows.map((row) => (
        <Row
          key={row.appId}
          appId={row.appId}
          name={row.name}
          kind="app"
          category={row.category}
          ms={row.ms}
          maxMs={maxMs}
          extra={<Reasons reasons={row.reasons} />}
          onOpen={onOpen}
        />
      ))}
    </ul>
  );
}
