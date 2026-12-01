import type { CSSProperties, ReactNode } from "react";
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

export function Tabs({ value, onChange, tabs, ...rest }: TabsProps) {
  return (
    <md-tabs
      {...rest}
      role="tablist"
      activeTabIndex={value}
      onchange={(e: Event) => onChange((e.currentTarget as unknown as { activeTabIndex: number }).activeTabIndex)}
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
