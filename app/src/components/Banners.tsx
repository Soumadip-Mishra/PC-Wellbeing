import { useState, type ReactNode } from "react";
import { pauseTracking, skipBreak, snoozeBreak, type Live } from "../lib/api";
import { clockTime, formatDuration } from "../lib/format";
import { strings } from "../strings";
import { button } from "./Card";
import { BreakIcon, InfoIcon, PauseIcon } from "./Icons";

function Banner({
  icon,
  tone = "info",
  children,
  actions,
}: {
  icon: ReactNode;
  tone?: "info" | "break";
  children: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div
      role="status"
      className={`fade-in flex gap-2.5 rounded-card border px-4 py-3 text-sm ${
        tone === "break" ? "border-accent bg-accent-soft" : "border-border bg-accent-soft"
      }`}
    >
      <span className="mt-px shrink-0 text-accent">{icon}</span>
      <div className="min-w-0 flex-1">
        {children}
        {actions && <div className="mt-2.5 flex flex-wrap gap-2">{actions}</div>}
      </div>
    </div>
  );
}

function trackerMessage(live: Live): string | null {
  switch (live.tracker.state) {
    case "otherTracker":
      return strings.status.otherTracker;
    case "failed":
      return strings.status.failed(live.tracker.message);
    case "unsupported":
      return strings.status.unsupported;
    case "starting":
    case "running":
      return null;
  }
}

interface Props {
  live: Live | null;
  /** Opens Settings at the Permissions section. */
  onOpenPermissions: () => void;
}

/** What needs the user's attention right now: a due break, a pause, or why time is not recorded. */
export function Banners({ live, onOpenPermissions }: Props) {
  const [error, setError] = useState<string | null>(null);
  if (!live) return null;

  const act = (action: Promise<void>) => {
    setError(null);
    action.catch((e: unknown) => setError(String(e)));
  };
  const status = trackerMessage(live);
  const breaks = live.breaks;

  return (
    <>
      {breaks.state === "due" && (
        <Banner
          tone="break"
          icon={<BreakIcon />}
          actions={
            <>
              <button type="button" className={button} onClick={() => act(snoozeBreak())}>
                {strings.banners.snooze(breaks.snoozeMins)}
              </button>
              <button type="button" className={button} onClick={() => act(skipBreak())}>
                {strings.banners.skip}
              </button>
            </>
          }
        >
          <p className="font-medium">{strings.banners.breakDue(formatDuration(breaks.usedMins * 60_000))}</p>
          <p className="mt-0.5 text-muted">{strings.banners.breakHint}</p>
        </Banner>
      )}
      {live.pausedUntil !== null && (
        <Banner
          icon={<PauseIcon />}
          actions={
            <button type="button" className={button} onClick={() => act(pauseTracking(null))}>
              {strings.banners.resume}
            </button>
          }
        >
          <p>{strings.banners.paused(clockTime(live.pausedUntil, live.timeZone))}</p>
        </Banner>
      )}
      {status && (
        <Banner icon={<InfoIcon />}>
          <p>{status}</p>
        </Banner>
      )}
      {live.focusMissing && (
        <Banner
          icon={<InfoIcon />}
          actions={
            <button type="button" className={button} onClick={onOpenPermissions}>
              {strings.banners.fix}
            </button>
          }
        >
          <p>{strings.banners.focusMissing}</p>
        </Banner>
      )}
      {error && (
        <p role="alert" className="px-1 text-sm text-danger">
          {strings.banners.actionError(error)}
        </p>
      )}
    </>
  );
}
