// Bar charts drawn with Recharts and styled with the theme tokens. Every
// chart has a visually hidden table with the same numbers for screen
// readers, and a hover or keyboard tooltip.

import type { ReactNode } from "react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
  type BarShapeProps,
  type TooltipContentProps,
} from "recharts";
import type { DayTotal, HourUsage, WeekDay } from "../lib/api";
import { categoryColor, categoryLabel, type Category } from "../lib/categories";
import {
  categoriesIn,
  durationTicks,
  hourBars,
  minutesTick,
  toMinutes,
  weekBars,
  type HourBar,
  type WeekBar,
} from "../lib/charts";
import { dayLabel, formatDuration, hourLabel, weekdayLong, weekdayShort } from "../lib/format";
import { useReducedMotion } from "../lib/hooks";
import { strings } from "../strings";

const AXIS_WIDTH = 52;
const RADIUS = 4;
const tick = { fill: "var(--muted)", fontSize: 11 };

/**
 * A bar segment with a 2 px surface edge, so stacked neighbors stay apart,
 * and rounded top corners when it is the top of its stack.
 */
function segment(rounded: boolean) {
  return function Segment(props: BarShapeProps) {
    const { x, y, width, height, fill } = props;
    if (!(height > 0) || !(width > 0)) return <g />;
    const r = rounded ? Math.min(RADIUS, width / 2, height) : 0;
    const d = [
      `M${x},${y + height}`,
      `V${y + r}`,
      r ? `Q${x},${y} ${x + r},${y}` : "",
      `H${x + width - r}`,
      r ? `Q${x + width},${y} ${x + width},${y + r}` : "",
      `V${y + height}`,
      "Z",
    ].join(" ");
    return <path d={d} fill={fill} stroke="var(--surface)" strokeWidth={2} />;
  };
}

function TooltipCard({ title, rows }: { title: string; rows: { color?: string; label: string; value: string }[] }) {
  return (
    <div className="rounded-xl border border-border bg-surface px-3 py-2 text-xs shadow-md">
      <p className="mb-1 font-semibold text-text">{title}</p>
      {rows.map((row) => (
        <p key={row.label} className="flex items-center gap-1.5 text-muted">
          {row.color && <span className="size-2 rounded-full" style={{ background: row.color }} aria-hidden="true" />}
          <span>{row.label}</span>
          <span className="ml-auto pl-3 text-text tabular-nums">{row.value}</span>
        </p>
      ))}
    </div>
  );
}

function SrTable({ caption, head, rows }: { caption: string; head: string[]; rows: string[][] }) {
  return (
    <table className="sr-only">
      <caption>{caption}</caption>
      <thead>
        <tr>
          {head.map((h) => (
            <th key={h} scope="col">
              {h}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row[0]}>
            {row.map((cell, i) => (i === 0 ? <th key={i} scope="row">{cell}</th> : <td key={i}>{cell}</td>))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

interface LegendItem {
  color: string;
  label: string;
  /** Drawn as a dashed line instead of a dot, for a reference line. */
  dashed?: boolean;
}

function Legend({ items }: { items: LegendItem[] }) {
  return (
    <ul className="mt-3 flex flex-wrap gap-x-3 gap-y-1 text-xs text-muted">
      {items.map((item) => (
        <li key={item.label} className="flex items-center gap-1.5">
          {item.dashed ? (
            <span className="w-3.5 border-t-[1.5px] border-dashed" style={{ borderColor: item.color }} aria-hidden="true" />
          ) : (
            <span className="size-2.5 rounded-full" style={{ background: item.color }} aria-hidden="true" />
          )}
          {item.label}
        </li>
      ))}
    </ul>
  );
}

function Frame({ height, children }: { height: number; children: ReactNode }) {
  // The chart itself is decorative for screen readers: the table carries it.
  return (
    <div aria-hidden="true" style={{ height }}>
      <ResponsiveContainer width="100%" height="100%">
        {children as React.ReactElement}
      </ResponsiveContainer>
    </div>
  );
}

const FOREGROUND = "var(--series-1)";
const BACKGROUND = "var(--series-3)";

/** One app's day by hour, foreground and background stacked. */
export function HourlyChart({ hours, date, today }: { hours: HourUsage[]; date: string; today: string }) {
  const reduced = useReducedMotion();
  const data = hourBars(hours);
  const ticks = [0, 30, 60];
  const maxMinutes = Math.max(...data.map((d) => d.foreground + d.background), 0);
  const domainMax = maxMinutes > 60 ? durationTicks(maxMinutes).at(-1) ?? 60 : 60;

  const content = ({ active, payload }: TooltipContentProps) => {
    const row = payload?.[0]?.payload as HourBar | undefined;
    if (!active || !row) return null;
    return (
      <TooltipCard
        title={row.label}
        rows={[
          { color: FOREGROUND, label: strings.detail.foreground, value: formatDuration(row.foreground * 60_000) },
          { color: BACKGROUND, label: strings.detail.background, value: formatDuration(row.background * 60_000) },
        ]}
      />
    );
  };

  return (
    <>
      <Frame height={160}>
        <BarChart data={data} margin={{ top: 4, right: 0, bottom: 0, left: 0 }} barCategoryGap={2}>
          <CartesianGrid vertical={false} stroke="var(--grid)" />
          <XAxis
            dataKey="key"
            tickFormatter={(i: number) => (i % 6 === 0 ? (data[i]?.label ?? "") : "")}
            interval={0}
            tick={tick}
            tickLine={false}
            axisLine={{ stroke: "var(--border)" }}
          />
          <YAxis
            width={AXIS_WIDTH}
            domain={[0, domainMax]}
            ticks={domainMax === 60 ? ticks : durationTicks(maxMinutes)}
            tickFormatter={minutesTick}
            tick={tick}
            tickLine={false}
            axisLine={false}
          />
          <Tooltip content={content} cursor={{ fill: "var(--track)", opacity: 0.6 }} isAnimationActive={false} />
          <Bar
            dataKey="foreground"
            stackId="a"
            fill={FOREGROUND}
            isAnimationActive={!reduced}
            shape={(p: BarShapeProps) => segment((p.payload as HourBar).top === "foreground")(p)}
          />
          <Bar
            dataKey="background"
            stackId="a"
            fill={BACKGROUND}
            isAnimationActive={!reduced}
            shape={(p: BarShapeProps) => segment((p.payload as HourBar).top === "background")(p)}
          />
        </BarChart>
      </Frame>
      <Legend
        items={[
          { color: FOREGROUND, label: strings.detail.foreground },
          { color: BACKGROUND, label: strings.detail.background },
        ]}
      />
      <SrTable
        caption={strings.detail.hourlyLabel(dayLabel(date, today))}
        head={[strings.table.hour, strings.detail.foreground, strings.detail.background]}
        rows={hours.map((h, i) => [
          `${hourLabel(h.hour)}${hours.findIndex((x) => x.hour === h.hour) === i ? "" : " (2)"}`,
          formatDuration(h.foregroundMs),
          formatDuration(h.backgroundMs),
        ])}
      />
    </>
  );
}

/** One app's last 7 days of screen time, with the daily average as a line. */
export function DailyChart({ days, averageMs, today }: { days: DayTotal[]; averageMs: number; today: string }) {
  const reduced = useReducedMotion();
  const data = days.map((d) => ({ date: d.date, label: weekdayShort(d.date), minutes: toMinutes(d.ms) }));
  const ticks = durationTicks(Math.max(...data.map((d) => d.minutes), toMinutes(averageMs)));

  const content = ({ active, payload }: TooltipContentProps) => {
    const row = payload?.[0]?.payload as (typeof data)[number] | undefined;
    if (!active || !row) return null;
    return (
      <TooltipCard
        title={dayLabel(row.date, today)}
        rows={[{ color: FOREGROUND, label: strings.detail.foreground, value: formatDuration(row.minutes * 60_000) }]}
      />
    );
  };

  return (
    <>
      <Frame height={160}>
        <BarChart data={data} margin={{ top: 4, right: 0, bottom: 0, left: 0 }} barCategoryGap="28%">
          <CartesianGrid vertical={false} stroke="var(--grid)" />
          <XAxis dataKey="label" tick={tick} tickLine={false} axisLine={{ stroke: "var(--border)" }} />
          <YAxis
            width={AXIS_WIDTH}
            domain={[0, ticks.at(-1) ?? 60]}
            ticks={ticks}
            tickFormatter={minutesTick}
            tick={tick}
            tickLine={false}
            axisLine={false}
          />
          <Tooltip content={content} cursor={{ fill: "var(--track)", opacity: 0.6 }} isAnimationActive={false} />
          <Bar dataKey="minutes" fill={FOREGROUND} isAnimationActive={!reduced} shape={segment(true)} />
          {averageMs > 0 && (
            <ReferenceLine y={toMinutes(averageMs)} stroke="var(--muted)" strokeDasharray="4 3" strokeWidth={1.5} />
          )}
        </BarChart>
      </Frame>
      <Legend
        items={[
          { color: FOREGROUND, label: strings.detail.foreground },
          { color: "var(--muted)", label: strings.detail.averageLegend, dashed: true },
        ]}
      />
      <SrTable
        caption={strings.detail.weekLabel}
        head={[strings.table.day, strings.detail.foreground]}
        rows={days.map((d) => [dayLabel(d.date, today), formatDuration(d.ms)])}
      />
    </>
  );
}

/**
 * The week's days stacked by category. A bar, or the day button under it,
 * opens that day on Today.
 */
export function WeekChart({ days, today, onOpenDay }: { days: WeekDay[]; today: string; onOpenDay: (date: string) => void }) {
  const reduced = useReducedMotion();
  const data = weekBars(days, today);
  const present = categoriesIn(days);
  const ticks = durationTicks(Math.max(...days.map((d) => toMinutes(d.totalMs)), 0));

  const content = ({ active, payload }: TooltipContentProps) => {
    const row = payload?.[0]?.payload as WeekBar | undefined;
    if (!active || !row) return null;
    const day = days.find((d) => d.date === row.date);
    return (
      <TooltipCard
        title={`${weekdayLong(row.date)} · ${formatDuration(row.totalMs)}`}
        rows={(day?.categories ?? [])
          .slice()
          .reverse()
          .map((c) => ({ color: categoryColor(c.category), label: categoryLabel(c.category), value: formatDuration(c.ms) }))}
      />
    );
  };

  const open = (date: string) => {
    if (date <= today) onOpenDay(date);
  };

  return (
    <>
      <Frame height={180}>
        <BarChart data={data} margin={{ top: 4, right: 0, bottom: 0, left: 0 }} barCategoryGap="24%">
          <CartesianGrid vertical={false} stroke="var(--grid)" />
          <XAxis dataKey="label" hide />
          <YAxis
            width={AXIS_WIDTH}
            domain={[0, ticks.at(-1) ?? 60]}
            ticks={ticks}
            tickFormatter={minutesTick}
            tick={tick}
            tickLine={false}
            axisLine={false}
          />
          <Tooltip content={content} cursor={{ fill: "var(--track)", opacity: 0.6 }} isAnimationActive={false} />
          {present.map((category: Category) => (
            <Bar
              key={category}
              dataKey={category}
              stackId="week"
              fill={categoryColor(category)}
              isAnimationActive={!reduced}
              className="cursor-pointer"
              onClick={(bar) => open((bar.payload as WeekBar).date)}
              shape={(p: BarShapeProps) => segment((p.payload as WeekBar).top === category)(p)}
            />
          ))}
        </BarChart>
      </Frame>
      <div className="flex" style={{ paddingLeft: AXIS_WIDTH }}>
        {data.map((day) => (
          <button
            key={day.date}
            type="button"
            disabled={day.future}
            onClick={() => open(day.date)}
            aria-label={strings.week.openDay(weekdayLong(day.date), formatDuration(day.totalMs))}
            className={`flex flex-1 flex-col items-center rounded-lg py-1 text-[11px] hover:bg-track disabled:opacity-40 disabled:hover:bg-transparent ${
              day.date === today ? "font-semibold text-text" : "text-muted"
            }`}
          >
            {day.label}
          </button>
        ))}
      </div>
      {present.length > 0 && (
        <Legend items={present.map((c) => ({ color: categoryColor(c), label: categoryLabel(c) }))} />
      )}
      <SrTable
        caption={strings.week.chartLabel}
        head={[strings.table.day, strings.table.total, ...present.map(categoryLabel)]}
        rows={days.map((d) => [
          weekdayLong(d.date),
          formatDuration(d.totalMs),
          ...present.map((c) => formatDuration(d.categories.find((x) => x.category === c)?.ms ?? 0)),
        ])}
      />
    </>
  );
}
