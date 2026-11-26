import { addDays, dayLabel } from "../lib/format";
import { strings } from "../strings";
import { Stepper } from "./Stepper";

interface Props {
  date: string;
  today: string;
  firstDay: string | null;
  onChange: (date: string) => void;
}

/** Steps through past days, from the first recorded day up to today. */
export function DateSwitcher({ date, today, firstDay, onChange }: Props) {
  return (
    <Stepper
      label={dayLabel(date, today)}
      backLabel={strings.date.previousDay}
      forwardLabel={strings.date.nextDay}
      canGoBack={firstDay !== null && date > firstDay}
      canGoForward={date < today}
      onBack={() => onChange(addDays(date, -1))}
      onForward={() => onChange(addDays(date, 1))}
    />
  );
}
