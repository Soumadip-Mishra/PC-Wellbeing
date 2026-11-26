import { useState } from "react";
import { BackgroundList, ScreenTimeList, type OpenApp } from "../components/AppList";
import { Empty, LoadError, card } from "../components/Card";
import { DateSwitcher } from "../components/DateSwitcher";
import { MeasureTabs, type Measure } from "../components/MeasureTabs";
import { Ring } from "../components/Ring";
import { StatusBanner } from "../components/StatusBanner";
import { dayReport, type DayReport } from "../lib/api";
import { changeText } from "../lib/format";
import { useReport } from "../lib/hooks";
import { ringSegments } from "../lib/ring";
import { strings } from "../strings";

interface Props {
  /** The day shown, or null to follow today so the screen rolls over at the day start. */
  date: string | null;
  onDateChange: (date: string | null) => void;
  /** Opens App detail on `date`, or following today when null. */
  onOpenApp: (appId: string, date: string | null) => void;
}

export function Today({ date, onDateChange, onOpenApp }: Props) {
  const [tab, setTab] = useState<Measure>("screen");
  const { data: report, error, reload } = useReport(date ?? "today", () => dayReport(date), date === null);

  const select = (d: string) => onDateChange(report && d === report.today ? null : d);
  const open: OpenApp | undefined = report
    ? (appId) => onOpenApp(appId, report.date === report.today ? null : report.date)
    : undefined;

  return (
    <div className="flex flex-col gap-4">
      <StatusBanner />

      {report && <DateSwitcher date={report.date} today={report.today} firstDay={report.firstDay} onChange={select} />}

      {error && <LoadError message={strings.loadError(error)} onRetry={reload} />}

      <MeasureTabs
        value={tab}
        onChange={setTab}
        screen={report && <ScreenTime report={report} onOpen={open} />}
        background={report && <Background report={report} onOpen={open} />}
      />
    </div>
  );
}

function ScreenTime({ report, onOpen }: { report: DayReport; onOpen?: OpenApp }) {
  const segments = ringSegments(report.foreground, report.foregroundTotalMs);
  const than = report.date === report.today ? strings.change.thanTodaySoFar : strings.change.thanDayBefore;
  const change = changeText(report.foregroundTotalMs, report.comparisonMs, than);
  return (
    <>
      <section className={`${card} flex flex-col items-center gap-3 px-4 py-6`}>
        <Ring segments={segments} totalMs={report.foregroundTotalMs} />
        {change && <p className="text-sm text-muted">{change}</p>}
      </section>
      {report.foreground.length > 0 ? (
        <ScreenTimeList rows={report.foreground} onOpen={onOpen} />
      ) : (
        <Empty>{strings.list.noScreenTime}</Empty>
      )}
    </>
  );
}

function Background({ report, onOpen }: { report: DayReport; onOpen?: OpenApp }) {
  return (
    <>
      <p className="px-1 text-sm text-muted">{strings.list.backgroundIntro}</p>
      {report.background.length > 0 ? (
        <BackgroundList rows={report.background} onOpen={onOpen} />
      ) : (
        <Empty>{strings.list.noBackground}</Empty>
      )}
    </>
  );
}
