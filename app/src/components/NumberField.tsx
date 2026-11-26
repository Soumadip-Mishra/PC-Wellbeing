import { useEffect, useId, useState } from "react";
import { strings } from "../strings";
import { Row } from "./Card";

interface Props {
  label: string;
  help?: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit: string;
  disabled?: boolean;
  onChange: (value: number) => void;
}

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

/** A number with − and + buttons. Typed values are applied on blur or Enter. */
export function NumberField({ label, help, value, min, max, step = 1, unit, disabled, onChange }: Props) {
  const id = useId();
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);

  const commit = (next: number) => {
    const rounded = clamp(Math.round(next / step) * step, min, max);
    setText(String(rounded));
    if (rounded !== value) onChange(rounded);
  };

  const stepButton =
    "flex size-8 items-center justify-center rounded-full text-lg leading-none text-text hover:bg-track disabled:opacity-40 disabled:hover:bg-transparent";
  return (
    <Row label={label} help={help} htmlFor={id}>
      <div className="flex items-center gap-1">
        <button
          type="button"
          className={stepButton}
          aria-label={strings.settings.decrease(label)}
          disabled={disabled || value <= min}
          onClick={() => commit(value - step)}
        >
          −
        </button>
        <input
          id={id}
          type="number"
          inputMode="decimal"
          min={min}
          max={max}
          step={step}
          value={text}
          disabled={disabled}
          onChange={(e) => setText(e.target.value)}
          onBlur={() => {
            const parsed = Number(text);
            if (text.trim() === "" || !Number.isFinite(parsed)) setText(String(value));
            else commit(parsed);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
          }}
          className="w-14 rounded-lg border border-border bg-surface px-1.5 py-1 text-center text-sm tabular-nums disabled:opacity-60"
        />
        <span className="w-7 text-sm text-muted">{unit}</span>
        <button
          type="button"
          className={stepButton}
          aria-label={strings.settings.increase(label)}
          disabled={disabled || value >= max}
          onClick={() => commit(value + step)}
        >
          +
        </button>
      </div>
    </Row>
  );
}
