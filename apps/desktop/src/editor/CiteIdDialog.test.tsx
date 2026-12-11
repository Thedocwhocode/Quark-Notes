import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { CompletionContext, type Completion, type CompletionResult } from "@codemirror/autocomplete";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { t } from "../i18n";
import type { CitedReference } from "../lib/types";
import { citeIdSource, citeRange, type CiteAsk } from "./citeById";
import { CiteIdDialog } from "./CiteIdDialog";

const made: CitedReference = { note_id: "r9", key: "moreira2019sono", title: "Sono e memória", added: true };

/** An editor where `@pmid:31234567` was typed and PubMed chosen: the dialog's ask. */
async function typed(doc = "Como visto @pmid:31234567") {
  const view = new EditorView({ state: EditorState.create({ doc, extensions: [citeRange] }) });
  let ask: CiteAsk | null = null;
  const source = citeIdSource({ find: async () => null, ask: (a) => (ask = a), t: (k) => k, pause: 0 });
  const res = (await source(new CompletionContext(view.state, doc.length, false))) as CompletionResult;
  const option = res.options[0];
  (option.apply as (v: EditorView, c: Completion, f: number, to: number) => void)(view, option, res.from, doc.length);
  return { view, ask: ask! };
}

function show(view: EditorView, ask: CiteAsk, referenceCiteId: (...a: unknown[]) => Promise<CitedReference>) {
  const onClose = vi.fn();
  const onCited = vi.fn();
  render(
    <CiteIdDialog
      ask={ask}
      api={{ referenceCiteId: referenceCiteId as never }}
      getView={() => view}
      onClose={onClose}
      onCited={onCited}
    />,
  );
  return { onClose, onCited };
}

describe("CiteIdDialog", () => {
  it("names the identifier and the service and sends nothing until the person says yes", async () => {
    const { view, ask } = await typed();
    const send = vi.fn(async () => made);
    const { onCited, onClose } = show(view, ask, send);
    expect(await screen.findByShadowText(t("editor:cite_ask", { id: "PMID 31234567", service: "PubMed" }))).toBeTruthy();
    expect(send).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowRole("button", { name: t("editor:cite_ask_yes", { service: "PubMed" }) }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(send).toHaveBeenCalledWith("pmid", "31234567", "pubmed");
    expect(view.state.doc.toString()).toBe("Como visto .cite {moreira2019sono}");
    // The reference goes along, so the window can show the new note in the list.
    expect(onCited).toHaveBeenCalledWith(t("editor:cite_added", { key: "moreira2019sono" }), made);
  });

  it("sends nothing and keeps the text when the person says no", async () => {
    const { view, ask } = await typed();
    const send = vi.fn(async () => made);
    const { onClose } = show(view, ask, send);
    fireEvent.click(await screen.findByShadowRole("button", { name: t("editor:cite_ask_no") }));
    expect(onClose).toHaveBeenCalled();
    expect(send).not.toHaveBeenCalled();
    expect(view.state.doc.toString()).toBe("Como visto @pmid:31234567");
    expect(view.state.field(citeRange)).toBeNull();
  });

  it("gives the key to type when the token changed during the lookup", async () => {
    const { view, ask } = await typed();
    let answer: (r: CitedReference) => void = () => undefined;
    const send = vi.fn(() => new Promise<CitedReference>((r) => (answer = r)));
    const { onCited } = show(view, ask, send);
    fireEvent.click(await screen.findByShadowRole("button", { name: t("editor:cite_ask_yes", { service: "PubMed" }) }));
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: "Texto reescrito" } });
    answer({ ...made, added: false });
    await waitFor(() =>
      expect(onCited).toHaveBeenCalledWith(
        t("editor:cite_moved", { key: "moreira2019sono", cite: ".cite {moreira2019sono}" }),
        { ...made, added: false },
      ),
    );
    expect(view.state.doc.toString()).toBe("Texto reescrito");
  });

  it("keeps the dialog open with the reason when the lookup fails", async () => {
    const { view, ask } = await typed();
    const send = vi.fn(async (): Promise<CitedReference> => {
      throw { code: "reference_lookup_not_found", params: { service: "PubMed" } };
    });
    const { onClose, onCited } = show(view, ask, send);
    fireEvent.click(await screen.findByShadowRole("button", { name: t("editor:cite_ask_yes", { service: "PubMed" }) }));
    expect(
      await screen.findByShadowText(t("errors:reference_lookup_not_found", { service: "PubMed" })),
    ).toBeTruthy();
    expect(onClose).not.toHaveBeenCalled();
    expect(onCited).not.toHaveBeenCalled();
    expect(view.state.doc.toString()).toBe("Como visto @pmid:31234567");
  });
});
