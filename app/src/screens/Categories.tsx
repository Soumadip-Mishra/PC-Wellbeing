import { useState } from "react";
import { AppIcon } from "../components/AppIcon";
import { LoadError, card } from "../components/Card";
import { CategorySelect } from "../components/CategorySelect";
import { ChevronRight } from "../components/Icons";
import { categoriesReport, setAppCategory, type CategorySummary } from "../lib/api";
import { categoryColor, categoryLabel, type Category } from "../lib/categories";
import { formatDuration } from "../lib/format";
import { useReport } from "../lib/hooks";
import { strings } from "../strings";

export function Categories() {
  const { data, error, reload } = useReport("categories", categoriesReport, true);
  const [open, setOpen] = useState<Category | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);

  const move = (appId: string, category: Category | null) => {
    setSaveError(null);
    setAppCategory(appId, category)
      .then(reload)
      .catch((e: unknown) => setSaveError(String(e)));
  };

  return (
    <div className="flex flex-col gap-4">
      <p className="px-1 text-sm text-muted">{strings.categoryScreen.intro}</p>
      {error && <LoadError message={strings.loadErrorGeneric(error)} onRetry={reload} />}
      {saveError && <p role="alert" className="px-1 text-sm text-muted">{strings.detail.saveError(saveError)}</p>}
      {data && (
        <ul className={`${card} divide-y divide-border overflow-hidden`}>
          {data.map((summary) => (
            <CategoryRow
              key={summary.category}
              summary={summary}
              expanded={open === summary.category}
              onToggle={() => setOpen(open === summary.category ? null : summary.category)}
              onMove={move}
            />
          ))}
        </ul>
      )}
    </div>
  );
}

interface RowProps {
  summary: CategorySummary;
  expanded: boolean;
  onToggle: () => void;
  onMove: (appId: string, category: Category | null) => void;
}

function CategoryRow({ summary, expanded, onToggle, onMove }: RowProps) {
  const { category, todayMs, weekMs, apps } = summary;
  const panelId = `category-${category}`;
  return (
    <li>
      <button
        type="button"
        aria-expanded={expanded}
        aria-controls={panelId}
        onClick={onToggle}
        className="flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-track/60"
      >
        <span className="size-3 shrink-0 rounded-full" style={{ background: categoryColor(category) }} aria-hidden="true" />
        <span className="min-w-0 flex-1">
          <span className="block text-[15px]">{categoryLabel(category)}</span>
          <span className="block text-xs text-muted">{strings.categoryScreen.apps(apps.length)}</span>
        </span>
        <span className="grid grid-cols-2 gap-4 text-right text-sm tabular-nums">
          <span>
            <span className="block text-[11px] text-muted">{strings.categoryScreen.today}</span>
            {formatDuration(todayMs)}
          </span>
          <span>
            <span className="block text-[11px] text-muted">{strings.categoryScreen.week}</span>
            {formatDuration(weekMs)}
          </span>
        </span>
        <ChevronRight
          className={`shrink-0 text-muted transition-transform ${expanded ? "rotate-90" : ""}`}
          width={18}
          height={18}
        />
      </button>
      {expanded && (
        <div id={panelId} className="fade-in border-t border-border bg-bg/40">
          {apps.length === 0 ? (
            <p className="px-4 py-4 text-sm text-muted">{strings.categoryScreen.noApps}</p>
          ) : (
            <ul className="divide-y divide-border">
              {apps.map((app) => (
                <li key={app.appId} className="flex items-center gap-3 px-4 py-2.5">
                  <AppIcon appId={app.appId} name={app.name} kind={app.kind} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm">{app.name}</span>
                    <span className="block text-xs text-muted tabular-nums">{formatDuration(app.weekMs)}</span>
                  </span>
                  {app.kind === "app" ? (
                    <CategorySelect
                      category={category}
                      userSet={app.userSet}
                      label={strings.categoryScreen.moveLabel(app.name)}
                      onChange={(next) => onMove(app.appId, next)}
                    />
                  ) : (
                    <span className="text-xs text-muted">{strings.categoryScreen.fixed}</span>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </li>
  );
}
