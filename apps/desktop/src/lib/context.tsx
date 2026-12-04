import { createContext, useContext } from "react";
import type { Api } from "./api";

export const ApiContext = createContext<Api | null>(null);

/** The API the app was given (the real one, or a fake in tests). Throws outside an
 * `ApiContext` provider. */
export function useApi(): Api {
  const api = useContext(ApiContext);
  if (!api) throw new Error("ApiContext missing"); // i18n-ignore: a developer error
  return api;
}
