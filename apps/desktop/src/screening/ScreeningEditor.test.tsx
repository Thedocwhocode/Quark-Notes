// Checks the screening as a person uses it: the first stage lists what is
// left to decide and opens an article's note; a decision is stored at
// once; at the full text an exclusion waits for its reason, and with no
// reasons yet the reasons tab opens; a search is brought in from a file
// after the changes on screen are stored; reasons are added; the PRISMA
// tab shows the counts the vault worked out; the export saves the diagram
// in the window's language; a read-only screening offers no decisions.
// Deliverable 3b: a blind stage hides the outcomes and finishes when the
// reviewer says so; a disagreement shows everyone's decision and is
// settled; the reviewers' tab names everyone, reads kappa and asks twice
// before opening a stage still hidden.
import { describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { ScreeningEditor } from "./ScreeningEditor";
import { fakeApi } from "../test/app";
import { findDialog } from "../test/dialog";
import { pickSelect } from "../test/select";
import { flip } from "../test/switch";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext } from "../lib/sensitive";
import type { Api } from "../lib/api";
import type { NoteSummary, ScreeningOp, ScreeningRecord, ScreeningStageState, ScreeningView } from "../lib/types";

const stage = (over: Partial<ScreeningStageState> = {}): ScreeningStageState => ({
  mine: null,
  outcome: "pending",
  reason: "",
  voters: 0,
  resolved: false,
  hidden: false,
  votes: [],
  ...over,
});
const record = (id: string, title: string, over: Partial<ScreeningRecord> = {}): ScreeningRecord => ({
  id,
  note: `n-${id}`,
  article: { title, key: "", year: 2025, doi: "", missing: false, guarded: false, held: false },
  sources: ["s1"],
  duplicate: false,
  same_as: null,
  ta: stage(),
  ft: null,
  ...over,
});

/** One search of three records: one to decide, one past the first stage
 * (its full text still to decide), one a duplicate. */
const SCREENING: ScreeningView = {
  title: "Revisão do sono",
  me: "a".repeat(24),
  sources: [{ id: "s1", name: "PubMed", date: "2026-03-02", format: "ris", found: 3 }],
  reasons: [],
  records: [
    record("r1", "Caminhada e glicemia"),
    record("r2", "Sono e pressão", {
      ta: stage({ mine: { verdict: "include", reason: "" }, outcome: "include", voters: 1 }),
      ft: stage(),
    }),
    record("r3", "Sono e pressão (cópia)", { duplicate: true }),
  ],
  prisma: {
    sources: [{ name: "PubMed", found: 3 }],
    identified: 3,
    duplicates: 1,
    screened: 2,
    ta_excluded: 0,
    ta_pending: 1,
    sought: 1,
    not_retrieved: 0,
    assessed: 0,
    ft_excluded: [],
    ft_excluded_total: 0,
    ft_pending: 1,
    included: 0,
  },
  blind: false,
  reviewers: [],
  ta: { records: 2, revealed: true },
  ft: { records: 1, revealed: true },
  agreement: [],
};

const summary = { id: "t1", title: "Revisão do sono", kind: "screening" } as NoteSummary;

/** Shows screening note "t1". */
function show(extra: Partial<Api> = {}, readOnly = false, screening: ScreeningView = SCREENING) {
  const screeningApply = vi.fn((_id: string, _ops: ScreeningOp[]) => Promise.resolve(summary));
  const screeningRead = vi.fn(() => Promise.resolve(screening));
  const screeningAbstracts = vi.fn(() => Promise.resolve({}));
  const api = fakeApi({ screeningRead, screeningApply, screeningAbstracts, ...extra });
  const onOpenNote = vi.fn();
  const onImported = vi.fn();
  render(
    <ApiContext.Provider value={api}>
      <ScreeningEditor noteId="t1" onSummary={vi.fn()} readOnly={readOnly} onOpenNote={onOpenNote} onImported={onImported} />
    </ApiContext.Provider>,
  );
  return { screeningApply, screeningRead, onOpenNote, onImported };
}

/** Every change sent to the vault so far, in order, whatever the batches. */
const sent = (apply: ReturnType<typeof vi.fn>) => apply.mock.calls.flatMap((c) => c[1] as ScreeningOp[]);
/** The decision buttons of the record titled `title`. */
const decision = (title: string) => screen.getByShadowRole("group", { name: `Sua decisão sobre ${title}` });
const openTab = async (name: RegExp) => fireEvent.click(await screen.findByShadowRole("tab", { name }));

const ME = SCREENING.me;
const OTHER = "b".repeat(24);
const progress = (decided: number, finished = false) => ({
  ta: { decided, finished },
  ft: { decided: 0, finished: false },
});
/** Two reviewers screening blind: this one decided both records and the
 * other one, so the first stage is still hidden. */
const BLIND: ScreeningView = {
  ...SCREENING,
  blind: true,
  records: [
    record("r1", "Caminhada e glicemia", { ta: stage({ hidden: true, mine: { verdict: "include", reason: "" }, voters: 1 }) }),
    record("r2", "Sono e pressão", { ta: stage({ hidden: true, mine: { verdict: "maybe", reason: "" }, voters: 1 }) }),
    record("r3", "Sono e pressão (cópia)", { duplicate: true }),
  ],
  reviewers: [
    { id: ME, name: "", ...progress(2) },
    { id: OTHER, name: "", ...progress(1) },
  ],
  ta: { records: 2, revealed: false },
  ft: { records: 0, revealed: false },
};
/** The same two once both finished: they disagree on one record. */
const REVEALED: ScreeningView = {
  ...BLIND,
  records: [
    record("r1", "Caminhada e glicemia", {
      ta: stage({
        mine: { verdict: "include", reason: "" },
        outcome: "conflict",
        voters: 2,
        votes: [
          { reviewer: ME, verdict: "include", reason: "" },
          { reviewer: OTHER, verdict: "exclude", reason: "" },
        ],
      }),
    }),
    record("r2", "Sono e pressão", { ta: stage({ mine: { verdict: "include", reason: "" }, outcome: "include", voters: 2 }), ft: stage() }),
  ],
  reviewers: [
    { id: ME, name: "Ana", ...progress(2, true) },
    { id: OTHER, name: "Bia", ...progress(2, true) },
  ],
  ta: { records: 2, revealed: true },
  ft: { records: 1, revealed: false },
  agreement: [{ stage: "ta", a: ME, b: OTHER, records: 2, agreed: 1, kappa: 0 }],
};

describe("screening note editor", () => {
  it("lists what is left to decide and opens an article's note", async () => {
    const { onOpenNote } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir Caminhada e glicemia" }));
    expect(onOpenNote).toHaveBeenCalledWith("n-r1");
    // The tab counts the records screened (the duplicate is not).
    expect(screen.getByShadowRole("tab", { name: "Título e resumo (2)" })).toBeTruthy();
    expect(screen.getByShadowText("achado em PubMed")).toBeTruthy();
    // Decided and duplicate records wait under "Todos".
    expect(screen.queryByShadowRole("button", { name: "Abrir Sono e pressão" })).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Todos (3)" }));
    expect(await screen.findByShadowRole("button", { name: "Abrir Sono e pressão" })).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Sono e pressão (cópia) não é duplicado" })).toBeTruthy();
  });

  it("stores a decision and marks a missed duplicate", async () => {
    const { screeningApply, screeningRead } = show();
    await screen.findByShadowRole("button", { name: "Abrir Caminhada e glicemia" });
    fireEvent.click(within(decision("Caminhada e glicemia")).getByShadowRole("button", { name: "Incluir" }));
    await waitFor(() => expect(sent(screeningApply)).toHaveLength(1));
    expect(sent(screeningApply)[0]).toEqual({ op: "decide", stage: "ta", record: "r1", verdict: "include", reason: "" });
    // A decision moves the counts: the screening is read again.
    await waitFor(() => expect(screeningRead).toHaveBeenCalledTimes(2));
    fireEvent.click(screen.getByShadowRole("button", { name: "Todos (3)" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Marcar Sono e pressão como duplicado" }));
    await waitFor(() => expect(sent(screeningApply)).toHaveLength(2));
    expect(sent(screeningApply)[1]).toEqual({ op: "markDuplicate", record: "r2", duplicate: true });
  });

  it("sends the person to the reasons when a full-text exclusion has none", async () => {
    const { screeningApply } = show();
    await openTab(/^Texto completo/);
    fireEvent.click(within(decision("Sono e pressão")).getByShadowRole("button", { name: "Excluir" }));
    expect(await screen.findByShadowText("Para excluir no texto completo, crie antes os motivos de exclusão.")).toBeTruthy();
    expect(screen.getByShadowRole("tabpanel", { name: "Motivos (0)" })).toBeTruthy();
    expect(screeningApply).not.toHaveBeenCalled();
  });

  it("stores a full-text exclusion only with its reason", async () => {
    const withReasons = { ...SCREENING, reasons: [{ id: "x", label: "População errada" }] };
    const { screeningApply } = show({}, false, withReasons);
    await openTab(/^Texto completo/);
    fireEvent.click(within(decision("Sono e pressão")).getByShadowRole("button", { name: "Excluir" }));
    await screen.findByShadowRole("button", { name: "Desfazer a decisão sobre Sono e pressão" });
    expect(screeningApply).not.toHaveBeenCalled();
    await pickSelect(document.body, "x");
    await waitFor(() => expect(sent(screeningApply)).toEqual([{ op: "decide", stage: "ft", record: "r2", verdict: "exclude", reason: "x" }]));
  });

  it("backs out of a full-text exclusion without losing the decision already stored", async () => {
    const decidedFt = {
      ...SCREENING,
      reasons: [{ id: "x", label: "População errada" }],
      records: SCREENING.records.map((r) =>
        r.id === "r2" ? { ...r, ft: stage({ mine: { verdict: "include" as const, reason: "" }, outcome: "include" as const, voters: 1 }) } : r,
      ),
    };
    const { screeningApply } = show({}, false, decidedFt);
    await openTab(/^Texto completo/);
    fireEvent.click(await screen.findByShadowRole("button", { name: /^Todos/ }));
    const group = await screen.findByShadowRole("group", { name: "Sua decisão sobre Sono e pressão" });
    fireEvent.click(within(group).getByShadowRole("button", { name: "Excluir" }));
    await waitFor(() => expect(within(group).getByShadowRole("button", { name: "Excluir" }).getAttribute("aria-pressed")).toBe("true"));
    fireEvent.click(screen.getByShadowRole("button", { name: "Desfazer a decisão sobre Sono e pressão" }));
    await waitFor(() => expect(within(group).getByShadowRole("button", { name: "Incluir" }).getAttribute("aria-pressed")).toBe("true"));
    expect(screeningApply).not.toHaveBeenCalled();
  });

  it("brings a search in from a file once the changes on screen are stored", async () => {
    const screeningImport = vi.fn(() => Promise.resolve({ format: "ris", found: 4, added: 3, duplicates: 1, new_articles: 2 }));
    const { screeningRead, onImported } = show({ screeningImport });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Importar busca" }));
    const dialog = await findDialog("Importar busca");
    fireEvent.input(within(dialog).getByShadowLabelText("Base"), { target: { value: " Embase\t" } });
    fireEvent.input(within(dialog).getByShadowLabelText("Dia da busca"), { target: { value: "2026-02-31" } });
    expect(await within(dialog).findByShadowText("Use um dia que exista, como 02/11/2026.")).toBeTruthy();
    expect(within(dialog).getByShadowRole("button", { name: "Escolher arquivo" }).hasAttribute("disabled")).toBe(true);
    fireEvent.input(within(dialog).getByShadowLabelText("Dia da busca"), { target: { value: "2026-02-28" } });
    const input = screen.getByTestId("arquivo-da-busca") as HTMLInputElement;
    fireEvent.change(input, { target: { files: [new File(["TY  - JOUR\nER  - \n"], "embase.ris", { type: "text/plain" })] } });
    await waitFor(() => expect(screeningImport).toHaveBeenCalledWith("t1", "Embase", "2026-02-28", "TY  - JOUR\nER  - \n"));
    expect(await screen.findByShadowText(/3 registros novos de 4 no arquivo\./)).toBeTruthy();
    expect(screen.getByShadowText(/1 repetido ficou de fora/)).toBeTruthy();
    expect(onImported).toHaveBeenCalled();
    await waitFor(() => expect(screeningRead).toHaveBeenCalledTimes(2));
  });

  it("adds a reason at the end", async () => {
    const { screeningApply } = show();
    await openTab(/^Motivos/);
    fireEvent.input(await screen.findByShadowLabelText("Novo motivo"), { target: { value: "  Desenho errado " } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar" }));
    await waitFor(() => expect(sent(screeningApply)).toHaveLength(1));
    expect(sent(screeningApply)[0]).toMatchObject({ op: "addReason", label: "Desenho errado" });
  });

  it("puts a reason's label back when it is cleared, since the vault refuses a blank one", async () => {
    const withReasons = { ...SCREENING, reasons: [{ id: "x", label: "População errada" }] };
    const { screeningApply } = show({}, false, withReasons);
    await openTab(/^Motivos/);
    const field = (await screen.findByShadowLabelText("Motivo 1")) as HTMLInputElement;
    // Assistive technology is told the label cannot be left blank.
    expect(field.getAttribute("aria-required")).toBe("true");
    fireEvent.focus(field);
    fireEvent.change(field, { target: { value: "   " } });
    fireEvent.blur(field);
    await waitFor(() => expect(field.value).toBe("População errada"));
    expect(screeningApply).not.toHaveBeenCalled();
  });

  it("names a record two devices brought in at once as the same article, with no duplicate switch", async () => {
    const twins = {
      ...SCREENING,
      records: [
        ...SCREENING.records,
        record("r4", "Caminhada e glicemia", { duplicate: true, same_as: "r1", ta: stage({ outcome: "include", voters: 1 }) }),
      ],
    };
    show({}, false, twins);
    fireEvent.click(await screen.findByShadowRole("button", { name: /^Todos/ }));
    expect(await screen.findByShadowText(/Mesmo artigo de outro registro/)).toBeTruthy();
    // Where the work stands shows on the repeat too.
    expect(screen.getByShadowText("A decisão sobre este artigo fica no outro registro: Incluído")).toBeTruthy();
    // Its twin decides for both: marking it a duplicate or not changes nothing.
    expect(screen.queryAllByShadowRole("button", { name: /Caminhada e glicemia (não é duplicado|como duplicado)/ })).toHaveLength(1);
  });

  it("shows the PRISMA counts and saves the diagram in the window's language", async () => {
    const screeningSavePrisma = vi.fn(() => Promise.resolve("/home/ana/Downloads/Revisão do sono.svg"));
    show({ screeningSavePrisma });
    await openTab(/^Diagrama PRISMA/);
    expect(await screen.findByShadowText("Bases de dados (n = 3)")).toBeTruthy();
    expect(screen.getByShadowText("Duplicados (n = 1)")).toBeTruthy();
    expect(screen.getByShadowText("Registros triados (n = 2)")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Exportar" }));
    fireEvent.click(await screen.findByShadowText("Diagrama PRISMA (SVG)"));
    await waitFor(() => expect(screeningSavePrisma).toHaveBeenCalledTimes(1));
    expect(screeningSavePrisma.mock.calls[0]).toEqual(["t1", expect.objectContaining({ duplicates: "Duplicados" })]);
  });

  it("saves the decisions naming a sensitive article by its title, and its record only when asked", async () => {
    const screeningSaveCsv = vi
      .fn()
      .mockResolvedValueOnce({ path: "/home/ana/Downloads/Revisão do sono.csv", leftOut: 1 })
      .mockResolvedValueOnce({ path: "/home/ana/Downloads/Revisão do sono (2).csv", leftOut: 0 });
    show({ screeningSaveCsv });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Exportar" }));
    fireEvent.click(await screen.findByShadowText("Decisões (CSV)"));
    expect(await screen.findByShadowText(/1 artigo de nota sensível saiu no arquivo sem os dados dele: a linha fica com o título da nota, as buscas e as decisões\./)).toBeTruthy();
    expect(screeningSaveCsv).toHaveBeenLastCalledWith("t1", expect.anything(), false);
    // No provider: the drawer reads as closed and there is no way to ask
    // for the password here, so no button offers what it cannot do.
    expect(screen.queryByShadowText("Incluir mesmo assim")).toBeNull();
    expect(screeningSaveCsv).toHaveBeenCalledTimes(1);
  });

  it("hides a blind stage's outcomes and finishes it on the reviewer's word", async () => {
    const { screeningApply } = show({}, false, BLIND);
    expect(await screen.findByShadowText("Às cegas: você decidiu 2 de 2. Os outros não aparecem até todos terminarem.")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Todos (3)" }));
    expect(screen.getAllByShadowText("Às cegas")).toHaveLength(2);
    fireEvent.click(screen.getByShadowRole("button", { name: "Terminei título e resumo" }));
    await waitFor(() => expect(sent(screeningApply)).toEqual([{ op: "finish", stage: "ta", done: true }]));
    // The full text waits for the first stage, and the diagram says why
    // its counts are short.
    await openTab(/^Texto completo/);
    expect(screen.getByShadowText("O texto completo abre quando todos terminarem título e resumo.")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Terminei o texto completo" })).toBeNull();
    await openTab(/^Diagrama PRISMA/);
    expect(screen.getByShadowText(/^Triagem às cegas: as contagens/)).toBeTruthy();
  });

  it("shows the work left when a decision was taken back after finishing", async () => {
    // Finished, then one decision taken back: the stored "finished" no
    // longer holds, so the bar and the reviewers' tab show the work left,
    // and the button still takes the stored "finished" back.
    const stale: ScreeningView = {
      ...BLIND,
      reviewers: [
        { id: ME, name: "", ...progress(1, true) },
        { id: OTHER, name: "", ...progress(1) },
      ],
    };
    const { screeningApply } = show({}, false, stale);
    expect(await screen.findByShadowText("Às cegas: você decidiu 1 de 2. Os outros não aparecem até todos terminarem.")).toBeTruthy();
    expect(screen.queryByShadowText(/^Você terminou/)).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Ainda não terminei" }));
    await waitFor(() => expect(sent(screeningApply)).toEqual([{ op: "finish", stage: "ta", done: false }]));
    await openTab(/^Revisores/);
    expect(screen.getAllByShadowText(/Título e resumo: 1 de 2 decididos/)).toHaveLength(2);
    expect(screen.queryByShadowText(/terminou/)).toBeNull();
  });

  it("shows a disagreement side by side and stores the team's settlement", async () => {
    const { screeningApply } = show({}, false, REVEALED);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Divergências (1)" }));
    expect(await screen.findByShadowText("Ana (você): Incluir · Bia: Excluir")).toBeTruthy();
    await pickSelect(document.body, "include", ".qn-sc-votes md-outlined-select");
    await waitFor(() => expect(sent(screeningApply)).toEqual([{ op: "resolve", stage: "ta", record: "r1", verdict: "include", reason: "" }]));
  });

  it("names the reviewers, reads kappa and asks twice before opening a hidden stage", async () => {
    show({}, false, REVEALED);
    await openTab(/^Revisores/);
    expect(screen.getByShadowText("Ana (você)")).toBeTruthy();
    expect(screen.getByShadowText("concordaram em 1 de 2 · kappa de Cohen 0,00 (leve)")).toBeTruthy();
    cleanup();
    const { screeningApply } = show({}, false, BLIND);
    await openTab(/^Revisores/);
    flip(await screen.findByShadowRole("switch", { name: "Triagem às cegas" }), false);
    expect(await screen.findByShadowText("Desligar agora mostra as decisões dos outros revisores antes de todos terminarem.")).toBeTruthy();
    expect(screeningApply).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowRole("button", { name: "Desligar mesmo assim" }));
    await waitFor(() => expect(sent(screeningApply)).toEqual([{ op: "setBlind", blind: false }]));
  });

  it("offers no decisions or imports when read-only", async () => {
    const { screeningApply } = show({}, true);
    // Read-only shows every record at once.
    expect(await screen.findByShadowRole("button", { name: "Abrir Sono e pressão" })).toBeTruthy();
    expect(screen.queryByShadowRole("group", { name: /Sua decisão/ })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: "Importar busca" })).toBeNull();
    expect(screeningApply).not.toHaveBeenCalled();
  });
});

describe("the abstracts of a screening", () => {
  it("shows each record's abstract to decide by title and abstract, and says when it has none", async () => {
    const screeningAbstracts = vi.fn(() => Promise.resolve({ r1: "Ensaio com 84 adultos.\n\nSem perdas." }));
    const records = [
      record("r1", "Caminhada e glicemia"),
      record("r2", "Sono e pressão"),
      record("r3", "Diário", { article: { title: "Diário", key: "", year: null, doi: "", missing: false, guarded: true, held: true } }),
    ];
    show({ screeningAbstracts }, false, { ...SCREENING, records });
    expect(await screen.findByShadowText("Ensaio com 84 adultos.")).toBeTruthy();
    expect(screen.getByShadowText("Sem perdas.")).toBeTruthy();
    // r2 has none; r3 is a sensitive article held back, so nothing is asked or said.
    expect(screen.getAllByShadowText("O registro deste artigo não tem resumo.")).toHaveLength(1);
    expect(screeningAbstracts).toHaveBeenCalledTimes(1);
    expect(screeningAbstracts).toHaveBeenCalledWith("t1", ["r1", "r2"], expect.any(Boolean));
  });

  it("says when an abstract could not be read", async () => {
    show({ screeningAbstracts: vi.fn(() => Promise.reject({ code: "io", params: {} })) });
    expect(await screen.findByShadowText("Não foi possível ler o resumo. Abra o artigo para vê-lo.")).toBeTruthy();
    // Deciding does not wait for it.
    expect(decision("Caminhada e glicemia")).toBeTruthy();
  });

  it("drops the abstracts read with the sensitive drawer open as soon as it closes", async () => {
    let answer: (v: Record<string, string>) => void = () => {};
    const screeningAbstracts = vi
      .fn()
      .mockResolvedValueOnce({ r1: "Relato de uma paciente." })
      .mockReturnValueOnce(new Promise((r) => (answer = r)));
    const api = fakeApi({ screeningRead: vi.fn(() => Promise.resolve(SCREENING)), screeningAbstracts });
    const at = (open: boolean) => (
      <SensitiveOpenContext.Provider value={open}>
        <ApiContext.Provider value={api}>
          <ScreeningEditor noteId="t1" onSummary={vi.fn()} />
        </ApiContext.Provider>
      </SensitiveOpenContext.Provider>
    );
    const { rerender } = render(at(true));
    expect(await screen.findByShadowText("Relato de uma paciente.")).toBeTruthy();
    expect(screeningAbstracts).toHaveBeenLastCalledWith("t1", ["r1"], false);
    rerender(at(false));
    expect(screen.queryByShadowText("Relato de uma paciente.")).toBeNull();
    await waitFor(() => expect(screeningAbstracts).toHaveBeenLastCalledWith("t1", ["r1"], true));
    answer({});
    expect(await screen.findByShadowText("O registro deste artigo não tem resumo.")).toBeTruthy();
  });
});
