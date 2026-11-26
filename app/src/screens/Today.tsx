import * as Tabs from "@radix-ui/react-tabs";
import { useCallback, useEffect, useState } from "react";
import { BackgroundList, ScreenTimeList } from "../components/AppList";
import { DateSwitcher } from "../components/DateSwitcher";
import { Ring } from "../components/Ring";
import { StatusBanner } from "../components/StatusBanner";
import { dayReport, type DayReport } from "../lib/api";
import { changeText } from "../lib/format";
import { ringSegments } from "../lib/ring";
import { strings } from "../strings";

/** Today refreshes this often while visible; spans are flushed every 30 s. */
const REFRESH_MS = 30_000;

/**
 * Loads the report for `date` (null for today) and keeps today's fresh:
 * every 30 s while the window is visible, and whenever it becomes visible.
 */
function useDayReport(date: string | null) {
  const [report, setReport] = useState<DayReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    dayReport(date)
      .then((r) => {
        setReport(r);
        setError(null);
      })
      .catch((e: unknown) => setError(String(e)));
  }, [date]);

  useEffect(() => {
    load();
    if (date !== null) return;
    const refresh = () => {
      if (document.visibilityState === "visible") load();
    };
    const timer = setInterval(refresh, REFRESH_MS);
    document.addEventListener("visibilitychange", refresh);
    window.addEventListener("focus", refresh);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", refresh);
      window.removeEventListener("focus", refresh);
    };
  }, [date, load]);

  return { report, error, reload: load };
}

const tabClass =
  "flex-1 rounded-full px-3 py-1.5 text-sm text-muted transition-colors data-[state=active]:bg-surface data-[state=active]:text-text data-[state=active]:shadow-sm";

export function Today() {
  // null follows today, so the screen rolls over at the day start.
  const [selected, setSelected] = useState<string | null>(null);
  const [tab, setTab] = useState("screen");
  const { report, error, reload } = useDayReport(selected);

  const select = (date: string) => setSelected(report && date === report.today ? null : date);

  return (
    <div className="flex flex-col gap-4">
      <StatusBanner />

      {report && (
        <DateSwitcher
          date={report.date}
          today={report.today}
          firstDay={report.firstDay}
          onChange={select}
        />
      )}

      {error && (
        <div role="alert" className="rounded-card border border-border bg-surface px-4 py-3 text-sm">
          <p>{strings.loadError(error)}</p>
          <button type="button" className="mt-2 font-medium text-accent" onClick={reload}>
            {strings.retry}
          </button>
        </div>
      )}

      <Tabs.Root value={tab} onValueChange={setTab} className="flex flex-col gap-4">
        <Tabs.List aria-label={strings.tabs.label} className="flex gap-1 rounded-full bg-track p-1">
          <Tabs.Trigger value="screen" className={tabClass}>
            {strings.tabs.screenTime}
          </Tabs.Trigger>
          <Tabs.Trigger value="background" className={tabClass}>
            {strings.tabs.background}
          </Tabs.Trigger>
        </Tabs.List>

        <Tabs.Content value="screen" className="fade-in flex flex-col gap-4 focus-visible:outline-none">
          {report && <ScreenTime report={report} />}
        </Tabs.Content>
        <Tabs.Content value="background" className="fade-in flex flex-col gap-4 focus-visible:outline-none">
          {report && <Background report={report} />}
        </Tabs.Content>
      </Tabs.Root>
    </div>
  );
}

function ScreenTime({ report }: { report: DayReport }) {
  const segments = ringSegments(report.foreground, report.foregroundTotalMs);
  const change = changeText(report.foregroundTotalMs, report.comparisonMs, report.date === report.today);
  return (
    <>
      <section className="flex flex-col items-center gap-3 rounded-card border border-border bg-surface px-4 py-6">
        <Ring segments={segments} totalMs={report.foregroundTotalMs} />
        {change && <p className="text-sm text-muted">{change}</p>}
      </section>
      {report.foreground.length > 0 ? (
        <ScreenTimeList rows={report.foreground} />
      ) : (
        <Empty>{strings.list.noScreenTime}</Empty>
      )}
    </>
  );
}

function Background({ report }: { report: DayReport }) {
  return (
    <>
      <p className="px-1 text-sm text-muted">{strings.list.backgroundIntro}</p>
      {report.background.length > 0 ? (
        <BackgroundList rows={report.background} />
      ) : (
        <Empty>{strings.list.noBackground}</Empty>
      )}
    </>
  );
}

function Empty({ children }: { children: string }) {
  return (
    <p className="rounded-card border border-dashed border-border px-4 py-8 text-center text-sm text-muted">
      {children}
    </p>
  );
}
