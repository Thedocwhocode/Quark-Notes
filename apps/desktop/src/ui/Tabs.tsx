import { useRef, type CSSProperties, type ReactNode } from "react";
import "@material/web/tabs/tabs.js";
import "@material/web/tabs/primary-tab.js";

export interface TabsProps {
  /** Index of the active tab. */
  value: number;
  onChange: (index: number) => void;
  tabs: ReactNode[];
  "aria-label"?: string;
  style?: CSSProperties;
}

/** Material tabs controlled by `value`: a click asks the parent through `onChange` and
 * the tab moves only when the parent passes the new value. */
export function Tabs({ value, onChange, tabs, ...rest }: TabsProps) {
  // The newest `value`, read after md has put the old tab back.
  const current = useRef(value);
  current.current = value;
  return (
    <md-tabs
      {...rest}
      role="tablist"
      activeTabIndex={value}
      onchange={(e: Event) => {
        const el = e.currentTarget as unknown as { activeTabIndex: number };
        const next = el.activeTabIndex;
        // A move to the tab the parent already chose (React setting
        // `activeTabIndex`, or the fix-up below) is let through.
        if (next === current.current) return;
        // Any other move is cancelled, which makes md go back to the previous
        // tab; the new one shows when the parent passes it as `value`.
        e.preventDefault();
        onChange(next);
        // React may re-render inside onChange, while md still shows the new
        // tab, and then its `activeTabIndex` is a no-op that md undoes: the
        // indicator stays on the old tab while the new tab's panel shows.
        // Once md is done, show the parent's choice if the two disagree.
        queueMicrotask(() => {
          if (el.activeTabIndex !== current.current) el.activeTabIndex = current.current;
        });
      }}
    >
      {tabs.map((t, i) => (
        // The role is also set as an attribute: the tab declares it through
        // ElementInternals, which some assistive tools and test queries miss.
        <md-primary-tab key={i} role="tab" aria-selected={i === value ? "true" : "false"}>
          {t}
        </md-primary-tab>
      ))}
    </md-tabs>
  );
}
