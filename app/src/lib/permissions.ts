import { useCallback, useEffect, useRef, useState } from "react";
import { grantPermission, permissions as loadPermissions, setStartAtLogin, type Permission, type PermissionId } from "./api";

/** Permissions are checked again this often, and whenever the window gains focus. */
const RECHECK_MS = 5 * 60_000;
/** After a Grant that finishes in System Settings, check this often... */
const FOLLOW_UP_MS = 2_000;
/** ...for this long, so the card turns Granted without leaving the page. */
const FOLLOW_UP_FOR_MS = 2 * 60_000;

/** Live permission statuses with actions that keep them up to date. */
export function usePermissions() {
  const [list, setList] = useState<Permission[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const followUp = useRef<{ timer: ReturnType<typeof setInterval>; until: number } | null>(null);

  const load = useCallback(() => {
    loadPermissions()
      .then((next) => {
        setList(next);
        setError(null);
      })
      .catch((e: unknown) => setError(String(e)));
  }, []);

  const stopFollowUp = useCallback(() => {
    if (followUp.current) clearInterval(followUp.current.timer);
    followUp.current = null;
  }, []);

  useEffect(() => {
    load();
    const timer = setInterval(load, RECHECK_MS);
    window.addEventListener("focus", load);
    return () => {
      clearInterval(timer);
      stopFollowUp();
      window.removeEventListener("focus", load);
    };
  }, [load, stopFollowUp]);

  /** Checks one permission again every few seconds until it is granted or time runs out. */
  const watch = (id: PermissionId) => {
    stopFollowUp();
    const timer = setInterval(() => {
      if (!followUp.current || Date.now() > followUp.current.until) return stopFollowUp();
      loadPermissions()
        .then((next) => {
          setList(next);
          if (next.find((p) => p.id === id)?.status !== "missing") stopFollowUp();
        })
        .catch(() => {});
    }, FOLLOW_UP_MS);
    followUp.current = { timer, until: Date.now() + FOLLOW_UP_FOR_MS };
  };

  const replace = (updated: Permission) => {
    setList((prev) => prev?.map((p) => (p.id === updated.id ? updated : p)) ?? [updated]);
    if (updated.status === "missing") watch(updated.id);
  };

  const grant = (id: PermissionId) => grantPermission(id).then(replace);
  const startAtLogin = (enabled: boolean) => setStartAtLogin(enabled).then(replace);

  return { list, error, grant, startAtLogin, reload: load };
}
