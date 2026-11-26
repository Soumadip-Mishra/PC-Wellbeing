import { useEffect, useState } from "react";
import { trackerStatus, type TrackerStatus } from "../lib/api";
import { strings } from "../strings";
import { InfoIcon } from "./Icons";

const POLL_MS = 10_000;

function message(status: TrackerStatus): string | null {
  switch (status.state) {
    case "otherTracker":
      return strings.status.otherTracker;
    case "failed":
      return strings.status.failed(status.message);
    case "unsupported":
      return strings.status.unsupported;
    case "starting":
    case "running":
      return null;
  }
}

/** Explains why time is not being recorded, when that is the case. */
export function StatusBanner() {
  const [status, setStatus] = useState<TrackerStatus | null>(null);

  useEffect(() => {
    let alive = true;
    const load = () =>
      trackerStatus()
        .then((s) => alive && setStatus(s))
        .catch(() => {});
    load();
    const timer = setInterval(load, POLL_MS);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, []);

  const text = status && message(status);
  if (!text) return null;
  return (
    <div
      role="status"
      className="fade-in flex gap-2.5 rounded-card border border-border bg-accent-soft px-4 py-3 text-sm"
    >
      <InfoIcon className="mt-px shrink-0 text-accent" />
      <p>{text}</p>
    </div>
  );
}
