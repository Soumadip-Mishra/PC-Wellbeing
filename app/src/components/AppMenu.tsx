import { useEffect, useRef, useState } from "react";
import { pauseTracking, requestQuit } from "../lib/api";
import { strings } from "../strings";
import { MoreIcon } from "./Icons";

interface Props {
  paused: boolean;
  canPause: boolean;
}

/** The menu at the top right: pause and quit, which also covers desktops without a tray. */
export function AppMenu({ paused, canPause }: Props) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    const items = () => Array.from(root.current?.querySelectorAll<HTMLElement>('[role="menuitem"]:not(:disabled)') ?? []);
    items()[0]?.focus();
    const onPointer = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
        trigger.current?.focus();
      } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const list = items();
        const i = list.indexOf(document.activeElement as HTMLElement);
        const next = (i + (e.key === "ArrowDown" ? 1 : -1) + list.length) % list.length;
        list[next]?.focus();
      }
    };
    document.addEventListener("pointerdown", onPointer);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", onPointer);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const choose = (action: () => Promise<void>) => {
    setOpen(false);
    action().catch(() => {});
  };

  const item = "block w-full px-4 py-2 text-left text-sm hover:bg-track focus-visible:bg-track disabled:opacity-50";
  return (
    <div ref={root} className="relative">
      <button
        ref={trigger}
        type="button"
        aria-label={strings.menu.label}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="flex size-9 items-center justify-center rounded-full text-muted hover:bg-track hover:text-text"
      >
        <MoreIcon />
      </button>
      {open && (
        <div
          role="menu"
          aria-label={strings.menu.label}
          className="fade-in absolute right-0 z-10 mt-1 min-w-56 overflow-hidden rounded-xl border border-border bg-surface py-1 shadow-lg"
        >
          <button
            type="button"
            role="menuitem"
            className={item}
            disabled={!canPause}
            onClick={() => choose(() => pauseTracking(paused ? null : 60))}
          >
            {paused ? strings.menu.resume : strings.menu.pause}
          </button>
          <button type="button" role="menuitem" className={item} onClick={() => choose(requestQuit)}>
            {strings.menu.quit}
          </button>
        </div>
      )}
    </div>
  );
}
