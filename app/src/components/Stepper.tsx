import { ChevronLeft, ChevronRight } from "./Icons";

interface Props {
  label: string;
  backLabel: string;
  forwardLabel: string;
  canGoBack: boolean;
  canGoForward: boolean;
  onBack: () => void;
  onForward: () => void;
}

/** A title between back and forward buttons, for stepping through days or weeks. */
export function Stepper({ label, backLabel, forwardLabel, canGoBack, canGoForward, onBack, onForward }: Props) {
  const button =
    "flex size-9 items-center justify-center rounded-full text-text hover:bg-track disabled:text-muted disabled:opacity-40 disabled:hover:bg-transparent";
  return (
    <div className="flex items-center justify-between">
      <button type="button" className={button} aria-label={backLabel} disabled={!canGoBack} onClick={onBack}>
        <ChevronLeft />
      </button>
      <h2 className="text-base font-semibold" aria-live="polite">
        {label}
      </h2>
      <button type="button" className={button} aria-label={forwardLabel} disabled={!canGoForward} onClick={onForward}>
        <ChevronRight />
      </button>
    </div>
  );
}
