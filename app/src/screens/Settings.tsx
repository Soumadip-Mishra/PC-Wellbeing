import { useEffect, useState } from "react";
import { CalendarFields } from "../components/CalendarFields";
import { LoadError, Row, SettingsGroup, button } from "../components/Card";
import { DeleteDialog } from "../components/DeleteDialog";
import { NumberField } from "../components/NumberField";
import { PermissionList } from "../components/PermissionCard";
import { Segmented } from "../components/Segmented";
import { SelectField } from "../components/SelectField";
import { Switch } from "../components/Switch";
import {
  calendarSettings,
  exportData,
  exportLogs,
  getSettings,
  pauseTracking,
  saveCalendar,
  saveSettings,
  timeZones,
  type CalendarSettings,
  type ExportFormat,
  type Live,
  type Settings as SettingsData,
  type Theme,
  type Zone,
} from "../lib/api";
import { clockTime, weekdayDate } from "../lib/format";
import { usePermissions } from "../lib/permissions";
import { applyTheme } from "../lib/theme";
import { strings } from "../strings";

const RETENTION_CHOICES = [30, 90, 180, 365];
const THEMES: Theme[] = ["system", "light", "dark"];

interface Props {
  live: Live | null;
  /** Scroll to this section when the screen opens. */
  focus: "permissions" | null;
}

export function Settings({ live, focus }: Props) {
  const [settings, setSettings] = useState<SettingsData | null>(null);
  const [calendar, setCalendar] = useState<CalendarSettings | null>(null);
  const [zones, setZones] = useState<Zone[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const perms = usePermissions();

  const load = () => {
    setLoadError(null);
    Promise.all([getSettings(), calendarSettings()])
      .then(([s, c]) => {
        setSettings(s);
        setCalendar(c);
      })
      .catch((e: unknown) => setLoadError(String(e)));
  };

  useEffect(() => {
    load();
    timeZones()
      .then(setZones)
      .catch(() => setZones([]));
  }, []);

  useEffect(() => {
    if (focus === "permissions" && settings) {
      document.getElementById("permissions")?.scrollIntoView({ block: "start" });
    }
  }, [focus, settings]);

  const run = (action: Promise<unknown>, onError?: () => void) => {
    setSaveError(null);
    action.catch((e: unknown) => {
      setSaveError(String(e));
      onError?.();
    });
  };

  const update = (change: Partial<SettingsData>) => {
    if (!settings) return;
    const next = { ...settings, ...change };
    setSettings(next);
    if (change.theme) applyTheme(change.theme);
    // Turning titles on or off changes which permissions are listed.
    const saved = saveSettings(next).then(() => {
      if (change.recordTitles !== undefined) perms.reload();
    });
    run(saved, load);
  };

  const exportAs = (format: ExportFormat | "logs") => {
    setNotice(null);
    run(
      (format === "logs" ? exportLogs() : exportData(format)).then((path) => {
        if (path) setNotice(strings.settings.saved(path));
      }),
    );
  };

  if (loadError) return <LoadError message={strings.loadErrorGeneric(loadError)} onRetry={load} />;
  if (!settings || !calendar) return null;

  const s = strings.settings;
  const autostart = perms.list?.find((p) => p.id === "autostart");
  const shown = calendar.pending?.config ?? calendar.current;
  const paused = live?.pausedUntil ?? null;
  const canPause = live?.tracker.state === "running";

  return (
    <div className="flex flex-col gap-6">
      {saveError && (
        <p role="alert" className="px-1 text-sm text-danger">
          {s.saveError(saveError)}
        </p>
      )}

      <SettingsGroup title={s.breaks}>
        <Switch
          checked={settings.breaksEnabled}
          label={s.breaksEnabled}
          description={s.breaksHelp}
          onChange={(breaksEnabled) => update({ breaksEnabled })}
        />
        <NumberField
          label={s.interval}
          value={settings.breakIntervalMins}
          min={1}
          max={240}
          unit={s.minutes}
          disabled={!settings.breaksEnabled}
          onChange={(breakIntervalMins) => update({ breakIntervalMins })}
        />
        <NumberField
          label={s.snooze}
          value={settings.snoozeMins}
          min={1}
          max={60}
          unit={s.minutes}
          disabled={!settings.breaksEnabled}
          onChange={(snoozeMins) => update({ snoozeMins })}
        />
      </SettingsGroup>

      <SettingsGroup title={s.tracking}>
        <Row label={s.pause} help={paused !== null && live ? s.pausedUntil(clockTime(paused, live.timeZone)) : s.pauseHelp}>
          <button
            type="button"
            className={button}
            disabled={!canPause}
            onClick={() => run(pauseTracking(paused !== null ? null : 60))}
          >
            {paused !== null ? s.resume : s.pauseHour}
          </button>
        </Row>
        <NumberField
          label={s.idle}
          help={s.idleHelp}
          value={settings.idleMins}
          min={1}
          max={60}
          unit={s.minutes}
          onChange={(idleMins) => update({ idleMins })}
        />
        <Switch
          checked={settings.recordTitles}
          label={s.recordTitles}
          description={s.recordTitlesHelp}
          onChange={(recordTitles) => update({ recordTitles })}
        />
        <NumberField
          label={s.cpu}
          help={s.cpuHelp}
          value={settings.cpuPercent}
          min={0.5}
          max={100}
          step={0.5}
          unit={s.percent}
          onChange={(cpuPercent) => update({ cpuPercent })}
        />
      </SettingsGroup>

      <SettingsGroup title={s.general}>
        {autostart && (
          <Switch
            checked={autostart.status === "granted"}
            label={s.startAtLogin}
            description={s.startAtLoginHelp}
            onChange={(enabled) => run(perms.startAtLogin(enabled))}
          />
        )}
        <Row label={s.theme}>
          <Segmented
            label={s.theme}
            value={settings.theme}
            options={THEMES.map((t) => ({ value: t, label: s.themes[t] }))}
            onChange={(theme) => update({ theme })}
          />
        </Row>
      </SettingsGroup>

      <SettingsGroup title={s.calendar}>
        <CalendarFields
          value={shown}
          zones={zones}
          onChange={(next) =>
            run(saveCalendar(next.timeZone, next.dayStartMinutes, next.weekStart).then(setCalendar), load)
          }
        />
        <p className="px-4 py-3 text-sm text-muted">
          {calendar.pending ? s.pending(weekdayDate(calendar.pending.effectiveDate)) : s.calendarNote}
        </p>
      </SettingsGroup>

      <section id="permissions" aria-labelledby="permissions-title" className="flex scroll-mt-4 flex-col gap-2">
        <h2 id="permissions-title" className="px-1 text-sm font-semibold">
          {s.permissions}
        </h2>
        <p className="px-1 text-sm text-muted">{s.permissionsIntro}</p>
        <PermissionList list={perms.list} error={perms.error} onGrant={perms.grant} />
      </section>

      <SettingsGroup title={s.data}>
        <p className="px-4 py-3 text-sm text-muted">{s.dataIntro}</p>
        <SelectField
          label={s.retention}
          value={settings.retentionDays}
          options={(RETENTION_CHOICES.includes(settings.retentionDays)
            ? RETENTION_CHOICES
            : [...RETENTION_CHOICES, settings.retentionDays].sort((a, b) => a - b)
          ).map((d) => ({ value: d, label: s.days(d) }))}
          onChange={(retentionDays) => update({ retentionDays })}
        />
        <Row label={s.export} help={s.exportHelp}>
          <div className="flex gap-2">
            <button type="button" className={button} onClick={() => exportAs("csv")}>
              {s.exportCsv}
            </button>
            <button type="button" className={button} onClick={() => exportAs("json")}>
              {s.exportJson}
            </button>
          </div>
        </Row>
        <Row label={s.exportLogs} help={s.exportLogsHelp}>
          <button type="button" className={button} onClick={() => exportAs("logs")}>
            {s.exportLogs}
          </button>
        </Row>
        {notice && (
          <p role="status" className="px-4 py-3 text-sm break-all">
            {notice}
          </p>
        )}
        <Row label={s.deleteAll} help={s.deleteHelp}>
          <button
            type="button"
            onClick={() => setDeleting(true)}
            className="rounded-full border border-danger px-3.5 py-1.5 text-sm font-medium text-danger hover:bg-track"
          >
            {s.deleteAll}
          </button>
        </Row>
      </SettingsGroup>

      <DeleteDialog
        open={deleting}
        onClose={() => setDeleting(false)}
        onDeleted={(reset) => {
          setDeleting(false);
          setNotice(strings.deleteDialog.done);
          if (reset) applyTheme("system");
          load();
        }}
      />
    </div>
  );
}
