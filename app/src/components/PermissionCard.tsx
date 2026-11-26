import { useState } from "react";
import type { Permission, PermissionId, PermissionStatus } from "../lib/api";
import { strings } from "../strings";
import { button, card } from "./Card";
import { CheckIcon } from "./Icons";

const chip: Record<PermissionStatus, string> = {
  granted: "bg-accent-soft text-accent",
  missing: "bg-track text-danger",
  needsRelogin: "bg-track text-muted",
};

interface Props {
  permission: Permission;
  onGrant: (id: PermissionId) => Promise<void>;
}

/** One permission: why it is needed, its live status and a Grant button. */
export function PermissionCard({ permission, onGrant }: Props) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const text = strings.permissions[permission.id];
  const { status } = permission;

  const grant = () => {
    setBusy(true);
    setError(null);
    onGrant(permission.id)
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setBusy(false));
  };

  return (
    <div className={`${card} px-4 py-3`}>
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <h3 className="text-[15px] font-medium">{text.title}</h3>
          <p className="mt-0.5 text-sm text-muted">{text.reason}</p>
        </div>
        <span
          className={`flex shrink-0 items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-medium ${chip[status]}`}
        >
          {status === "granted" && <CheckIcon width={14} height={14} />}
          {strings.permissions.status[status]}
        </span>
      </div>
      {status === "needsRelogin" && <p className="mt-2 text-sm">{strings.permissions.relogin}</p>}
      {status === "missing" && (
        <button type="button" className={`${button} mt-3`} disabled={busy} onClick={grant}>
          {busy ? strings.permissions.working : strings.permissions.grant}
        </button>
      )}
      {error && (
        <p role="alert" className="mt-2 text-sm text-danger">
          {strings.permissions.error(error)}
        </p>
      )}
    </div>
  );
}

/** Every permission card, or a note when the OS needs none. */
export function PermissionList({
  list,
  error,
  onGrant,
}: {
  list: Permission[] | null;
  error: string | null;
  onGrant: (id: PermissionId) => Promise<void>;
}) {
  if (error) return <p role="alert" className="px-1 text-sm text-danger">{strings.loadErrorGeneric(error)}</p>;
  if (!list) return null;
  if (list.length === 0) return <p className="px-1 text-sm text-muted">{strings.permissions.noneNeeded}</p>;
  return (
    <div className="flex flex-col gap-3">
      {list.map((p) => (
        <PermissionCard key={p.id} permission={p} onGrant={onGrant} />
      ))}
    </div>
  );
}
