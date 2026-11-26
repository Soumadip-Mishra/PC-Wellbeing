import { useEffect, useState, type ComponentType, type SVGProps } from "react";
import { AppMenu } from "./components/AppMenu";
import { Banners } from "./components/Banners";
import { CategoriesIcon, SettingsIcon, TodayIcon, WeekIcon } from "./components/Icons";
import { getSettings, onboardingStatus, type Onboarding as OnboardingState } from "./lib/api";
import { useLive } from "./lib/live";
import { applyTheme } from "./lib/theme";
import { AppDetail } from "./screens/AppDetail";
import { Categories } from "./screens/Categories";
import { Onboarding } from "./screens/Onboarding";
import { Settings } from "./screens/Settings";
import { Today } from "./screens/Today";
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
  const [onboarding, setOnboarding] = useState<OnboardingState | null>(null);
  const live = useLive();

  useEffect(() => {
    onboardingStatus()
      .then(setOnboarding)
      // Never lock the user out of the dashboard over a failed check.
      .catch(() => setOnboarding({ done: true, hasTray: true }));
    getSettings()
      .then((s) => applyTheme(s.theme))
      .catch(() => {});
  }, []);

  if (!onboarding) return null;
  if (!onboarding.done) {
    return <Onboarding hasTray={onboarding.hasTray} onDone={() => setOnboarding({ ...onboarding, done: true })} />;
  }
  return <Dashboard live={live} />;
}

function Dashboard({ live }: { live: ReturnType<typeof useLive> }) {
  const [screen, setScreen] = useState<Screen>("today");
  const [settingsFocus, setSettingsFocus] = useState<"permissions" | null>(null);
  // null means "follow today" or "follow this week".
  const [todayDate, setTodayDate] = useState<string | null>(null);
  const [weekDate, setWeekDate] = useState<string | null>(null);
  const [detail, setDetail] = useState<Detail | null>(null);

  const openApp = (appId: string, date: string | null) => setDetail({ appId, date });

  const go = (target: Screen) => {
    setDetail(null);
    setSettingsFocus(null);
    setScreen(target);
  };

  const openPermissions = () => {
    setDetail(null);
    setScreen("settings");
    setSettingsFocus("permissions");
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
    view = <Settings live={live} focus={settingsFocus} />;
  }

  return (
    <div className="flex h-full flex-col">
      <header className="mx-auto flex w-full max-w-[560px] items-center justify-between px-5 pt-4 pb-2">
        <h1 className="text-lg font-semibold tracking-tight">{strings.appName}</h1>
        <AppMenu paused={live?.pausedUntil != null} canPause={live?.tracker.state === "running"} />
      </header>

      <main className="flex-1 overflow-y-auto">
        <div className="mx-auto flex w-full max-w-[560px] flex-col gap-3 px-5 pb-6">
          <Banners live={live} onOpenPermissions={openPermissions} />
          <div key={viewKey} className="fade-in pt-1">
            {view}
          </div>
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
