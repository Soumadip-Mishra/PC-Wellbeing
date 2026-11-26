import { CATEGORIES, categoryLabel, type Category } from "../lib/categories";
import { strings } from "../strings";

const SUGGESTED = "__suggested";

interface Props {
  category: Category;
  /** The user picked `category`; offers going back to the suggestion. */
  userSet: boolean;
  label: string;
  disabled?: boolean;
  onChange: (category: Category | null) => void;
}

/** Picks an app's category; `null` returns it to the automatic suggestion. */
export function CategorySelect({ category, userSet, label, disabled, onChange }: Props) {
  return (
    <select
      aria-label={label}
      value={category}
      disabled={disabled}
      onChange={(e) => {
        const value = e.target.value;
        onChange(value === SUGGESTED ? null : (value as Category));
      }}
      className="rounded-lg border border-border bg-surface px-2 py-1 text-sm text-text hover:bg-track disabled:opacity-60"
    >
      {CATEGORIES.map((c) => (
        <option key={c} value={c}>
          {categoryLabel(c)}
        </option>
      ))}
      {userSet && <option value={SUGGESTED}>{strings.detail.useSuggested}</option>}
    </select>
  );
}
