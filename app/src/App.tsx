import { useState, type ComponentType, type SVGProps } from "react";
import { CategoriesIcon, SettingsIcon, TodayIcon, WeekIcon } from "./components/Icons";
import { Today } from "./screens/Today";
import { Upcoming } from "./screens/Upcoming";
import { strings } from "./strings";

type Screen = "today" | "week" | "categories" | "settings";

const NAV: { screen: Screen; label: string; Icon: ComponentType<SVGProps<SVGSVGElement>> }[] = [
  { screen: "today", label: strings.nav.today, Icon: TodayIcon },
  { screen: "week", label: strings.nav.week, Icon: WeekIcon },
  { screen: "categories", label: strings.nav.categories, Icon: CategoriesIcon },
  { screen: "settings", label: strings.nav.settings, Icon: SettingsIcon },
];

function ScreenView({ screen }: { screen: Screen }) {
  switch (screen) {
    case "today":
      return <Today />;
    case "week":
      return <Upcoming {...strings.upcoming.week} icon={<WeekIcon width={24} height={24} />} />;
    case "categories":
      return (
        <Upcoming {...strings.upcoming.categories} icon={<CategoriesIcon width={24} height={24} />} />
      );
    case "settings":
      return <Upcoming {...strings.upcoming.settings} icon={<SettingsIcon width={24} height={24} />} />;
  }
}

export function App() {
  const [screen, setScreen] = useState<Screen>("today");

  return (
    <div className="flex h-full flex-col">
      <header className="mx-auto w-full max-w-[560px] px-5 pt-5 pb-3">
        <h1 className="text-lg font-semibold tracking-tight">{strings.appName}</h1>
      </header>

      <main className="flex-1 overflow-y-auto">
        <div key={screen} className="fade-in mx-auto w-full max-w-[560px] px-5 pb-6">
          <ScreenView screen={screen} />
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
                  onClick={() => setScreen(target)}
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
