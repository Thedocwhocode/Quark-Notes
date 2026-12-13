// The panel that fits the review schedule to the person's memory: with too
// few answers it says how many it takes and offers no fit; with enough, a
// fit shows the weights it kept (or says nothing new was kept), and the
// defaults can come back, even once no card is left. A read that started
// before a fit never undoes what the fit shows; the review tab reads its
// queue again once the weights change, also when the fit ends after the
// tab was closed and opened again, or fails after it may have been kept.
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ReviewWeightsPanel } from "./ReviewWeightsPanel";
import { ReviewView } from "./ReviewView";
import { ApiContext } from "../lib/context";
import { fakeApi } from "../test/app";
import type { Api } from "../lib/api";
import type { ReviewQueue, ReviewWeights } from "../lib/types";

/** 2026-12-13 12:00 UTC. */
const T0 = 1_797_163_200_000;

const few: ReviewWeights = { fitted_at: null, fitted_answers: 0, usable: 10, needed: 64 };
const enough: ReviewWeights = { ...few, usable: 120 };
const fitted: ReviewWeights = { ...enough, fitted_at: T0, fitted_answers: 150 };

function show(api: Partial<Api>, onChanged = vi.fn()) {
  const provided = fakeApi(api);
  const at = (stamp: number) => (
    <ApiContext.Provider value={provided}>
      <ReviewWeightsPanel stamp={stamp} cards={3} onChanged={onChanged} />
    </ApiContext.Provider>
  );
  const { rerender, unmount } = render(at(0));
  // The queue changed (an answer kept, a sync): the panel reads again.
  const changed = (stamp: number) => rerender(at(stamp));
  return { onChanged, changed, unmount };
}

/** A vault whose weights a fit and a reset change, as the real one does. */
function vault(start: ReviewWeights, fit: ReviewWeights) {
  let now = start;
  return {
    reviewWeights: vi.fn(() => Promise.resolve(now)),
    reviewFit: vi.fn(() => Promise.resolve((now = fit))),
    reviewResetWeights: vi.fn(() => Promise.resolve((now = { ...fit, fitted_at: null, fitted_answers: 0 }))),
  };
}

/** What the panel says when a fit kept nothing new. */
const NOTHING_KEPT = "Nenhum ajuste novo foi gravado; a agenda segue com os pesos que já usava.";

/** The fit button, once the panel shows. */
async function fitButton() {
  return (await screen.findByShadowRole("button", { name: "Ajustar à minha memória" })) as HTMLButtonElement;
}

describe("ReviewWeightsPanel", () => {
  it("says how many answers a fit takes and offers none before", async () => {
    show({ reviewWeights: () => Promise.resolve(few) });
    expect(await screen.findByShadowText("A agenda usa os pesos padrão do FSRS, os mesmos para todo mundo.")).toBeTruthy();
    expect(screen.getByShadowText("Com 64 respostas a cartões já vistos antes, a agenda aprende o seu ritmo. Até agora: 10.")).toBeTruthy();
    expect((await fitButton()).disabled).toBe(true);
    expect(screen.queryByShadowRole("button", { name: "Voltar ao padrão" })).toBeNull();
  });

  it("fits the weights, says so and lets the defaults come back", async () => {
    const { reviewWeights, reviewFit, reviewResetWeights } = vault(enough, fitted);
    const { onChanged } = show({ reviewWeights, reviewFit, reviewResetWeights });
    expect(await screen.findByShadowText("120 respostas podem ensinar o ajuste.")).toBeTruthy();
    fireEvent.click(await fitButton());
    expect((await screen.findByShadowRole("status")).textContent).toBe("Agenda ajustada. Os prazos dos cartões já seguem os novos pesos.");
    expect(screen.getByShadowText(/^A agenda usa pesos ajustados às suas respostas em .+, a partir de 150 respostas\.$/)).toBeTruthy();
    expect(reviewFit).toHaveBeenCalledTimes(1);
    expect(onChanged).toHaveBeenCalledTimes(1);

    fireEvent.click(await screen.findByShadowRole("button", { name: "Voltar ao padrão" }));
    await waitFor(() => expect(screen.getByShadowRole("status").textContent).toBe("A agenda voltou aos pesos padrão do FSRS."));
    expect(screen.getByShadowText("A agenda usa os pesos padrão do FSRS, os mesmos para todo mundo.")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Voltar ao padrão" })).toBeNull();
    expect(reviewResetWeights).toHaveBeenCalledTimes(1);
    expect(onChanged).toHaveBeenCalledTimes(2);
  });

  it("says when a fit kept nothing new", async () => {
    show({ reviewWeights: () => Promise.resolve(enough), reviewFit: () => Promise.resolve(enough) });
    fireEvent.click(await fitButton());
    expect((await screen.findByShadowRole("status")).textContent).toBe(NOTHING_KEPT);
  });

  it("says so when a new fit found nothing to add to the weights in use", async () => {
    show({ reviewWeights: () => Promise.resolve(fitted), reviewFit: () => Promise.resolve(fitted) });
    fireEvent.click(await fitButton());
    expect((await screen.findByShadowRole("status")).textContent).toBe(NOTHING_KEPT);
  });

  it("says why a fit failed, reads everything again and lets it be tried again", async () => {
    const reviewWeights = vi.fn(() => Promise.resolve(enough));
    const { onChanged } = show({ reviewWeights, reviewFit: () => Promise.reject({ code: "io", params: {} }) });
    fireEvent.click(await fitButton());
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    await waitFor(async () => expect((await fitButton()).disabled).toBe(false));
    expect(screen.queryByShadowRole("status")).toBeNull();
    // The fit may have been kept before reading where it stands failed.
    expect(reviewWeights).toHaveBeenCalledTimes(2);
    expect(onChanged).toHaveBeenCalledTimes(1);
  });

  it("tells the panel on screen when a fit ends after the one that asked closed", async () => {
    let finish: (w: ReviewWeights) => void = () => undefined;
    const reviewFit = vi.fn(() => new Promise<ReviewWeights>((resolve) => (finish = resolve)));
    const first = show({ reviewWeights: () => Promise.resolve(enough), reviewFit });
    fireEvent.click(await fitButton());
    first.unmount();
    let now = enough;
    const reviewWeights = vi.fn(() => Promise.resolve(now));
    const second = show({ reviewWeights });
    expect(await screen.findByShadowText("120 respostas podem ensinar o ajuste.")).toBeTruthy();
    now = fitted;
    finish(fitted);
    expect(await screen.findByShadowText(/a partir de 150 respostas/)).toBeTruthy();
    expect(second.onChanged).toHaveBeenCalledTimes(1);
    expect(first.onChanged).not.toHaveBeenCalled();
  });

  it("keeps a fit on screen when a read that started before it arrives late", async () => {
    let late: (w: ReviewWeights) => void = () => undefined;
    const reviewWeights = vi
      .fn<() => Promise<ReviewWeights>>()
      .mockResolvedValueOnce(enough)
      .mockImplementationOnce(() => new Promise((resolve) => (late = resolve)))
      .mockResolvedValue(fitted);
    const { changed } = show({ reviewWeights, reviewFit: () => Promise.resolve(fitted) });
    const fit = await fitButton();
    changed(1);
    await waitFor(() => expect(reviewWeights).toHaveBeenCalledTimes(2));
    fireEvent.click(fit);
    expect(await screen.findByShadowText(/a partir de 150 respostas/)).toBeTruthy();
    late(enough);
    await new Promise((r) => setTimeout(r, 0));
    expect(screen.getByShadowText(/a partir de 150 respostas/)).toBeTruthy();
  });

  it("stays out of the way when its read fails", async () => {
    const reviewWeights = vi.fn(() => Promise.reject({ code: "io", params: {} }));
    show({ reviewWeights });
    await waitFor(() => expect(reviewWeights).toHaveBeenCalledTimes(1));
    await new Promise((r) => setTimeout(r, 0));
    expect(screen.queryByShadowRole("button", { name: "Ajustar à minha memória" })).toBeNull();
  });
});

describe("the review tab and its weights", () => {
  const none: ReviewQueue = { due: [], due_count: 0, cards: 0, next: null };
  const some: ReviewQueue = { due: [], due_count: 0, cards: 2, next: T0 + 86_400_000 };

  function tab(reviewQueue: Api["reviewQueue"], weights = enough) {
    render(
      <ApiContext.Provider value={fakeApi({ reviewQueue, reviewWeights: () => Promise.resolve(weights), reviewFit: () => Promise.resolve(fitted) })}>
        <ReviewView version={0} onOpen={vi.fn()} />
      </ApiContext.Provider>,
    );
  }

  it("shows no fit while there are no cards", async () => {
    tab(() => Promise.resolve(none));
    expect(await screen.findByShadowText(/Nenhum cartão ainda/)).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Ajustar à minha memória" })).toBeNull();
  });

  it("still lets fitted weights be set back once no card is left", async () => {
    tab(() => Promise.resolve(none), fitted);
    expect(await screen.findByShadowRole("button", { name: "Voltar ao padrão" })).toBeTruthy();
  });

  it("reads the queue again once the weights change", async () => {
    const reviewQueue = vi.fn(() => Promise.resolve(some));
    tab(reviewQueue);
    fireEvent.click(await fitButton());
    await waitFor(() => expect(reviewQueue).toHaveBeenCalledTimes(2));
  });
});
