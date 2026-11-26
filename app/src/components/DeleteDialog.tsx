import { useEffect, useId, useRef, useState } from "react";
import { deleteAllData } from "../lib/api";
import { strings } from "../strings";
import { button } from "./Card";

interface Props {
  open: boolean;
  onClose: () => void;
  /** Called after a successful delete, with whether settings were reset. */
  onDeleted: (resetSettings: boolean) => void;
}

/** Confirms Delete all data, with the option to reset settings too. */
export function DeleteDialog({ open, onClose, onDeleted }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [reset, setReset] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const d = dialog.current;
    if (!d) return;
    if (open && !d.open) {
      setReset(false);
      setError(null);
      d.showModal();
    } else if (!open && d.open) {
      d.close();
    }
  }, [open]);

  const confirm = () => {
    setBusy(true);
    setError(null);
    deleteAllData(reset)
      .then(() => onDeleted(reset))
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setBusy(false));
  };

  return (
    <dialog
      ref={dialog}
      aria-labelledby={titleId}
      onClose={onClose}
      onCancel={(e) => {
        if (busy) e.preventDefault();
      }}
      className="m-auto w-[min(92vw,420px)] rounded-card border border-border bg-surface p-5 text-text shadow-xl"
    >
      <h2 id={titleId} className="text-lg font-semibold">
        {strings.deleteDialog.title}
      </h2>
      <p className="mt-2 text-sm text-muted">{strings.deleteDialog.body}</p>
      <label className="mt-4 flex items-start gap-2.5 text-sm">
        <input
          type="checkbox"
          checked={reset}
          disabled={busy}
          onChange={(e) => setReset(e.target.checked)}
          className="mt-0.5 size-4 accent-[var(--accent)]"
        />
        <span>
          <span className="block font-medium">{strings.deleteDialog.reset}</span>
          <span className="block text-muted">{strings.deleteDialog.resetHelp}</span>
        </span>
      </label>
      {error && (
        <p role="alert" className="mt-3 text-sm text-danger">
          {error}
        </p>
      )}
      <div className="mt-5 flex justify-end gap-2">
        <button type="button" className={button} disabled={busy} onClick={onClose} autoFocus>
          {strings.deleteDialog.cancel}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={confirm}
          className="rounded-full bg-danger px-4 py-1.5 text-sm font-semibold text-surface hover:opacity-90 disabled:opacity-60"
        >
          {strings.deleteDialog.confirm}
        </button>
      </div>
    </dialog>
  );
}
