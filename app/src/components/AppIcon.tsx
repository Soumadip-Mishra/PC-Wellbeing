import { useState } from "react";
import { iconUrl, type AppKind } from "../lib/api";
import { SystemIcon, UnknownIcon } from "./Icons";

interface Props {
  appId: string;
  name: string;
  kind: AppKind;
  large?: boolean;
}

/**
 * The app's installed icon, or its first letter on a soft tile when it has
 * none. System and Unknown app get symbols instead.
 */
export function AppIcon({ appId, name, kind, large = false }: Props) {
  const [failed, setFailed] = useState(false);
  const size = large ? "size-14 rounded-2xl" : "size-9 rounded-[10px]";
  const tile = `flex ${size} shrink-0 items-center justify-center bg-track text-muted`;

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
      <span className={`${tile} ${large ? "text-2xl" : "text-base"} font-semibold`} aria-hidden="true">
        {name.trim().charAt(0).toUpperCase() || "?"}
      </span>
    );
  }
  return (
    <img
      src={iconUrl(appId)}
      alt=""
      className={`${large ? "size-14" : "size-9"} shrink-0 object-contain`}
      draggable={false}
      onError={() => setFailed(true)}
    />
  );
}
