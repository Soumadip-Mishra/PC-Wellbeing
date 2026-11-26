interface Props<T extends string> {
  label: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}

/** A small set of mutually exclusive choices, as a radio group. */
export function Segmented<T extends string>({ label, value, options, onChange }: Props<T>) {
  return (
    <div role="radiogroup" aria-label={label} className="flex rounded-full bg-track p-0.5">
      {options.map((o) => {
        const checked = o.value === value;
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={checked}
            tabIndex={checked ? 0 : -1}
            onClick={() => onChange(o.value)}
            onKeyDown={(e) => {
              const i = options.findIndex((x) => x.value === value);
              const move = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
              if (!move) return;
              e.preventDefault();
              const index = (i + move + options.length) % options.length;
              const next = options[index];
              if (next) {
                onChange(next.value);
                (e.currentTarget.parentElement?.children[index] as HTMLElement | undefined)?.focus();
              }
            }}
            className={`rounded-full px-3 py-1 text-sm ${
              checked ? "bg-surface font-medium text-text shadow-sm" : "text-muted hover:text-text"
            }`}
          >
            {o.label}
          </button>
        );
      })}
    </div>
  );
}
