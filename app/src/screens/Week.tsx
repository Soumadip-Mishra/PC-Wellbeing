import { useState } from "react";
import { BackgroundList, ScreenTimeList } from "../components/AppList";
import { Empty, LoadError, Section, Stat, card } from "../components/Card";
import { WeekChart } from "../components/Charts";
import { MeasureTabs, type Measure } from "../components/MeasureTabs";
import { Stepper } from "../components/Stepper";
import { weekReport, type WeekReport } from "../lib/api";
import { addDays, changeText, formatDuration, hourRange, weekLabel, weekdayLong } from "../lib/format";
import { useReport } from "../lib/hooks";
import { strings } from "../strings";

interface Props {
  /** Any day of the week shown, or null for this week. */
  date: string | null;
  onDateChange: (date: string | null) => void;
  /** Opens a day on Today, or today itself when null. */
  onOpenDay: (date: string | null) => void;
  /** Opens App detail on `date`, or following today when null. */
  onOpenApp: (appId: string, date: string | null) => void;
}

export function Week({ date, onDateChange, onOpenDay, onOpenApp }: Props) {
  const [tab, setTab] = useState<Measure>("screen");
  const { data: report, error, reload } = useReport(date ?? "this-week", () => weekReport(date), date === null);

  const first = report?.days[0]?.date;
  const last = report?.days.at(-1)?.date;
  const isThisWeek = report && first && last ? first <= report.today && report.today <= last : false;
  // Stepping forward into the week that contains today follows it again
  // (null), so the screen keeps refreshing and rolls over with the week.
  const forward = (to: string) => onDateChange(report && addDays(to, 6) >= report.today ? null : to);
  // App detail opens on the week's last day so far.
  const openApp =
    report && last ? (appId: string) => onOpenApp(appId, last < report.today ? last : null) : undefined;
  const openDay = (day: string) => onOpenDay(report && day === report.today ? null : day);

  return (
    <div className="flex flex-col gap-4">
      {report && first && last && (
        <Stepper
          label={weekLabel(first, last, report.today)}
          backLabel={strings.week.previous}
          forwardLabel={strings.week.next}
          canGoBack={report.firstDay !== null && first > report.firstDay}
          canGoForward={!isThisWeek && last < report.today}
          onBack={() => onDateChange(addDays(first, -1))}
          onForward={() => forward(addDays(last, 1))}
        />
      )}

      {error && <LoadError message={strings.loadErrorGeneric(error)} onRetry={reload} />}

      <MeasureTabs
        value={tab}
        onChange={setTab}
        screen={report && <ScreenTime report={report} isThisWeek={isThisWeek} onOpenDay={openDay} onOpenApp={openApp} />}
        background={
          report && (
            <>
              <p className="px-1 text-sm text-muted">{strings.week.backgroundIntro}</p>
              {report.background.length > 0 ? (
                <BackgroundList rows={report.background} onOpen={openApp} />
              ) : (
                <Empty>{strings.week.noBackground}</Empty>
              )}
            </>
          )
        }
      />
    </div>
  );
}

interface ScreenTimeProps {
  report: WeekReport;
  isThisWeek: boolean;
  onOpenDay: (date: string) => void;
  onOpenApp?: (appId: string) => void;
}

function ScreenTime({ report, isThisWeek, onOpenDay, onOpenApp }: ScreenTimeProps) {
  const than = isThisWeek ? strings.change.thanWeekSoFar : strings.change.thanWeekBefore;
  const change = changeText(report.totalMs, report.comparisonMs, than);
  return (
    <>
      <section className={`${card} flex flex-col items-center gap-1 px-4 py-6 text-center`}>
        <span className="text-4xl font-semibold tracking-tight">{formatDuration(report.totalMs)}</span>
        <span className="text-sm text-muted">{strings.week.totalCaption}</span>
        <span className="mt-2 text-sm">{strings.week.average(formatDuration(report.dailyAverageMs))}</span>
        {change && <span className="text-sm text-muted">{change}</span>}
      </section>

      <Section title={strings.week.chartTitle}>
        <WeekChart days={report.days} today={report.today} onOpenDay={onOpenDay} />
      </Section>

      <div className="grid grid-cols-2 gap-3">
        <Stat
          label={strings.week.mostActiveDay}
          value={report.mostActiveDay ? weekdayLong(report.mostActiveDay) : strings.week.none}
        />
        <Stat
          label={strings.week.peakHour}
          value={report.peakHour !== null ? hourRange(report.peakHour) : strings.week.none}
        />
      </div>

      <h3 className="px-1 text-sm font-semibold">{strings.week.topApps}</h3>
      {report.topApps.length > 0 ? (
        <ScreenTimeList rows={report.topApps} onOpen={onOpenApp} label={strings.week.topApps} />
      ) : (
        <Empty>{strings.week.noScreenTime}</Empty>
      )}
    </>
  );
}
