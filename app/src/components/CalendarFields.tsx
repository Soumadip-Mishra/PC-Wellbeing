import type { CalendarConfig, Zone } from "../lib/api";
import { minutesLabel } from "../lib/format";
import { strings } from "../strings";
import { SelectField, type Option } from "./SelectField";

/** Day starts offered: every hour from midnight to noon. */
const DAY_STARTS = Array.from({ length: 13 }, (_, h) => h * 60);

interface Props {
  value: CalendarConfig;
  zones: Zone[] | null;
  disabled?: boolean;
  onChange: (value: CalendarConfig) => void;
}

/** Time zone, day start and week start, shared by onboarding and Settings. */
export function CalendarFields({ value, zones, disabled, onChange }: Props) {
  const zoneOptions: Option<string>[] = (zones ?? []).map((z) => ({ value: z.name, label: z.label }));
  if (!zoneOptions.some((o) => o.value === value.timeZone)) {
    zoneOptions.unshift({ value: value.timeZone, label: value.zoneLabel });
  }
  const starts = DAY_STARTS.includes(value.dayStartMinutes)
    ? DAY_STARTS
    : [...DAY_STARTS, value.dayStartMinutes].sort((a, b) => a - b);

  return (
    <>
      <SelectField
        label={strings.settings.timeZone}
        value={value.timeZone}
        options={zoneOptions}
        disabled={disabled || zones === null}
        onChange={(timeZone) => {
          const label = zones?.find((z) => z.name === timeZone)?.label ?? timeZone;
          onChange({ ...value, timeZone, zoneLabel: label });
        }}
      />
      <SelectField
        label={strings.settings.dayStart}
        help={strings.settings.dayStartHelp}
        value={value.dayStartMinutes}
        options={starts.map((m) => ({ value: m, label: minutesLabel(m) }))}
        disabled={disabled}
        onChange={(dayStartMinutes) => onChange({ ...value, dayStartMinutes })}
      />
      <SelectField
        label={strings.settings.weekStart}
        value={value.weekStart}
        options={strings.settings.weekdays.map((label, i) => ({ value: i, label }))}
        disabled={disabled}
        onChange={(weekStart) => onChange({ ...value, weekStart })}
      />
    </>
  );
}
