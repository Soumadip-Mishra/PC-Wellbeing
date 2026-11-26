import { useState } from "react";
import { AppIcon } from "../components/AppIcon";
import { LoadError, Section, Stat, card } from "../components/Card";
import { CategorySelect } from "../components/CategorySelect";
import { DailyChart, HourlyChart } from "../components/Charts";
import { DateSwitcher } from "../components/DateSwitcher";
import { ChevronLeft } from "../components/Icons";
import { Switch } from "../components/Switch";
import { appDetail, setAppCategory, setAppExcluded } from "../lib/api";
import type { Category } from "../lib/categories";
import { formatDuration } from "../lib/format";
import { useReport } from "../lib/hooks";
import { strings } from "../strings";

interface Props {
  appId: string;
  /** The day shown, or null for today. */
  date: string | null;
  onDateChange: (date: string | null) => void;
  onBack: () => void;
}

export function AppDetail({ appId, date, onDateChange, onBack }: Props) {
  const { data: d, error, reload } = useReport(`${appId}|${date ?? "today"}`, () => appDetail(appId, date), date === null);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  const save = (change: Promise<void>) => {
    setSaving(true);
    setSaveError(null);
    change
      .then(reload)
      .catch((e: unknown) => setSaveError(String(e)))
      .finally(() => setSaving(false));
  };

  const isApp = d?.kind === "app";

  return (
    <div className="flex flex-col gap-4">
      <button
        type="button"
        onClick={onBack}
        className="-ml-2 flex w-fit items-center gap-1 rounded-full py-1 pr-3 pl-1 text-sm text-muted hover:bg-track hover:text-text"
      >
        <ChevronLeft />
        {strings.detail.back}
      </button>

      {error && <LoadError message={strings.loadErrorGeneric(error)} onRetry={reload} />}

      {d && (
        <>
          <header className="flex items-center gap-4">
            <AppIcon appId={d.appId} name={d.name} kind={d.kind} large />
            <div className="min-w-0 flex-1">
              <h2 className="truncate text-xl font-semibold tracking-tight">{d.name}</h2>
              {isApp && (
                <div className="mt-1.5 flex items-center gap-2 text-sm text-muted">
                  <span>{strings.detail.category}</span>
                  <CategorySelect
                    category={d.category}
                    userSet={d.userSet}
                    label={strings.detail.category}
                    disabled={saving}
                    onChange={(category: Category | null) => save(setAppCategory(d.appId, category))}
                  />
                </div>
              )}
            </div>
          </header>

          {saveError && <p role="alert" className="text-sm text-muted">{strings.detail.saveError(saveError)}</p>}

          <DateSwitcher
            date={d.date}
            today={d.today}
            firstDay={d.firstDay}
            onChange={(next) => onDateChange(next === d.today ? null : next)}
          />

          <div className="grid grid-cols-2 gap-3">
            <Stat label={strings.detail.foreground} value={formatDuration(d.foregroundMs)} />
            <Stat label={strings.detail.background} value={formatDuration(d.backgroundMs)} />
            <Stat label={strings.detail.sessions} value={String(d.sessions)} />
            <Stat label={strings.detail.longest} value={formatDuration(d.longestSessionMs)} />
          </div>

          <Section title={strings.detail.hourly}>
            <HourlyChart hours={d.hours} date={d.date} today={d.today} />
          </Section>

          <Section title={strings.detail.week} aside={strings.detail.average(formatDuration(d.dailyAverageMs))}>
            <DailyChart days={d.days} averageMs={d.dailyAverageMs} today={d.today} />
          </Section>

          {isApp ? (
            <div className={`${card} overflow-hidden`}>
              <Switch
                checked={d.excluded}
                label={strings.detail.exclude}
                description={strings.detail.excludeHelp}
                disabled={saving}
                onChange={(excluded) => save(setAppExcluded(d.appId, excluded))}
              />
            </div>
          ) : (
            <p className="px-1 text-sm text-muted">{strings.detail.noDetails}</p>
          )}
        </>
      )}
    </div>
  );
}
