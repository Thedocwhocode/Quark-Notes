import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles.css";
import "./ui/ui.css";
import "./brand/brand.css";
import { App } from "./App";
import { api, localeStore } from "./lib/api";
import { keepLocaleWith, restoreSavedLocale } from "./i18n";

// The language picked last time comes back before the first frame, so the
// window never flashes in the system language first; a read that hangs
// cannot keep the window from opening.
keepLocaleWith(localeStore.save);
restoreSavedLocale(localeStore.load()).finally(() => {
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App api={api} />
    </StrictMode>,
  );
});
