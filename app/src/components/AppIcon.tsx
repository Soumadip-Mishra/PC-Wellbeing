import { useState } from "react";
import { iconUrl, type AppKind } from "../lib/api";
import { SystemIcon, UnknownIcon } from "./Icons";

interface Props {
  appId: string;
  name: string;
  kind: AppKind;
}

/**
 * The app's installed icon, or its first letter on a soft tile when it has
 * none. System and Unknown app get symbols instead.
 */
export function AppIcon({ appId, name, kind }: Props) {
  const [failed, setFailed] = useState(false);
  const tile =
    "flex size-9 shrink-0 items-center justify-center rounded-[10px] bg-track text-muted";

  if (kind === "system") {
    return (
      <span className={tile}>
        <SystemIcon />
      </span>
    );
  }
  if (kind === "unknown") {
    return (
      <span className={tile}>
        <UnknownIcon />
      </span>
    );
  }
  if (failed) {
    return (
      <span className={`${tile} text-base font-semibold`} aria-hidden="true">
        {name.trim().charAt(0).toUpperCase() || "?"}
      </span>
    );
  }
  return (
    <img
      src={iconUrl(appId)}
      alt=""
      className="size-9 shrink-0 object-contain"
      draggable={false}
      onError={() => setFailed(true)}
    />
  );
}
