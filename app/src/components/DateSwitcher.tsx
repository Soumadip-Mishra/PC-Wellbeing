import { addDays, dayLabel } from "../lib/format";
import { strings } from "../strings";
import { ChevronLeft, ChevronRight } from "./Icons";

interface Props {
  date: string;
  today: string;
  firstDay: string | null;
  onChange: (date: string) => void;
}

/** Steps through past days, from the first recorded day up to today. */
export function DateSwitcher({ date, today, firstDay, onChange }: Props) {
  const canGoBack = firstDay !== null && date > firstDay;
  const canGoForward = date < today;
  const button =
    "flex size-9 items-center justify-center rounded-full text-text hover:bg-track disabled:text-muted disabled:opacity-40 disabled:hover:bg-transparent";
  return (
    <div className="flex items-center justify-between">
      <button
        type="button"
        className={button}
        aria-label={strings.date.previousDay}
        disabled={!canGoBack}
        onClick={() => onChange(addDays(date, -1))}
      >
        <ChevronLeft />
      </button>
      <h2 className="text-base font-semibold" aria-live="polite">
        {dayLabel(date, today)}
      </h2>
      <button
        type="button"
        className={button}
        aria-label={strings.date.nextDay}
        disabled={!canGoForward}
        onClick={() => onChange(addDays(date, 1))}
      >
        <ChevronRight />
      </button>
    </div>
  );
}
