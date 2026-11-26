import { useId } from "react";
import { Row } from "./Card";

export interface Option<T extends string | number> {
  value: T;
  label: string;
}

interface Props<T extends string | number> {
  label: string;
  help?: string;
  value: T;
  options: Option<T>[];
  disabled?: boolean;
  onChange: (value: T) => void;
}

export const selectClass =
  "max-w-full rounded-lg border border-border bg-surface px-2 py-1.5 text-sm text-text hover:bg-track disabled:opacity-60";

/** A labeled native select; numbers come back as numbers. */
export function SelectField<T extends string | number>({ label, help, value, options, disabled, onChange }: Props<T>) {
  const id = useId();
  return (
    <Row label={label} help={help} htmlFor={id}>
      <select
        id={id}
        value={String(value)}
        disabled={disabled}
        onChange={(e) => {
          const picked = options.find((o) => String(o.value) === e.target.value);
          if (picked) onChange(picked.value);
        }}
        className={`${selectClass} min-w-0 sm:max-w-64`}
      >
        {options.map((o) => (
          <option key={String(o.value)} value={String(o.value)}>
            {o.label}
          </option>
        ))}
      </select>
    </Row>
  );
}
