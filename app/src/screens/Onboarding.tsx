import { useEffect, useState, type ReactNode } from "react";
import { CalendarFields } from "../components/CalendarFields";
import { button, card, primaryButton } from "../components/Card";
import { CheckIcon, InfoIcon, LockIcon } from "../components/Icons";
import { PermissionList } from "../components/PermissionCard";
import { calendarSettings, finishOnboarding, saveCalendar, timeZones, type CalendarConfig, type Zone } from "../lib/api";
import { usePermissions } from "../lib/permissions";
import { strings } from "../strings";

type Step = "welcome" | "calendar" | "permissions" | "done";
const STEPS: Step[] = ["welcome", "calendar", "permissions", "done"];

interface Props {
  hasTray: boolean;
  onDone: () => void;
}

/** First run: the privacy promise, the calendar, the permissions, then the dashboard. */
export function Onboarding({ hasTray, onDone }: Props) {
  const [step, setStep] = useState<Step>("welcome");
  const [calendar, setCalendar] = useState<CalendarConfig | null>(null);
  const [zones, setZones] = useState<Zone[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const perms = usePermissions();
  const t = strings.onboarding;
  const index = STEPS.indexOf(step);

  useEffect(() => {
    calendarSettings()
      .then((c) => setCalendar(c.pending?.config ?? c.current))
      .catch((e: unknown) => setError(String(e)));
    timeZones()
      .then(setZones)
      .catch(() => setZones([]));
  }, []);

  const go = (next: Step) => {
    setError(null);
    setStep(next);
  };

  const save = (action: Promise<unknown>, next: () => void) => {
    setBusy(true);
    setError(null);
    action
      .then(next)
      .catch((e: unknown) => setError(t.saveError(String(e))))
      .finally(() => setBusy(false));
  };

  const forward = () => {
    if (step === "welcome") go("calendar");
    else if (step === "calendar" && calendar)
      save(saveCalendar(calendar.timeZone, calendar.dayStartMinutes, calendar.weekStart), () => go("permissions"));
    else if (step === "permissions") go("done");
    else save(finishOnboarding(), onDone);
  };

  let body: ReactNode;
  if (step === "welcome") {
    body = (
      <Intro title={t.welcomeTitle} text={t.welcomeBody}>
        <ul className={`${card} flex flex-col gap-3 px-4 py-4`}>
          {t.privacy.map((line) => (
            <li key={line} className="flex gap-2.5 text-[15px]">
              <LockIcon className="mt-0.5 shrink-0 text-accent" />
              {line}
            </li>
          ))}
        </ul>
      </Intro>
    );
  } else if (step === "calendar") {
    body = (
      <Intro title={t.calendarTitle} text={t.calendarBody}>
        <div className={`${card} divide-y divide-border overflow-hidden`}>
          {calendar && <CalendarFields value={calendar} zones={zones} disabled={busy} onChange={setCalendar} />}
        </div>
      </Intro>
    );
  } else if (step === "permissions") {
    body = (
      <Intro title={t.permissionsTitle} text={t.permissionsBody}>
        <PermissionList list={perms.list} error={perms.error} onGrant={perms.grant} />
        {!hasTray && (
          <p className="flex gap-2.5 rounded-card border border-border bg-accent-soft px-4 py-3 text-sm">
            <InfoIcon className="mt-px shrink-0 text-accent" />
            {t.noTray}
          </p>
        )}
      </Intro>
    );
  } else {
    body = (
      <Intro title={t.doneTitle} text={t.doneBody}>
        <span className="flex size-14 items-center justify-center self-center rounded-full bg-accent-soft text-accent">
          <CheckIcon width={28} height={28} />
        </span>
      </Intro>
    );
  }

  return (
    <div className="flex h-full flex-col">
      <main className="flex-1 overflow-y-auto">
        <div key={step} className="fade-in mx-auto flex w-full max-w-[560px] flex-col gap-5 px-5 pt-8 pb-6">
          <p className="text-sm text-muted" aria-live="polite">
            {t.step(index + 1, STEPS.length)}
          </p>
          {body}
          {error && (
            <p role="alert" className="text-sm text-danger">
              {error}
            </p>
          )}
        </div>
      </main>
      <footer className="border-t border-border bg-surface">
        <div className="mx-auto flex w-full max-w-[560px] items-center justify-between px-5 py-3">
          {index > 0 && step !== "done" ? (
            <button type="button" className={button} disabled={busy} onClick={() => go(STEPS[index - 1] ?? "welcome")}>
              {t.back}
            </button>
          ) : (
            <span />
          )}
          <button
            type="button"
            className={primaryButton}
            disabled={busy || (step === "calendar" && !calendar)}
            onClick={forward}
          >
            {step === "welcome" ? t.start : step === "done" ? t.finish : t.next}
          </button>
        </div>
      </footer>
    </div>
  );
}

function Intro({ title, text, children }: { title: string; text: string; children: ReactNode }) {
  return (
    <>
      <header>
        <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
        <p className="mt-2 text-[15px] text-muted">{text}</p>
      </header>
      {children}
    </>
  );
}
