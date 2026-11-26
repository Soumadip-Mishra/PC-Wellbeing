import * as Tabs from "@radix-ui/react-tabs";
import type { ReactNode } from "react";
import { strings } from "../strings";

export type Measure = "screen" | "background";

const tabClass =
  "flex-1 rounded-full px-3 py-1.5 text-sm text-muted transition-colors data-[state=active]:bg-surface data-[state=active]:text-text data-[state=active]:shadow-sm";
const panelClass = "fade-in flex flex-col gap-4 focus-visible:outline-none";

interface Props {
  value: Measure;
  onChange: (value: Measure) => void;
  screen: ReactNode;
  background: ReactNode;
}

/** The Screen time and Background tabs shared by Today and Week. */
export function MeasureTabs({ value, onChange, screen, background }: Props) {
  return (
    <Tabs.Root value={value} onValueChange={(v) => onChange(v as Measure)} className="flex flex-col gap-4">
      <Tabs.List aria-label={strings.tabs.label} className="flex gap-1 rounded-full bg-track p-1">
        <Tabs.Trigger value="screen" className={tabClass}>
          {strings.tabs.screenTime}
        </Tabs.Trigger>
        <Tabs.Trigger value="background" className={tabClass}>
          {strings.tabs.background}
        </Tabs.Trigger>
      </Tabs.List>
      <Tabs.Content value="screen" className={panelClass}>
        {screen}
      </Tabs.Content>
      <Tabs.Content value="background" className={panelClass}>
        {background}
      </Tabs.Content>
    </Tabs.Root>
  );
}
