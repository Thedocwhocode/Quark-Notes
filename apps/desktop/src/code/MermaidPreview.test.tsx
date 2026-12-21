// Checks the Mermaid drawing on its own: it waits for the text, draws it
// strictly and shows it as a picture (never as live SVG in the page); an
// error keeps the last good drawing under the message; only the newest
// text's drawing is shown; the dark theme draws in dark colors; drawings
// are made one at a time.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, waitFor } from "@testing-library/react";
import { MermaidPreview, drawMermaid } from "./MermaidPreview";
import { DarkContext } from "../ui";
import { liveObjectUrls, objectUrlText } from "../test/objectUrls";

// Mermaid can't draw in the test window: this stand-in returns a tiny SVG
// naming the text, and refuses text with "erro" in it, as Mermaid does with
// text it can't parse.
const mermaid = vi.hoisted(() => ({
  initialize: vi.fn(),
  render: vi.fn((_id: string, text: string) =>
    text.includes("erro")
      ? Promise.reject(new Error("Parse error on line 2: erro"))
      : Promise.resolve({ svg: `<svg xmlns="http://www.w3.org/2000/svg"><text>${text}</text></svg>` }),
  ),
}));
vi.mock("mermaid", () => ({ default: mermaid }));

beforeEach(() => {
  mermaid.render.mockClear();
  mermaid.initialize.mockClear();
});

/** The SVG the picture shows, read back from its address (null with no picture). */
async function shown(container: HTMLElement): Promise<string | null> {
  const img = container.querySelector("img.qn-mermaid-picture") as HTMLImageElement | null;
  return img ? objectUrlText(img.getAttribute("src")!) : null;
}

describe("Mermaid drawing", () => {
  it("draws the text strictly and shows it as a picture, not live SVG", async () => {
    const { container } = render(<MermaidPreview text="graph TD; A-->B" wait={0} />);
    await waitFor(async () => expect(await shown(container)).toContain("graph TD; A-->B"));
    expect(container.querySelector("svg")).toBeNull();
    expect(mermaid.initialize).toHaveBeenLastCalledWith(
      expect.objectContaining({ securityLevel: "strict", htmlLabels: false, startOnLoad: false, theme: "default" }),
    );
    // A diagram's own init line can't turn HTML labels or the sanitizer back on.
    const locked = mermaid.initialize.mock.calls.at(-1)![0].secure as string[];
    expect(locked).toEqual(expect.arrayContaining(["securityLevel", "htmlLabels", "dompurifyConfig", "maxTextSize"]));
  });

  it("keeps the last good drawing under the error of a broken text", async () => {
    const { container, rerender, findByText } = render(<MermaidPreview text="graph TD; A-->B" wait={0} />);
    await waitFor(async () => expect(await shown(container)).toContain("A-->B"));
    rerender(<MermaidPreview text="graph TD; erro" wait={0} />);
    expect(await findByText("Parse error on line 2: erro")).toBeTruthy();
    expect(await shown(container)).toContain("A-->B");
    // Fixing the text clears the error.
    rerender(<MermaidPreview text="graph TD; A-->C" wait={0} />);
    await waitFor(async () => expect(await shown(container)).toContain("A-->C"));
    expect(container.querySelector(".qn-mermaid-error")).toBeNull();
  });

  it("shows only the newest text's drawing when an older one finishes last", async () => {
    let finishOld: (v: { svg: string }) => void = () => undefined;
    mermaid.render.mockImplementationOnce(() => new Promise((ok) => (finishOld = ok)));
    const { container, rerender } = render(<MermaidPreview text="graph TD; velho" wait={0} />);
    await waitFor(() => expect(mermaid.render).toHaveBeenCalledTimes(1));
    rerender(<MermaidPreview text="graph TD; novo" wait={0} />);
    finishOld({ svg: "<svg><text>velho</text></svg>" });
    await waitFor(async () => expect(await shown(container)).toContain("novo"));
    expect(await shown(container)).not.toContain("velho");
  });

  it("says only what failed when nothing was drawn yet", async () => {
    const { findByText, queryByText } = render(<MermaidPreview text="graph TD; erro" wait={0} />);
    expect(await findByText("Não deu para desenhar este texto.")).toBeTruthy();
    expect(queryByText(/fica abaixo/)).toBeNull();
  });

  it("refuses text past Mermaid's limit without drawing, keeping the last drawing", async () => {
    const { container, rerender, findByText } = render(<MermaidPreview text="graph TD; A-->B" wait={0} />);
    await waitFor(async () => expect(await shown(container)).toContain("A-->B"));
    mermaid.render.mockClear();
    rerender(<MermaidPreview text={`graph TD; ${"A-->B;".repeat(10_000)}`} wait={0} />);
    expect(await findByText(/passou do tamanho que o Mermaid desenha/)).toBeTruthy();
    expect(mermaid.render).not.toHaveBeenCalled();
    expect(await shown(container)).toContain("A-->B");
  });

  it("makes no picture for a drawing that finishes after the preview is gone", async () => {
    let finish: (v: { svg: string }) => void = () => undefined;
    mermaid.render.mockImplementationOnce(() => new Promise((ok) => (finish = ok)));
    const before = liveObjectUrls();
    const { unmount } = render(<MermaidPreview text="graph TD; tarde" wait={0} />);
    await waitFor(() => expect(mermaid.render).toHaveBeenCalledTimes(1));
    unmount();
    finish({ svg: "<svg><text>tarde</text></svg>" });
    await new Promise((ok) => setTimeout(ok, 10));
    expect(liveObjectUrls()).toBe(before);
  });

  it("frees each picture once a newer one replaces it, and the last when it goes away", async () => {
    const before = liveObjectUrls();
    const { container, rerender, unmount } = render(<MermaidPreview text="graph TD; A" wait={0} />);
    await waitFor(async () => expect(await shown(container)).toContain("A"));
    rerender(<MermaidPreview text="graph TD; B" wait={0} />);
    await waitFor(async () => expect(await shown(container)).toContain("B"));
    // The old picture is freed by its effect's cleanup, which React runs
    // after the new one is on screen: waited for, not assumed done.
    await waitFor(() => expect(liveObjectUrls()).toBe(before + 1));
    unmount();
    expect(liveObjectUrls()).toBe(before);
  });

  it("waits for the typing to pause before drawing", async () => {
    vi.useFakeTimers();
    try {
      const { rerender } = render(<MermaidPreview text="graph TD; A" wait={400} />);
      rerender(<MermaidPreview text="graph TD; AB" wait={400} />);
      await vi.advanceTimersByTimeAsync(399);
      expect(mermaid.render).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(1);
      await vi.waitFor(() => expect(mermaid.render).toHaveBeenCalledTimes(1));
      expect(mermaid.render.mock.calls[0][1]).toBe("graph TD; AB");
    } finally {
      vi.useRealTimers();
    }
  });

  it("draws in dark colors in the dark theme", async () => {
    render(
      <DarkContext.Provider value={true}>
        <MermaidPreview text="graph TD; A-->B" wait={0} />
      </DarkContext.Provider>,
    );
    await waitFor(() => expect(mermaid.initialize).toHaveBeenLastCalledWith(expect.objectContaining({ theme: "dark" })));
  });

  it("asks for a diagram, without drawing, while the text is empty", () => {
    const { getByText } = render(<MermaidPreview text={"  \n"} wait={0} />);
    expect(getByText(/Escreva um diagrama Mermaid/)).toBeTruthy();
    expect(mermaid.render).not.toHaveBeenCalled();
  });

  it("draws one diagram at a time, each with its own id", async () => {
    const order: string[] = [];
    const real = mermaid.render.getMockImplementation();
    mermaid.render.mockImplementation(async (id: string, text: string) => {
      order.push(`start ${text}`);
      await new Promise((ok) => setTimeout(ok, 5));
      order.push(`end ${text}`);
      return { svg: `<svg id="${id}"></svg>` };
    });
    const [a, b] = await Promise.all([drawMermaid("x", false), drawMermaid("y", false)]);
    expect(order).toEqual(["start x", "end x", "start y", "end y"]);
    expect(a).not.toBe(b);
    mermaid.render.mockImplementation(real!);
  });
});
