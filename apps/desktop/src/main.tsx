import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles.css";
import "./ui/ui.css";
import { App } from "./App";
import { api, localeStore } from "./lib/api";
import { keepLocaleWith, restoreLocale } from "./i18n";

// The language picked last time comes back before the first frame, so the
// window never flashes in the system language first.
keepLocaleWith(localeStore.save);
localeStore
  .load()
  .catch(() => null)
  .then(restoreLocale)
  .finally(() => {
    createRoot(document.getElementById("root")!).render(
      <StrictMode>
        <App api={api} />
      </StrictMode>,
    );
  });
