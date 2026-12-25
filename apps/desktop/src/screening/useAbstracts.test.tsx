// Checks how the abstracts of a screening are asked for: at most a page at
// a time, each record once, and never kept from the other side of the
// drawer of sensitive notes, however late they come.
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { useAbstracts } from "./useAbstracts";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext } from "../lib/sensitive";
import { fakeApi } from "../test/app";
import type { Api } from "../lib/api";

/** `n` record ids. */
const ids = (n: number) => Array.from({ length: n }, (_, i) => `r${i}`);

/** The hook on screening "t1", with a drawer the test opens and closes. */
function mount(screeningAbstracts: Api["screeningAbstracts"], records: string[]) {
  const api = fakeApi({ screeningAbstracts });
  const drawer = { open: true };
  const wrapper = ({ children }: { children: ReactNode }) => (
    <SensitiveOpenContext.Provider value={drawer.open}>
      <ApiContext.Provider value={api}>{children}</ApiContext.Provider>
    </SensitiveOpenContext.Provider>
  );
  const articles = { version: 0 };
  return { drawer, articles, ...renderHook((shown: string[]) => useAbstracts("t1", shown, articles.version), { wrapper, initialProps: records }) };
}

describe("useAbstracts", () => {
  it("asks for a page at a time, and for each record once", async () => {
    const ask = vi.fn((_id: string, records: string[]) => Promise.resolve(Object.fromEntries(records.map((r) => [r, `Resumo ${r}`]))));
    const { result, rerender } = mount(ask, ids(130));
    await waitFor(() => expect(result.current.size).toBe(130));
    expect(ask.mock.calls.map((c) => c[1].length)).toEqual([100, 30]);
    // A record decided leaves the list and another comes in: only it is asked for.
    rerender([...ids(130).slice(1), "novo"]);
    await waitFor(() => expect(result.current.get("novo")).toBe("Resumo novo"));
    expect(ask).toHaveBeenLastCalledWith("t1", ["novo"], false);
    expect(ask).toHaveBeenCalledTimes(3);
  });

  it("asks again when the articles change, and drops what was asked before", async () => {
    let late: (v: Record<string, string>) => void = () => {};
    const ask = vi
      .fn()
      .mockResolvedValueOnce({ r1: "Primeira versão." })
      .mockReturnValueOnce(new Promise((r) => (late = r)))
      .mockResolvedValueOnce({ r1: "Terceira versão." });
    const { result, rerender, articles } = mount(ask, ["r1"]);
    await waitFor(() => expect(result.current.get("r1")).toBe("Primeira versão."));
    articles.version = 1;
    rerender(["r1"]);
    // The change may be a mark: the old text goes before the answer comes.
    expect(result.current.get("r1")).toBeUndefined();
    articles.version = 2;
    rerender(["r1"]);
    await waitFor(() => expect(result.current.get("r1")).toBe("Terceira versão."));
    await act(async () => late({ r1: "Segunda versão." }));
    expect(result.current.get("r1")).toBe("Terceira versão.");
  });

  it("shows nothing of the last opening of the drawer while this one's answer is on its way", async () => {
    const ask = vi
      .fn()
      .mockResolvedValueOnce({ r1: "Relato de uma paciente." })
      .mockReturnValue(new Promise(() => {}));
    const { result, rerender, drawer } = mount(ask, ["r1"]);
    await waitFor(() => expect(result.current.get("r1")).toBe("Relato de uma paciente."));
    // Every article is held with the drawer closed, so nothing is asked for.
    drawer.open = false;
    rerender([]);
    drawer.open = true;
    rerender(["r1"]);
    expect(result.current.get("r1")).toBeUndefined();
    expect(ask).toHaveBeenCalledTimes(2);
  });

  it("drops an answer asked for before the drawer closed", async () => {
    let late: (v: Record<string, string>) => void = () => {};
    const ask = vi
      .fn()
      .mockReturnValueOnce(new Promise((r) => (late = r)))
      .mockResolvedValueOnce({});
    const { result, rerender, drawer } = mount(ask, ["r1"]);
    drawer.open = false;
    rerender(["r1"]);
    await waitFor(() => expect(result.current.get("r1")).toBe(""));
    await act(async () => late({ r1: "Relato de uma paciente." }));
    expect(result.current.get("r1")).toBe("");
    expect(ask).toHaveBeenLastCalledWith("t1", ["r1"], true);
  });
});
