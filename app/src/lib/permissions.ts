import { useCallback, useEffect, useState } from "react";
import { grantPermission, permissions as loadPermissions, setStartAtLogin, type Permission, type PermissionId } from "./api";

/** Permissions are checked again this often, and whenever the window gains focus. */
const RECHECK_MS = 5 * 60_000;

/** Live permission statuses with actions that keep them up to date. */
export function usePermissions() {
  const [list, setList] = useState<Permission[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    loadPermissions()
      .then((next) => {
        setList(next);
        setError(null);
      })
      .catch((e: unknown) => setError(String(e)));
  }, []);

  useEffect(() => {
    load();
    const timer = setInterval(load, RECHECK_MS);
    window.addEventListener("focus", load);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", load);
    };
  }, [load]);

  const replace = (updated: Permission) =>
    setList((prev) => prev?.map((p) => (p.id === updated.id ? updated : p)) ?? [updated]);

  const grant = (id: PermissionId) => grantPermission(id).then(replace);
  const startAtLogin = (enabled: boolean) => setStartAtLogin(enabled).then(replace);

  return { list, error, grant, startAtLogin };
}
