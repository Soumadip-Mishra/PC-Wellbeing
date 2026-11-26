import { useState, type ComponentType, type SVGProps } from "react";
import { CategoriesIcon, SettingsIcon, TodayIcon, WeekIcon } from "./components/Icons";
import { AppDetail } from "./screens/AppDetail";
import { Categories } from "./screens/Categories";
import { Today } from "./screens/Today";
import { Upcoming } from "./screens/Upcoming";
import { Week } from "./screens/Week";
import { strings } from "./strings";

type Screen = "today" | "week" | "categories" | "settings";

const NAV: { screen: Screen; label: string; Icon: ComponentType<SVGProps<SVGSVGElement>> }[] = [
  { screen: "today", label: strings.nav.today, Icon: TodayIcon },
  { screen: "week", label: strings.nav.week, Icon: WeekIcon },
  { screen: "categories", label: strings.nav.categories, Icon: CategoriesIcon },
  { screen: "settings", label: strings.nav.settings, Icon: SettingsIcon },
];

/** App detail opened from a list, on top of the screen it came from. */
interface Detail {
  appId: string;
  /** null follows today. */
  date: string | null;
}

export function App() {
  const [screen, setScreen] = useState<Screen>("today");
  // null means "follow today" or "follow this week".
  const [todayDate, setTodayDate] = useState<string | null>(null);
  const [weekDate, setWeekDate] = useState<string | null>(null);
  const [detail, setDetail] = useState<Detail | null>(null);

  const openApp = (appId: string, date: string | null) => setDetail({ appId, date });

  const go = (target: Screen) => {
    setDetail(null);
    setScreen(target);
  };

  let view;
  let viewKey: string = screen;
  if (detail) {
    viewKey = `detail-${detail.appId}`;
    view = (
      <AppDetail
        appId={detail.appId}
        date={detail.date}
        onDateChange={(date) => setDetail({ ...detail, date })}
        onBack={() => setDetail(null)}
      />
    );
  } else if (screen === "today") {
    view = (
      <Today
        date={todayDate}
        onDateChange={setTodayDate}
        onOpenApp={openApp}
      />
    );
  } else if (screen === "week") {
    view = (
      <Week
        date={weekDate}
        onDateChange={setWeekDate}
        onOpenDay={(date) => {
          setTodayDate(date);
          go("today");
        }}
        onOpenApp={openApp}
      />
    );
  } else if (screen === "categories") {
    view = <Categories />;
  } else {
    view = <Upcoming {...strings.upcoming.settings} icon={<SettingsIcon width={24} height={24} />} />;
  }

  return (
    <div className="flex h-full flex-col">
      <header className="mx-auto w-full max-w-[560px] px-5 pt-5 pb-3">
        <h1 className="text-lg font-semibold tracking-tight">{strings.appName}</h1>
      </header>

      <main className="flex-1 overflow-y-auto">
        <div key={viewKey} className="fade-in mx-auto w-full max-w-[560px] px-5 pb-6">
          {view}
        </div>
      </main>

      <nav aria-label={strings.nav.label} className="border-t border-border bg-surface">
        <ul className="mx-auto flex w-full max-w-[560px] px-2">
          {NAV.map(({ screen: target, label, Icon }) => {
            const current = target === screen;
            return (
              <li key={target} className="flex-1">
                <button
                  type="button"
                  aria-current={current ? "page" : undefined}
                  onClick={() => go(target)}
                  className={`flex w-full flex-col items-center gap-1 rounded-xl py-2.5 text-xs ${
                    current ? "font-semibold text-accent" : "text-muted hover:text-text"
                  }`}
                >
                  <Icon width={22} height={22} />
                  {label}
                </button>
              </li>
            );
          })}
        </ul>
      </nav>
    </div>
  );
}
