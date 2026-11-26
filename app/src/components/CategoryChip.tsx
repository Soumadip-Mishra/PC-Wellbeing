import { categoryColor, categoryLabel, type Category } from "../lib/categories";

/** A category's color dot with its name; the color is never shown alone. */
export function CategoryChip({ category }: { category: Category }) {
  return (
    <span className="inline-flex shrink-0 items-center gap-1 rounded-full bg-track px-1.5 py-0.5 text-[11px] text-muted">
      <span className="size-2 rounded-full" style={{ background: categoryColor(category) }} aria-hidden="true" />
      {categoryLabel(category)}
    </span>
  );
}
