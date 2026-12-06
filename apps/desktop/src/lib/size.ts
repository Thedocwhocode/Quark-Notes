// Sizes in the units people read, shared by every screen that shows one
// (attached files, the account's room on the sync server).

const MIB = 1024 * 1024;
const GIB = 1024 * MIB;

/** A size in the units people read: KB under a megabyte, MB under a
 * gigabyte, GB above. Nothing at all reads "0 KB"; anything else at least
 * "1 KB", so a small file never looks empty. */
export function sizeText(bytes: number, locale: string): string {
  if (bytes <= 0) return `${(0).toLocaleString(locale)} KB`;
  if (bytes < MIB) return `${Math.max(1, Math.round(bytes / 1024)).toLocaleString(locale)} KB`;
  if (bytes < GIB) return `${(bytes / MIB).toLocaleString(locale, { maximumFractionDigits: 1 })} MB`;
  return `${(bytes / GIB).toLocaleString(locale, { maximumFractionDigits: 1 })} GB`;
}
