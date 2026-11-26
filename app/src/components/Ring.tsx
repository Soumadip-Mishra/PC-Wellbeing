import { useEffect, useState } from "react";
import { formatDuration } from "../lib/format";
import { ringArcs, type Segment } from "../lib/ring";
import { strings } from "../strings";

const SIZE = 216;
const STROKE = 18;
const RADIUS = (SIZE - STROKE) / 2;
const CIRCUMFERENCE = 2 * Math.PI * RADIUS;
/** Surface showing between neighboring segments, in px along the ring. */
const GAP = 2.5;

interface Props {
  segments: Segment[];
  totalMs: number;
}

/**
 * The day's screen time as a ring of the top apps, with the total in the
 * middle. Pointing at a segment or its legend entry shows that app's time
 * in the middle instead.
 */
export function Ring({ segments, totalMs }: Props) {
  // Start empty and grow into place, so the ring animates in.
  const [shown, setShown] = useState(false);
  const [active, setActive] = useState<string | null>(null);
  useEffect(() => {
    const frame = requestAnimationFrame(() => setShown(true));
    return () => cancelAnimationFrame(frame);
  }, []);

  const arcs = ringArcs(
    segments.map((s) => s.ms),
    CIRCUMFERENCE,
    GAP,
  );
  const focused = segments.find((s) => s.key === active);
  const center = SIZE / 2;

  return (
    <div className="flex flex-col items-center gap-4">
      <div className="relative" style={{ width: SIZE, height: SIZE }}>
        <svg
          viewBox={`0 0 ${SIZE} ${SIZE}`}
          width={SIZE}
          height={SIZE}
          role="img"
          aria-label={strings.ring.label(formatDuration(totalMs))}
        >
          <circle
            cx={center}
            cy={center}
            r={RADIUS}
            fill="none"
            stroke="var(--track)"
            strokeWidth={STROKE}
          />
          <g transform={`rotate(-90 ${center} ${center})`}>
            {segments.map((segment, i) => {
              const arc = arcs[i] ?? { length: 0, start: 0 };
              const length = shown ? arc.length : 0;
              return (
                <circle
                  key={segment.key}
                  className="ring-segment cursor-default"
                  cx={center}
                  cy={center}
                  r={RADIUS}
                  fill="none"
                  stroke={segment.color}
                  strokeWidth={STROKE}
                  style={{
                    strokeDasharray: `${length} ${CIRCUMFERENCE - length}`,
                    strokeDashoffset: shown ? -arc.start : 0,
                    opacity: active && active !== segment.key ? 0.35 : 1,
                  }}
                  onPointerEnter={() => setActive(segment.key)}
                  onPointerLeave={() => setActive(null)}
                />
              );
            })}
          </g>
        </svg>
        <div
          className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center px-10 text-center"
          aria-hidden="true"
        >
          <span className="text-4xl font-semibold tracking-tight">
            {formatDuration(focused ? focused.ms : totalMs)}
          </span>
          <span className="mt-1 max-w-full truncate text-sm text-muted">
            {focused ? focused.label : strings.ring.caption}
          </span>
        </div>
      </div>

      {segments.length > 0 && (
        <ul
          className="flex flex-wrap justify-center gap-2"
          aria-label={strings.ring.legend}
        >
          {segments.map((segment) => (
            <li key={segment.key}>
              <button
                type="button"
                className="flex max-w-40 items-center gap-1.5 rounded-full border border-border px-2.5 py-1 text-xs text-text hover:bg-track"
                onPointerEnter={() => setActive(segment.key)}
                onPointerLeave={() => setActive(null)}
                onFocus={() => setActive(segment.key)}
                onBlur={() => setActive(null)}
              >
                <span
                  className="size-2.5 shrink-0 rounded-full"
                  style={{ background: segment.color }}
                  aria-hidden="true"
                />
                <span className="truncate">{segment.label}</span>
                <span className="sr-only">{formatDuration(segment.ms)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
