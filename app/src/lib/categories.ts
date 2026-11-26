// The seven default categories, in the order lists show and bars stack them.
// Must match `Category` in crates/core/src/categories.rs.

import { strings } from "../strings";

export const CATEGORIES = [
  "productive",
  "communication",
  "social",
  "entertainment",
  "browsing",
  "utilities",
  "other",
] as const;

export type Category = (typeof CATEGORIES)[number];

/** The category's validated theme color, as a CSS value. */
export function categoryColor(category: Category): string {
  return `var(--cat-${category})`;
}

export function categoryLabel(category: Category): string {
  return strings.categories[category];
}
