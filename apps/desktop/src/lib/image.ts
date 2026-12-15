// Images attached to a note (phase 20, deliverable 3b). The window turns
// any picture the system can show (JPEG, WebP, HEIC, GIF, PNG…) into a plain
// PNG before it leaves for the vault, like a photocopy: what reaches the
// vault is only the picture, drawn again pixel by pixel, never the file as
// it came. The vault then reads that PNG strictly and writes it once more
// (`qn_imagem::sanitize`), so metadata, a place where a photo was taken,
// or extra data hidden after the picture never get in.

/** The largest file picked, before it is drawn again (in bytes). */
export const MAX_IMAGE_INPUT_BYTES = 50 * 1024 * 1024;

/** The longest side kept, in pixels: enough to read a figure or a scanned
 *  page, small enough for a quick thumbnail and a light vault. The vault
 *  itself refuses anything over 4096. */
export const MAX_IMAGE_SIDE = 2048;

/** The kinds the file picker offers; the system decoder decides in the end. */
export const IMAGE_ACCEPT = "image/png,image/jpeg,image/webp,image/gif,image/bmp,image/avif,image/heic,image/heif";

/** The size to draw a `width`×`height` picture at so its longest side is at
 *  most `max`, keeping its shape; never under 1×1. */
export function fitSize(width: number, height: number, max = MAX_IMAGE_SIDE): { width: number; height: number } {
  const longest = Math.max(width, height);
  if (longest <= max) return { width: Math.max(1, width), height: Math.max(1, height) };
  const scale = max / longest;
  return {
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
  };
}

/** Why a picture could not be turned into a PNG. */
export class ImageUnreadable extends Error {
  constructor() {
    super("image_unreadable");
    this.name = "ImageUnreadable";
  }
}

/**
 * Draws `file` again as a PNG whose longest side is at most
 * {@link MAX_IMAGE_SIDE}, turned upright as the photo says. Throws
 * {@link ImageUnreadable} when the system cannot read the picture.
 */
export async function toPng(file: Blob): Promise<Uint8Array> {
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(file, { imageOrientation: "from-image" });
  } catch {
    throw new ImageUnreadable();
  }
  try {
    const { width, height } = fitSize(bitmap.width, bitmap.height);
    const blob = await drawPng(bitmap, width, height);
    return new Uint8Array(await blob.arrayBuffer());
  } finally {
    bitmap.close();
  }
}

/** The bitmap drawn at `width`×`height` and saved as PNG, on an off-screen
 *  canvas where the system has one, else on a canvas never added to the page. */
async function drawPng(bitmap: ImageBitmap, width: number, height: number): Promise<Blob> {
  const canvas =
    typeof OffscreenCanvas !== "undefined"
      ? new OffscreenCanvas(width, height)
      : Object.assign(document.createElement("canvas"), { width, height });
  const g = canvas.getContext("2d") as CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null;
  if (!g) throw new ImageUnreadable();
  g.imageSmoothingQuality = "high";
  g.drawImage(bitmap, 0, 0, width, height);
  if (!(canvas instanceof HTMLCanvasElement)) return canvas.convertToBlob({ type: "image/png" });
  return new Promise((resolve, reject) =>
    canvas.toBlob((b) => (b ? resolve(b) : reject(new ImageUnreadable())), "image/png"),
  );
}
