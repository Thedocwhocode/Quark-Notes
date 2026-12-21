import type { Api } from "../lib/api";
import type { SyncInfo } from "../lib/types";

/** An Api with only the given calls; any other call fails with "not used". */
export function fakeApi(overrides: Partial<Api>): Api {
  const notImpl = () => Promise.reject(new Error("not used"));
  return new Proxy(overrides as Api, {
    get: (t, k: string) => (k in t ? (t as never)[k] : notImpl),
  });
}

/** Sync switched off, with this device's share code and fingerprint. */
export const off: SyncInfo = {
  enabled: false,
  server: null,
  state: "off",
  error: null,
  retry_in_secs: null,
  share_code: "qn1:abc",
  fingerprint: "AB12 CD34",
  account_closed: false,
  account_deleted: false,
  old_account_notice: null,
};
