import { afterEach, describe, expect, it, vi } from "vitest";
import { fitSize, ImageUnreadable, MAX_IMAGE_SIDE, toPng } from "./image";

describe("fitSize", () => {
  it("keeps a picture that fits, and never goes under one pixel", () => {
    expect(fitSize(800, 600)).toEqual({ width: 800, height: 600 });
    expect(fitSize(MAX_IMAGE_SIDE, 10)).toEqual({ width: MAX_IMAGE_SIDE, height: 10 });
    expect(fitSize(0, 0)).toEqual({ width: 1, height: 1 });
  });

  it("brings the longest side down to the limit, keeping the shape", () => {
    expect(fitSize(4096, 3072)).toEqual({ width: 2048, height: 1536 });
    expect(fitSize(1000, 8000)).toEqual({ width: 256, height: 2048 });
    expect(fitSize(100000, 1)).toEqual({ width: 2048, height: 1 });
  });
});

describe("toPng", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("says the picture is unreadable when the system cannot decode it", async () => {
    vi.stubGlobal("createImageBitmap", vi.fn().mockRejectedValue(new DOMException("bad", "InvalidStateError")));
    await expect(toPng(new Blob([new Uint8Array([1, 2, 3])]))).rejects.toBeInstanceOf(ImageUnreadable);
  });

  it("draws the picture upright at the fitted size on an off-screen canvas, as PNG, and frees it", async () => {
    const close = vi.fn();
    const bitmap = { width: 4000, height: 1000, close };
    const create = vi.fn().mockResolvedValue(bitmap);
    vi.stubGlobal("createImageBitmap", create);
    const drawImage = vi.fn();
    const made: { w: number; h: number }[] = [];
    class FakeCanvas {
      constructor(w: number, h: number) {
        made.push({ w, h });
      }
      getContext() {
        return { drawImage, imageSmoothingQuality: "low" };
      }
      convertToBlob(o: { type: string }) {
        expect(o.type).toBe("image/png");
        return Promise.resolve(new Blob([new Uint8Array([137, 80, 78, 71])]));
      }
    }
    vi.stubGlobal("OffscreenCanvas", FakeCanvas);
    const file = new Blob([new Uint8Array([9])]);
    const out = await toPng(file);
    expect(Array.from(out)).toEqual([137, 80, 78, 71]);
    expect(create).toHaveBeenCalledWith(file, { imageOrientation: "from-image" });
    expect(made).toEqual([{ w: 2048, h: 512 }]);
    expect(drawImage).toHaveBeenCalledWith(bitmap, 0, 0, 2048, 512);
    expect(close).toHaveBeenCalled();
  });

  it("frees the picture even when it cannot be drawn", async () => {
    const close = vi.fn();
    vi.stubGlobal("createImageBitmap", vi.fn().mockResolvedValue({ width: 10, height: 10, close }));
    vi.stubGlobal(
      "OffscreenCanvas",
      class {
        getContext() {
          return null;
        }
      },
    );
    await expect(toPng(new Blob([]))).rejects.toBeInstanceOf(ImageUnreadable);
    expect(close).toHaveBeenCalled();
  });
});
