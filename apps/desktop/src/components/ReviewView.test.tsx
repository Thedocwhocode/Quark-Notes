// The spaced review tab: an empty box says how to make cards, a due card
// asks the person to remember before it shows its passage and the four
// answers with their waits, an answer goes
// to the vault and the queue it gives back is shown, and a card opens its
// PDF at the mark. A read that started before an answer never brings the
// answered card back, an answer kept with a queue that could not be read
// reads it again, and a failed read offers to try again until a read works.
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ReviewView, cueOf, waitText } from "./ReviewView";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext } from "../lib/sensitive";
import { fakeApi } from "../test/app";
import type { Api } from "../lib/api";
import type { ReviewCard, ReviewQueue } from "../lib/types";

/** 2026-12-13 12:00 UTC. */
const T0 = 1_797_163_200_000;

const card: ReviewCard = {
  id: "m1",
  attachment: "f1",
  owner: "n1",
  file: "silva2021.pdf",
  page: 3,
  text: "A insulina reduziu a glicemia.",
  reviews: 0,
  due: T0,
  waits: [0.001, 0.5, 3, 15],
};

const due: ReviewQueue = { due: [card], due_count: 1, cards: 1, next: null };
const done: ReviewQueue = { due: [], due_count: 0, cards: 1, next: T0 + 3 * 86_400_000 };

function show(api: Partial<Api>, onOpen = vi.fn()) {
  const provided = fakeApi(api);
  const at = (version: number) => (
    <ApiContext.Provider value={provided}>
      <ReviewView version={version} onOpen={onOpen} />
    </ApiContext.Provider>
  );
  const { rerender, unmount } = render(at(0));
  // A sync that changed the account's list: the tab reads its queue again.
  const synced = (version: number) => rerender(at(version));
  return { onOpen, synced, unmount };
}

/** Asks to see the passage of the card on screen, once it is there. */
const reveal = async () => fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar o trecho" }));

/** The words of the button with the focus; nothing when no button has it (the
 * page itself holds every word on screen, so it does not count). */
const focused = () => (document.activeElement?.matches("md-filled-button") ? document.activeElement.textContent?.trim() : undefined);

/** Shows the tab with a first read of the queue that fails and a second
 * that gives the due card, and waits for the warning. */
async function firstReadFails() {
  const reviewQueue = vi
    .fn<() => Promise<ReviewQueue>>()
    .mockRejectedValueOnce({ code: "io", params: {} })
    .mockResolvedValueOnce(due);
  show({ reviewQueue });
  expect(await screen.findByShadowRole("alert")).toBeTruthy();
}

/** Shows a due card, makes a later read fail, taps "Try again" and answers
 * the card with `reviewAnswer` while that read is still on its way; the
 * read then arrives late with the old queue. A read after that gives the
 * queue with nothing due. */
async function answerOvertakesRetry(reviewAnswer: Api["reviewAnswer"]) {
  let late: (q: ReviewQueue) => void = () => undefined;
  const reviewQueue = vi
    .fn<() => Promise<ReviewQueue>>()
    .mockResolvedValueOnce(due)
    .mockRejectedValueOnce({ code: "io", params: {} })
    .mockImplementationOnce(() => new Promise((resolve) => (late = resolve)))
    .mockResolvedValueOnce(done);
  const { synced } = show({ reviewQueue, reviewAnswer });
  await reveal();
  expect(await screen.findByShadowText("A insulina reduziu a glicemia.")).toBeTruthy();
  synced(1);
  fireEvent.click(await screen.findByShadowRole("button", { name: "Tentar de novo" }));
  fireEvent.click(await screen.findByShadowRole("button", { name: `Fácil: volta ${waitText(15, "pt-BR")}` }));
  await waitFor(() => expect(reviewAnswer).toHaveBeenCalled());
  late(due);
}

describe("waitText", () => {
  it("says a wait in the largest unit that fits", () => {
    const say = (n: number, unit: Intl.RelativeTimeFormatUnit) => new Intl.RelativeTimeFormat("en", { numeric: "always", style: "short" }).format(n, unit);
    expect(waitText(0.0001, "en")).toBe(say(1, "minute"));
    expect(waitText(10 / 1440, "en")).toBe(say(10, "minute"));
    expect(waitText(0.25, "en")).toBe(say(6, "hour"));
    expect(waitText(3.4, "en")).toBe(say(3, "day"));
    expect(waitText(90, "en")).toBe(say(3, "month"));
    expect(waitText(800, "en")).toBe(say(2, "year"));
  });
});

describe("cueOf", () => {
  it("gives the first words of a passage, never most of it", () => {
    expect(cueOf("A insulina basal reduziu a glicemia de jejum em 84 adultos.")).toBe("A insulina…");
    expect(cueOf("palavra ".repeat(100))).toBe(`${"palavra ".repeat(10).trim()}…`);
    // Written without spaces, it is cut between characters.
    expect(cueOf("基础胰岛素降低了八十四名成年人的空腹血糖水平")).toBe("基础胰岛素…");
    // Too short to give a cue without giving the passage.
    for (const short of ["", "Sódio: 140", "A insulina reduziu a glicemia."]) expect(cueOf(short)).toBe("");
  });
});

describe("ReviewView", () => {
  it("asks the person to remember before it shows the passage or takes an answer", async () => {
    const passage = "A insulina basal reduziu a glicemia de jejum em 84 adultos.";
    // Answered "again", the same card may be the next one due.
    const long: ReviewQueue = { ...due, due: [{ ...card, text: passage }] };
    show({ reviewQueue: vi.fn(async () => long), reviewAnswer: vi.fn(async () => ({ ...long })) });
    expect(await screen.findByShadowText("Tente lembrar antes de olhar: o que este trecho diz?")).toBeTruthy();
    expect(screen.getByShadowText("silva2021.pdf, p. 3")).toBeTruthy();
    expect(screen.getByShadowText("Ele começa assim: A insulina…")).toBeTruthy();
    const hidden = () => {
      expect(screen.queryByShadowText(passage)).toBeNull();
      expect(screen.queryByShadowRole("group", { name: "Respostas" })).toBeNull();
      expect(screen.queryByShadowRole("button", { name: "Abrir no PDF" })).toBeNull();
    };
    hidden();
    await reveal();
    expect(document.activeElement).toBe(screen.getByShadowText(passage));
    fireEvent.click(screen.getByShadowRole("button", { name: `Esqueci: volta ${waitText(0.001, "pt-BR")}` }));
    // Back again, it is asked again, and the keyboard is where the card is.
    await screen.findByShadowRole("button", { name: "Mostrar o trecho" });
    hidden();
    expect(focused()).toBe("Mostrar o trecho");
  });

  it("shows the loading sign while the first read is on its way", () => {
    show({ reviewQueue: vi.fn(() => new Promise<ReviewQueue>(() => undefined)) });
    expect(document.querySelector(`md-circular-progress[aria-label="Lendo os cartões…"]`)).not.toBeNull();
  });

  it("says how to make cards when there are none", async () => {
    show({ reviewQueue: vi.fn(async () => ({ due: [], due_count: 0, cards: 0, next: null })) });
    expect(await screen.findByShadowText(/No leitor de PDF, toque no ícone de cartões/)).toBeTruthy();
  });

  it("shows a due card and sends the answer, then the queue that follows", async () => {
    const reviewAnswer = vi.fn(async () => done);
    show({ reviewQueue: vi.fn(async () => due), reviewAnswer });
    await reveal();
    expect(await screen.findByShadowText("A insulina reduziu a glicemia.")).toBeTruthy();
    expect(screen.getByShadowText("silva2021.pdf, p. 3")).toBeTruthy();
    expect(screen.getByShadowText("1 cartão para revisar agora")).toBeTruthy();
    const good = screen.getByShadowRole("button", { name: `Bom: volta ${waitText(3, "pt-BR")}` });
    fireEvent.click(good);
    await waitFor(() => expect(reviewAnswer).toHaveBeenCalledWith("m1", 3));
    expect(await screen.findByShadowText(/Tudo revisado por agora. O próximo cartão volta em/)).toBeTruthy();
  });

  it("opens the card's PDF at its mark", async () => {
    const { onOpen } = show({ reviewQueue: vi.fn(async () => due) });
    await reveal();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir no PDF" }));
    expect(onOpen).toHaveBeenCalledWith(card);
  });

  it("says why an answer was not kept and leaves the card on screen", async () => {
    show({
      reviewQueue: vi.fn(async () => due),
      reviewAnswer: vi.fn(() => Promise.reject({ code: "not_found", params: {} })),
    });
    await reveal();
    fireEvent.click(await screen.findByShadowRole("button", { name: `Esqueci: volta ${waitText(0.001, "pt-BR")}` }));
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    expect(screen.getByShadowText("A insulina reduziu a glicemia.")).toBeTruthy();
  });

  it("does not let a read that started before an answer bring the card back", async () => {
    let late: (q: ReviewQueue) => void = () => undefined;
    const reviewQueue = vi
      .fn<() => Promise<ReviewQueue>>()
      .mockResolvedValueOnce(due)
      .mockImplementationOnce(() => new Promise((ok) => (late = ok)));
    const { synced } = show({ reviewQueue, reviewAnswer: vi.fn(async () => done) });
    await reveal();
    const good = await screen.findByShadowRole("button", { name: `Bom: volta ${waitText(3, "pt-BR")}` });
    synced(1);
    await waitFor(() => expect(reviewQueue).toHaveBeenCalledTimes(2));
    fireEvent.click(good);
    expect(await screen.findByShadowText(/Tudo revisado por agora/)).toBeTruthy();
    // The older read arrives last, still listing the card just answered.
    late(due);
    await new Promise((ok) => setTimeout(ok, 0));
    expect(screen.queryByShadowText("A insulina reduziu a glicemia.")).toBeNull();
    expect(screen.getByShadowText(/Tudo revisado por agora/)).toBeTruthy();
  });

  it("reads the queue again after an answer that a read started meanwhile overtook", async () => {
    let kept: (q: ReviewQueue) => void = () => undefined;
    // The read started during the answer comes before it is kept, so it
    // still lists the card; the one after the answer does not.
    const reviewQueue = vi
      .fn<() => Promise<ReviewQueue>>()
      .mockResolvedValueOnce(due)
      .mockResolvedValueOnce(due)
      .mockResolvedValueOnce(done);
    const reviewAnswer = vi.fn(() => new Promise<ReviewQueue | null>((ok) => (kept = ok)));
    const { synced } = show({ reviewQueue, reviewAnswer });
    await reveal();
    fireEvent.click(await screen.findByShadowRole("button", { name: `Bom: volta ${waitText(3, "pt-BR")}` }));
    await waitFor(() => expect(reviewAnswer).toHaveBeenCalled());
    synced(1);
    await waitFor(() => expect(reviewQueue).toHaveBeenCalledTimes(2));
    await act(async () => kept(done));
    expect(await screen.findByShadowText(/Tudo revisado por agora/)).toBeTruthy();
    expect(reviewQueue).toHaveBeenCalledTimes(3);
  });

  it("reads the queue again when the answer was kept but the queue was not read", async () => {
    const reviewQueue = vi.fn<() => Promise<ReviewQueue>>().mockResolvedValueOnce(due).mockResolvedValueOnce(done);
    show({ reviewQueue, reviewAnswer: vi.fn(async () => null) });
    await reveal();
    fireEvent.click(await screen.findByShadowRole("button", { name: `Fácil: volta ${waitText(15, "pt-BR")}` }));
    expect(await screen.findByShadowText(/Tudo revisado por agora/)).toBeTruthy();
    expect(reviewQueue).toHaveBeenCalledTimes(2);
  });

  it("takes the keyboard to the next card when the queue is slow to come back, unless the person moved on", async () => {
    for (const moved of [false, true]) {
      let back: (q: ReviewQueue) => void = () => undefined;
      const reviewQueue = vi
        .fn<() => Promise<ReviewQueue>>()
        .mockResolvedValueOnce(due)
        .mockImplementationOnce(() => new Promise((resolve) => (back = resolve)));
      const { unmount } = show({ reviewQueue, reviewAnswer: vi.fn(async () => null) });
      const elsewhere = document.body.appendChild(document.createElement("button"));
      await reveal();
      fireEvent.click(await screen.findByShadowRole("button", { name: `Fácil: volta ${waitText(15, "pt-BR")}` }));
      // No card on screen while the queue is read again.
      await waitFor(() => expect(screen.queryByShadowRole("region", { name: "Cartão de revisão" })).toBeNull());
      await waitFor(() => expect(reviewQueue).toHaveBeenCalledTimes(2));
      if (moved) elsewhere.focus();
      back({ ...due, due: [{ ...card, id: "c2" }] });
      const next = await screen.findByShadowRole("button", { name: "Mostrar o trecho" });
      await waitFor(() => expect(next.isConnected).toBe(true));
      if (moved) expect(document.activeElement).toBe(elsewhere);
      else expect(focused()).toBe("Mostrar o trecho");
      elsewhere.remove();
      unmount();
    }
  });

  it("offers to try again when the queue could not be read", async () => {
    await firstReadFails();
    // No loading sign while no read is on its way.
    expect(document.querySelector(`md-circular-progress[aria-label="Lendo os cartões…"]`)).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Tentar de novo" }));
    await reveal();
    expect(await screen.findByShadowText("A insulina reduziu a glicemia.")).toBeTruthy();
    expect(screen.queryByShadowRole("alert")).toBeNull();
  });

  it("keeps offering to try again after the warning is closed", async () => {
    await firstReadFails();
    fireEvent.click(screen.getByShadowRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByShadowRole("alert")).toBeNull());
    // The screen is not left blank: the way to read again stays.
    fireEvent.click(screen.getByShadowRole("button", { name: "Tentar de novo" }));
    await reveal();
    expect(await screen.findByShadowText("A insulina reduziu a glicemia.")).toBeTruthy();
  });

  it("offers to try again when a later read fails while an older queue is shown", async () => {
    const reviewQueue = vi
      .fn<() => Promise<ReviewQueue>>()
      .mockResolvedValueOnce(due)
      .mockRejectedValueOnce({ code: "io", params: {} })
      .mockResolvedValueOnce(done);
    const { synced } = show({ reviewQueue });
    await reveal();
    expect(await screen.findByShadowText("A insulina reduziu a glicemia.")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Tentar de novo" })).toBeNull();
    // The second read fails: the card stays, and so does a way to read again.
    synced(1);
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    expect(screen.getByShadowText("A insulina reduziu a glicemia.")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByShadowText(/Tudo revisado por agora/)).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Tentar de novo" })).toBeNull();
  });

  it("offers to try again when an answer overtakes the read tried again and then fails", async () => {
    const reviewAnswer = vi.fn().mockRejectedValueOnce({ code: "io", params: {} });
    // The answer fails: the read it overtook no longer counts, so nothing is
    // on its way and the way to read again comes back.
    await answerOvertakesRetry(reviewAnswer);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByShadowText(/Tudo revisado por agora/)).toBeTruthy();
  });

  it("takes the queue of an answer that overtakes the read tried again as a read that worked", async () => {
    await answerOvertakesRetry(vi.fn(async () => done));
    expect(await screen.findByShadowText(/Tudo revisado por agora/)).toBeTruthy();
    expect(screen.queryByShadowText("A insulina reduziu a glicemia.")).toBeNull();
    expect(screen.queryByShadowRole("button", { name: "Tentar de novo" })).toBeNull();
  });

  it("shows the answers without waits when the schedule could not be worked out", async () => {
    show({ reviewQueue: vi.fn(async () => ({ ...due, due: [{ ...card, waits: [] }] })) });
    await reveal();
    expect(await screen.findByShadowRole("button", { name: "Fácil" })).toBeTruthy();
  });

  it("drops the cards read with the sensitive drawer open as soon as it closes", async () => {
    let answer: (q: ReviewQueue) => void = () => {};
    const reviewQueue = vi
      .fn<() => Promise<ReviewQueue>>()
      .mockResolvedValueOnce(due)
      .mockReturnValueOnce(new Promise<ReviewQueue>((r) => (answer = r)));
    const api = fakeApi({ reviewQueue });
    const at = (open: boolean) => (
      <SensitiveOpenContext.Provider value={open}>
        <ApiContext.Provider value={api}>
          <ReviewView version={0} onOpen={vi.fn()} />
        </ApiContext.Provider>
      </SensitiveOpenContext.Provider>
    );
    const { rerender } = render(at(true));
    await reveal();
    expect(await screen.findByShadowText("A insulina reduziu a glicemia.")).toBeTruthy();
    rerender(at(false));
    // Gone before Rust answers again, which it does without the card.
    expect(screen.queryByShadowText("A insulina reduziu a glicemia.")).toBeNull();
    expect(reviewQueue).toHaveBeenCalledTimes(2);
    await act(async () => answer({ due: [], due_count: 0, cards: 0, next: null }));
    expect(screen.queryByShadowText("A insulina reduziu a glicemia.")).toBeNull();
  });
});
