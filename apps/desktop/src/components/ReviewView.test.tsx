// The spaced review tab: an empty box says how to make cards, a due card
// shows its passage and the four answers with their waits, an answer goes
// to the vault and the queue it gives back is shown, and a card opens its
// PDF at the mark.
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ReviewView, waitText } from "./ReviewView";
import { ApiContext } from "../lib/context";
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
  render(
    <ApiContext.Provider value={provided}>
      <ReviewView version={0} onOpen={onOpen} />
    </ApiContext.Provider>,
  );
  return { onOpen };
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

describe("ReviewView", () => {
  it("says how to make cards when there are none", async () => {
    show({ reviewQueue: vi.fn(async () => ({ due: [], due_count: 0, cards: 0, next: null })) });
    expect(await screen.findByShadowText(/No leitor de PDF, toque no ícone de cartões/)).toBeTruthy();
  });

  it("shows a due card and sends the answer, then the queue that follows", async () => {
    const reviewAnswer = vi.fn(async () => done);
    show({ reviewQueue: vi.fn(async () => due), reviewAnswer });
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
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir no PDF" }));
    expect(onOpen).toHaveBeenCalledWith(card);
  });

  it("says why an answer was not kept and leaves the card on screen", async () => {
    show({
      reviewQueue: vi.fn(async () => due),
      reviewAnswer: vi.fn(() => Promise.reject({ code: "not_found", params: {} })),
    });
    fireEvent.click(await screen.findByShadowRole("button", { name: `Esqueci: volta ${waitText(0.001, "pt-BR")}` }));
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    expect(screen.getByShadowText("A insulina reduziu a glicemia.")).toBeTruthy();
  });

  it("shows the answers without waits when the schedule could not be worked out", async () => {
    show({ reviewQueue: vi.fn(async () => ({ ...due, due: [{ ...card, waits: [] }] })) });
    expect(await screen.findByShadowRole("button", { name: "Fácil" })).toBeTruthy();
  });
});
