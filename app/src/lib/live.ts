import { useEffect, useState } from "react";
import { liveStatus, onLive, type Live } from "./api";

/**
 * The tracker's live snapshot: loaded once, then updated by every `live`
 * event. An event that arrives before the first load wins, since it is newer.
 */
export function useLive(): Live | null {
  const [live, setLive] = useState<Live | null>(null);
  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | null = null;
    onLive((next) => {
      if (alive) setLive(next);
    })
      .then((stop) => {
        if (alive) unlisten = stop;
        else stop();
      })
      .catch(() => {});
    liveStatus()
      .then((first) => {
        if (alive) setLive((prev) => prev ?? first);
      })
      .catch(() => {});
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);
  return live;
}
