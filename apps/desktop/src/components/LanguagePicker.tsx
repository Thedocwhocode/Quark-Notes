import { useState } from "react";
import { IconButton, Menu, MenuItem, Tooltip } from "../ui";
import { LOCALES, LOCALE_NAMES, useT } from "../i18n";

// Each language is listed in its own name, so someone who opened the app in
// a language they cannot read still finds theirs. The choice applies at once
// and is remembered on this computer (it is not part of the vault).

/** The language button (beside the lock, and on the screens before the vault opens). */
export function LanguageMenu() {
  const { t, locale, setLocale } = useT();
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  return (
    <>
      <Tooltip title={t("app:language")}>
        <IconButton
          size="small"
          icon="translate"
          label={t("app:language")}
          onClick={(e) => setAnchor(e.currentTarget as HTMLElement)}
        />
      </Tooltip>
      <Menu anchor={anchor} open={!!anchor} onClose={() => setAnchor(null)} aria-label={t("app:language")}>
        {LOCALES.map((l) => (
          <MenuItem
            key={l}
            icon={l === locale ? "check" : undefined}
            onClick={() => {
              setLocale(l);
              setAnchor(null);
            }}
          >
            <span lang={l}>{LOCALE_NAMES[l]}</span>
          </MenuItem>
        ))}
      </Menu>
    </>
  );
}
