// Checks the manuscript as a person uses it: the outline shows each
// chapter with its level, words and goal, and the words of the whole
// against its goal; sections move, change level and get a goal; a section
// whose note is in the trash is flagged and does not open; notes come in
// from the picker in the order ticked; a new chapter is written after the
// last section once the changes are stored, and none while one is
// refused; the export says where the file
// went and what it left out; a read-only manuscript changes nothing.
// Versions (deliverable 1b) are kept under a name once the changes are
// stored, renamed, deleted after a confirmation, exported, and compared
// with the text now, the unchanged paragraphs folded.
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { ManuscriptEditor } from "./ManuscriptEditor";
import { NO_THESIS } from "./model";
import { pickSelect } from "../test/select";
import { fakeApi } from "../test/app";
import { findDialog } from "../test/dialog";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext } from "../lib/sensitive";
import type { Api } from "../lib/api";
import type { Comparison, ManuscriptOp, ManuscriptView, NoteSummary, ThesisSaved } from "../lib/types";
import { noteSaves } from "../lib/noteSaves";

/** A thesis of three sections: a chapter with a goal, a section under it,
 * and a chapter whose note is in the trash. */
const THESIS: ManuscriptView = {
  title: "Tese do sono",
  goal: 1000,
  words: 250,
  sections: [
    { id: "s1", note: "n1", depth: 1, goal: 400, title: "Introdução", words: 200, state: "ready", part: "texto", guarded: false },
    { id: "s2", note: "n2", depth: 2, goal: 0, title: "Objetivos", words: 50, state: "ready", part: "texto", guarded: false },
    { id: "s3", note: "n3", depth: 1, goal: 0, title: "Métodos", words: 90, state: "trashed", part: "texto", guarded: false },
  ],
  versions: [],
  thesis: NO_THESIS,
};

/** The thesis with two versions kept, newest first. */
const KEPT: ManuscriptView = {
  ...THESIS,
  versions: [
    { id: "v2", name: "Depois da banca", at: Date.UTC(2026, 10, 20, 15), words: 240 },
    { id: "v1", name: "Enviada ao orientador", at: Date.UTC(2026, 9, 2, 12), words: 180 },
  ],
};

const note = (id: string, title: string, extra: Partial<NoteSummary> = {}) =>
  ({ id, title, kind: "doc", trashed: false, excerpt: "", folder_id: null, ...extra }) as NoteSummary;
/** The notes the picker reads: one already in the manuscript, two loose
 * drafts, a table, a trashed draft and the manuscript itself. */
const NOTES = [
  note("n1", "Introdução"),
  note("n4", "Discussão"),
  note("n5", "Conclusão"),
  note("t1", "Planilha", { kind: "table" }),
  note("n6", "Rascunho velho", { trashed: true }),
  note("m1", "Tese do sono", { kind: "manuscript" }),
];

const summary = { id: "m1", title: "Tese do sono", kind: "manuscript" } as NoteSummary;

/** Shows manuscript note "m1". */
function show(extra: Partial<Api> = {}, readOnly = false, manuscript: ManuscriptView = THESIS) {
  const manuscriptApply = vi.fn((_id: string, _ops: ManuscriptOp[]) => Promise.resolve(summary));
  const manuscriptRead = vi.fn(() => Promise.resolve(manuscript));
  const api = fakeApi({ manuscriptRead, manuscriptApply, notes: vi.fn(() => Promise.resolve(NOTES)), ...extra });
  const onOpenNote = vi.fn();
  const onChapterMade = vi.fn();
  render(
    <ApiContext.Provider value={api}>
      <ManuscriptEditor noteId="m1" onSummary={vi.fn()} readOnly={readOnly} onOpenNote={onOpenNote} onChapterMade={onChapterMade} />
    </ApiContext.Provider>,
  );
  return { manuscriptApply, manuscriptRead, onOpenNote, onChapterMade };
}

/** Every change sent to the vault so far, in order, whatever the batches. */
const sent = (apply: ReturnType<typeof vi.fn>) => apply.mock.calls.flatMap((c) => c[1] as ManuscriptOp[]);
const type = (scope: HTMLElement, label: string, value: string) =>
  fireEvent.input(within(scope).getByShadowLabelText(label), { target: { value } });
const press = async (name: string) => fireEvent.click(await screen.findByShadowRole("button", { name }));
/** Asks for a new chapter titled `title`, as typed. */
async function newChapter(title: string) {
  await press("Novo capítulo");
  const dialog = await findDialog("Novo capítulo");
  type(dialog, "Título do capítulo", title);
  fireEvent.click(within(dialog).getByShadowRole("button", { name: "Criar capítulo" }));
}

describe("manuscript note editor", () => {
  it("shows the outline with levels, words and goals, and opens a readable section", async () => {
    const { onOpenNote } = show();
    await press("Abrir Introdução");
    expect(onOpenNote).toHaveBeenCalledWith("n1");
    expect(screen.getByShadowText(/250 palavras · meta de 1.000 \(25%\)/)).toBeTruthy();
    expect(screen.getByShadowText(/200 palavras · meta de 400 \(50%\)/)).toBeTruthy();
    expect(screen.getByShadowText("Seção")).toBeTruthy();
    // The trashed chapter says so and has no link to a note that cannot open.
    expect(screen.getByShadowText("Na lixeira: fica fora da exportação")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Abrir Métodos" })).toBeNull();
    expect(screen.getByShadowText("3 seções")).toBeTruthy();
  });

  it("moves a section and changes its level, never past the ends", async () => {
    const { manuscriptApply } = show();
    expect((await screen.findByShadowRole("button", { name: "Subir Introdução" })).hasAttribute("disabled")).toBe(true);
    expect(screen.getByShadowRole("button", { name: "Subir um nível: Introdução" }).hasAttribute("disabled")).toBe(true);
    await press("Descer Introdução");
    await waitFor(() => expect(sent(manuscriptApply)).toEqual([{ op: "moveSection", id: "s1", after: "s2" }]));
    await press("Subir um nível: Objetivos");
    await press("Descer um nível: Métodos");
    await waitFor(() => expect(sent(manuscriptApply)).toHaveLength(3));
    expect(sent(manuscriptApply).slice(1)).toEqual([
      { op: "setDepth", id: "s2", depth: 1 },
      { op: "setDepth", id: "s3", depth: 2 },
    ]);
  });

  it("sets a section's goal and the whole's, refusing what is not a number", async () => {
    const { manuscriptApply } = show();
    await press("Meta de palavras de Objetivos");
    let dialog = await findDialog("Meta de “Objetivos”");
    type(dialog, "Palavras", "1,5 mil");
    await waitFor(() => expect(within(dialog).getByShadowRole("button", { name: "Salvar" }).hasAttribute("disabled")).toBe(true));
    type(dialog, "Palavras", "1.500");
    await waitFor(() => expect(within(dialog).getByShadowRole("button", { name: "Salvar" }).hasAttribute("disabled")).toBe(false));
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent(manuscriptApply)).toEqual([{ op: "setSectionGoal", id: "s2", words: 1500 }]));
    await press("Meta");
    dialog = await findDialog("Meta do manuscrito");
    type(dialog, "Palavras", "");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent(manuscriptApply)).toHaveLength(2));
    expect(sent(manuscriptApply)[1]).toEqual({ op: "setGoal", words: 0 });
    // Without a goal, the whole shows only its words.
    expect(await screen.findByShadowText("250 palavras")).toBeTruthy();
  });

  it("takes a section out of the manuscript at once, keeping its note", async () => {
    const { manuscriptApply } = show();
    await press("Tirar Métodos do manuscrito (a nota continua)");
    await waitFor(() => expect(sent(manuscriptApply)).toEqual([{ op: "removeSection", id: "s3" }]));
    await waitFor(() => expect(screen.queryByShadowRole("button", { name: /Métodos/ })).toBeNull());
  });

  it("brings in text notes in the order they were ticked", async () => {
    const { manuscriptApply, manuscriptRead } = show();
    await press("Incluir notas");
    const dialog = await findDialog("Incluir notas no manuscrito");
    await within(dialog).findByShadowRole("checkbox", { name: "Conclusão" });
    // Only loose text notes outside the trash are offered.
    for (const absent of ["Introdução", "Planilha", "Rascunho velho", "Tese do sono"]) {
      expect(within(dialog).queryByShadowRole("checkbox", { name: absent })).toBeNull();
    }
    // Ticks and words typed do not outlive a cancelled opening.
    type(dialog, "Filtrar por palavras", "Disc");
    fireEvent.click(within(dialog).getByShadowRole("checkbox", { name: "Discussão" }));
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByShadowRole("dialog")).toBeNull());
    await press("Incluir notas");
    const again = await findDialog("Incluir notas no manuscrito");
    await within(again).findByShadowRole("checkbox", { name: "Conclusão" });
    expect(within(again).getByShadowRole("checkbox", { name: "Discussão" })).toHaveProperty("checked", false);
    expect(within(again).getByShadowLabelText("Filtrar por palavras")).toHaveProperty("value", "");
    fireEvent.click(within(again).getByShadowRole("checkbox", { name: "Conclusão" }));
    fireEvent.click(within(again).getByShadowRole("checkbox", { name: "Discussão" }));
    expect(within(again).getByShadowText("2º")).toBeTruthy();
    fireEvent.click(within(again).getByShadowRole("button", { name: "Incluir 2 notas" }));
    await waitFor(() => expect(sent(manuscriptApply)).toHaveLength(2));
    expect(sent(manuscriptApply).map((o) => ("note" in o ? o.note : null))).toEqual(["n5", "n4"]);
    expect(sent(manuscriptApply)[0]).toMatchObject({ op: "addSection", after: "s3" });
    // The vault reads the new notes' titles and words: read again.
    await waitFor(() => expect(manuscriptRead).toHaveBeenCalledTimes(2));
  });

  it("writes a new chapter, closes the dialog and reads the manuscript again", async () => {
    const manuscriptAddChapter = vi.fn(() => Promise.resolve(note("n9", "Resultados")));
    const { manuscriptRead, onChapterMade } = show({ manuscriptAddChapter });
    await newChapter("  Resultados\n");
    await waitFor(() => expect(onChapterMade).toHaveBeenCalled());
    // The vault puts it after the last section it keeps: no place is sent.
    expect(manuscriptAddChapter).toHaveBeenCalledWith("m1", expect.any(String), "Resultados", 1);
    await waitFor(() => expect(manuscriptRead).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByShadowRole("dialog", { name: "Novo capítulo" })).toBeNull());
  });

  it("keeps the dialog open with the reason when a new chapter was not written", async () => {
    const manuscriptAddChapter = vi.fn(() => Promise.reject(new Error("the manuscript is read-only")));
    const { onChapterMade } = show({ manuscriptAddChapter });
    await newChapter("Resultados");
    const dialog = await findDialog("Novo capítulo");
    expect(await within(dialog).findByShadowText(/read-only/)).toBeTruthy();
    // The title is still there to try again.
    expect((within(dialog).getByShadowLabelText("Título do capítulo") as HTMLInputElement).value).toBe("Resultados");
    expect(onChapterMade).not.toHaveBeenCalled();
  });

  it("lists a chapter's note left in the folder when it could not be linked nor trashed", async () => {
    const left = { code: "chapter_left", params: { title: "Resultados" }, cause: { code: "wrong_password" } };
    const manuscriptAddChapter = vi.fn(() => Promise.reject(left));
    const { onChapterMade } = show({ manuscriptAddChapter });
    await newChapter("Resultados");
    const dialog = await findDialog("Novo capítulo");
    expect(await within(dialog).findByShadowText(/não pôde ir para a lixeira/)).toBeTruthy();
    // The note exists, loose in the folder: the note list reads it again.
    expect(onChapterMade).toHaveBeenCalledTimes(1);
  });

  it("says when a chapter's note went to this device's trash only, and lists it again", async () => {
    const left = { code: "chapter_left_trash_here", params: { title: "Resultados" }, cause: { code: "wrong_password" } };
    const { onChapterMade } = show({ manuscriptAddChapter: vi.fn(() => Promise.reject(left)) });
    await newChapter("Resultados");
    const dialog = await findDialog("Novo capítulo");
    expect(await within(dialog).findByShadowText(/lixeira deste aparelho/)).toBeTruthy();
    expect(onChapterMade).toHaveBeenCalledTimes(1);
  });

  it("lets a chapter asked for before a cancel touch only that opening of the dialog", async () => {
    let answer: (e: unknown) => void = () => {};
    const manuscriptAddChapter = vi.fn(
      () =>
        new Promise<NoteSummary>((_, reject) => {
          answer = reject;
        }),
    );
    show({ manuscriptAddChapter });
    await newChapter("Resultados");
    await waitFor(() => expect(manuscriptAddChapter).toHaveBeenCalled());
    // Cancelled while the vault works, then opened again for another title.
    fireEvent.click(within(await findDialog("Novo capítulo")).getByShadowRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByShadowRole("dialog", { name: "Novo capítulo" })).toBeNull());
    await press("Novo capítulo");
    const again = await findDialog("Novo capítulo");
    type(again, "Título do capítulo", "Discussão");
    // The first chapter fails late: the new opening shows nothing of it.
    answer(new Error("disk busy"));
    await new Promise((r) => setTimeout(r, 20));
    expect(within(again).queryByShadowText(/disk busy/)).toBeNull();
    expect((within(again).getByShadowLabelText("Título do capítulo") as HTMLInputElement).value).toBe("Discussão");
    expect((within(again).getByShadowRole("button", { name: "Criar capítulo" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("offers to read the manuscript again when the read after a new chapter failed", async () => {
    const manuscriptAddChapter = vi.fn(() => Promise.resolve(note("n9", "Resultados")));
    let reads = 0;
    const manuscriptRead = vi.fn(() => (++reads === 2 ? Promise.reject(new Error("disk busy")) : Promise.resolve(THESIS)));
    show({ manuscriptAddChapter, manuscriptRead });
    await newChapter("Resultados");
    // The chapter exists: the dialog closes, and the screen says it may be behind.
    await waitFor(() => expect(screen.queryByShadowRole("dialog", { name: "Novo capítulo" })).toBeNull());
    expect(await screen.findByShadowText(/a tela pode não mostrar a última versão guardada/)).toBeTruthy();
    await press("Reler a nota");
    await waitFor(() => expect(manuscriptRead).toHaveBeenCalledTimes(3));
    await waitFor(() => expect(screen.queryByShadowText(/a tela pode não mostrar/)).toBeNull());
  });

  it("writes no chapter while a change on screen is refused", async () => {
    const manuscriptAddChapter = vi.fn(() => Promise.resolve(note("n9", "Resultados")));
    show({ manuscriptAddChapter, manuscriptApply: vi.fn(() => Promise.reject(new Error("refused"))) });
    await press("Tirar Métodos do manuscrito (a nota continua)");
    await newChapter("Resultados");
    // The dialog stays open and says why.
    const dialog = await findDialog("Novo capítulo");
    expect(await within(dialog).findByShadowText(/Feche o aviso para voltar ao manuscrito salvo/)).toBeTruthy();
    expect(manuscriptAddChapter).not.toHaveBeenCalled();
  });

  it("exports the chapters and says which were left out", async () => {
    const manuscriptSave = vi.fn(() => Promise.resolve({ path: "/home/ana/Downloads/Tese do sono.md", skipped: 1, leftOut: 0 }));
    show({ manuscriptSave });
    await press("Exportar .md");
    expect(await screen.findByShadowText("Salvo em /home/ana/Downloads/Tese do sono.md")).toBeTruthy();
    expect(screen.getByShadowText(/1 seção ficou de fora do arquivo/)).toBeTruthy();
    expect(manuscriptSave).toHaveBeenCalledWith("m1", undefined, false);
  });

  it("fills in the thesis details, keeping lists and lines as the vault takes them", async () => {
    const { manuscriptApply } = show();
    await press("Dados da tese");
    const dialog = await findDialog("Dados da tese");
    type(dialog, "Autor", "  Ana\tLima  ");
    type(dialog, "Banca examinadora", "Profa. Bia Reis\n\n  Prof. Caio Melo (UFX) ");
    type(dialog, "Palavras-chave", "sono; memória ;; ");
    type(dialog, "Ficha catalográfica", "Lima, Ana\r\nTese do sono.\t2026");
    await pickSelect(dialog, "dissertacao");
    fireEvent.click(within(dialog).getByShadowRole("switch", { name: "Fonte Arial em vez de Times" }));
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent(manuscriptApply)).toHaveLength(1));
    expect(sent(manuscriptApply)[0]).toEqual({
      op: "setThesis",
      details: {
        ...NO_THESIS,
        kind: "dissertacao",
        author: "Ana Lima",
        examiners: ["Profa. Bia Reis", "Prof. Caio Melo (UFX)"],
        keywords: ["sono", "memória"],
        sans: true,
        ficha: "Lima, Ana\nTese do sono. 2026",
      },
      before: THESIS.thesis,
    });
  });

  it("will not keep a board longer than the vault takes", async () => {
    const { manuscriptApply } = show();
    await press("Dados da tese");
    const dialog = await findDialog("Dados da tese");
    type(dialog, "Banca examinadora", Array.from({ length: 11 }, (_, i) => `Prof. ${i}`).join("\n"));
    const save = within(dialog).getByShadowRole("button", { name: "Salvar" });
    await waitFor(() => expect(save.hasAttribute("disabled")).toBe(true));
    expect(within(dialog).getAllByShadowText("Até 10 itens, com até 300 caracteres cada.").length).toBeGreaterThan(0);
    fireEvent.click(save);
    expect(sent(manuscriptApply)).toEqual([]);
  });

  it("sets the part a section plays in the PDF", async () => {
    const { manuscriptApply } = show();
    const row = (await screen.findByShadowRole("button", { name: "Abrir Introdução" })).closest("li") as HTMLElement;
    await pickSelect(row, "resumo");
    await waitFor(() => expect(sent(manuscriptApply)).toEqual([{ op: "setPart", id: "s1", part: "resumo" }]));
  });

  it("exports the ABNT PDF and says what it could not take in", async () => {
    const manuscriptPdf = vi.fn(() =>
      Promise.resolve({
        path: "/home/ana/Downloads/Tese do sono.pdf",
        skipped: 1,
        leftOut: 0,
        leftOutKeys: [],
        imagesLeftOut: 2,
        unknownKeys: ["silva2020"],
        sharedKeys: [],
        formatError: null,
        fontFound: false,
        sectionErrors: ["Métodos"],
        equationsAsText: 0,
      }),
    );
    const manuscriptSave = vi.fn(() => Promise.resolve({ path: "/tmp/Tese.md", skipped: 0, leftOut: 0 }));
    show({ manuscriptPdf, manuscriptSave });
    await press("Exportar PDF");
    expect(await screen.findByShadowText("Salvo em /home/ana/Downloads/Tese do sono.pdf")).toBeTruthy();
    expect(manuscriptPdf).toHaveBeenCalledWith("m1", false);
    expect(screen.getByShadowText(/1 seção ficou de fora do arquivo/)).toBeTruthy();
    expect(screen.getByShadowText(/2 imagens ficaram de fora do PDF/)).toBeTruthy();
    expect(screen.getByShadowText(/não estão na sua biblioteca e saíram como estão escritas: silva2020/)).toBeTruthy();
    expect(screen.getByShadowText(/Não consegui usar a fonte regular/)).toBeTruthy();
    expect(screen.getByShadowText(/tiveram um erro e saíram no PDF sem a parte que falhou \(ou vazias\): Métodos/)).toBeTruthy();
    expect(screen.queryByShadowText(/mais de uma referência/)).toBeNull();
    // A Markdown export afterwards drops the PDF's notices.
    await press("Exportar .md");
    expect(await screen.findByShadowText("Salvo em /tmp/Tese.md")).toBeTruthy();
    expect(screen.queryByShadowText(/imagens ficaram de fora/)).toBeNull();
    expect(screen.queryByShadowText(/Não consegui usar a fonte regular/)).toBeNull();
  });

  it("exports the ABNT Word document and says how to fill in its page numbers", async () => {
    const manuscriptDocx = vi.fn(() =>
      Promise.resolve({
        path: "/home/ana/Downloads/Tese do sono.docx",
        skipped: 0,
        leftOut: 0,
        leftOutKeys: [],
        imagesLeftOut: 1,
        unknownKeys: [],
        sharedKeys: [],
        formatError: null,
        fontFound: true,
        sectionErrors: ["Métodos"],
        equationsAsText: 3,
      }),
    );
    show({ manuscriptDocx });
    await press("Exportar DOCX");
    expect(await screen.findByShadowText("Salvo em /home/ana/Downloads/Tese do sono.docx")).toBeTruthy();
    expect(manuscriptDocx).toHaveBeenCalledWith("m1", false);
    expect(screen.getByShadowText(/responda Sim, e o sumário e as listas ganham os números de página/)).toBeTruthy();
    expect(screen.getByShadowText(/1 imagem ficou de fora do DOCX/)).toBeTruthy();
    expect(screen.getByShadowText(/3 fórmulas foram escritas como texto LaTeX no DOCX/)).toBeTruthy();
    expect(screen.getByShadowText(/tiveram um erro e saíram no DOCX sem a parte que falhou \(ou vazias\): Métodos/)).toBeTruthy();
    // None of the PDF's notices.
    expect(screen.queryByShadowText(/ficou de fora do PDF|saíram no PDF|Não consegui usar a fonte regular/)).toBeNull();
  });

  it("shows each section's part but lets none change when read-only, and still makes the PDF", async () => {
    const manuscriptPdf = vi.fn(() =>
      Promise.resolve({ path: "/tmp/Tese.pdf", skipped: 0, leftOut: 0, leftOutKeys: [], imagesLeftOut: 0, unknownKeys: [], sharedKeys: [], formatError: null, fontFound: true, sectionErrors: [], equationsAsText: 0 }),
    );
    const resumo = { ...THESIS, sections: THESIS.sections.map((x) => (x.id === "s2" ? { ...x, part: "resumo" as const } : x)) };
    show({ manuscriptPdf }, true, resumo);
    expect(await screen.findByShadowText("Resumo")).toBeTruthy();
    // Only the part that is not plain text is named.
    expect(screen.queryByShadowText("Texto")).toBeNull();
    expect(document.querySelector("md-outlined-select")).toBeNull();
    await press("Exportar PDF");
    expect(await screen.findByShadowText("Salvo em /tmp/Tese.pdf")).toBeTruthy();
    expect(screen.queryByShadowText(/Não consegui usar a fonte regular/)).toBeNull();
  });

  it("runs one export at a time, so a PDF's notices never sit beside another file", async () => {
    let finish: (v: ThesisSaved) => void = () => {};
    const manuscriptPdf = vi.fn(() => new Promise<ThesisSaved>((resolve) => (finish = resolve)));
    const manuscriptSave = vi.fn(() => Promise.resolve({ path: "/tmp/Tese.md", skipped: 0, leftOut: 0 }));
    show({ manuscriptPdf, manuscriptSave });
    await press("Exportar PDF");
    await waitFor(() => expect(manuscriptPdf).toHaveBeenCalled());
    // While the PDF is being made, the other export waits its turn.
    const md = screen.getByShadowRole("button", { name: "Exportar .md" });
    expect(md.hasAttribute("disabled")).toBe(true);
    fireEvent.click(md);
    expect(manuscriptSave).not.toHaveBeenCalled();
    finish({ path: "/tmp/Tese.pdf", skipped: 0, leftOut: 0, leftOutKeys: [], imagesLeftOut: 1, unknownKeys: [], sharedKeys: [], formatError: null, fontFound: true, sectionErrors: [], equationsAsText: 0 });
    expect(await screen.findByShadowText("Salvo em /tmp/Tese.pdf")).toBeTruthy();
    expect(screen.getByShadowText(/1 imagem ficou de fora do PDF/)).toBeTruthy();
  });

  it("says why the PDF could not be made", async () => {
    const manuscriptPdf = vi.fn(() => Promise.reject({ code: "thesis_refused", params: { detail: "fórmula grande demais" } }));
    show({ manuscriptPdf });
    await press("Exportar PDF");
    expect(await screen.findByShadowText("O PDF não pôde ser montado: fórmula grande demais")).toBeTruthy();
  });

  it("changes nothing when read-only, but still exports and opens", async () => {
    const manuscriptSave = vi.fn(() => Promise.resolve({ path: "/tmp/Tese.md", skipped: 0, leftOut: 0 }));
    const { onOpenNote } = show({ manuscriptSave }, true);
    await press("Abrir Introdução");
    expect(onOpenNote).toHaveBeenCalledWith("n1");
    for (const name of ["Novo capítulo", "Incluir notas", "Meta", "Dados da tese", "Descer Introdução"]) {
      expect(screen.queryByShadowRole("button", { name })).toBeNull();
    }
    await press("Exportar .md");
    expect(await screen.findByShadowText("Salvo em /tmp/Tese.md")).toBeTruthy();
    expect(screen.queryByShadowText(/ficou de fora/)).toBeNull();
  });

  it("invites a first chapter when empty", async () => {
    show({}, false, { title: "", goal: 0, words: 0, sections: [], versions: [], thesis: NO_THESIS });
    expect(await screen.findByShadowText(/Nenhum capítulo ainda/)).toBeTruthy();
    expect(screen.getByShadowText("0 palavras")).toBeTruthy();
    expect(screen.getByShadowText("Nenhuma seção")).toBeTruthy();
  });

  it("keeps a version under the name typed once the changes are stored, and reads the manuscript again", async () => {
    const manuscriptSaveVersion = vi.fn(() => Promise.resolve({ summary, skipped: 1, leftOut: 0 }));
    const { manuscriptRead } = show({ manuscriptSaveVersion });
    expect(await screen.findByShadowText(/Nenhuma versão guardada/)).toBeTruthy();
    await press("Guardar versão");
    const dialog = await findDialog("Guardar versão");
    // The name starts as the date, and can be changed.
    expect((within(dialog).getByShadowLabelText("Nome da versão") as HTMLInputElement).value).toMatch(/^Versão de /);
    type(dialog, "Nome da versão", " Enviada ao orientador\t");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Guardar" }));
    await waitFor(() => expect(manuscriptSaveVersion).toHaveBeenCalledWith("m1", expect.stringMatching(/^[a-z0-9]{12}$/), "Enviada ao orientador"));
    // Read on opening, before saving (to check the chapters the vault
    // holds) and once more after.
    await waitFor(() => expect(manuscriptRead).toHaveBeenCalledTimes(3));
    expect(await screen.findByShadowText(/A versão foi guardada sem 1 seção/)).toBeTruthy();
    await waitFor(() => expect(screen.queryByShadowRole("dialog", { name: "Guardar versão" })).toBeNull());
  });

  it("keeps the version dialog open with the reason when the vault refuses it", async () => {
    const refused = { code: "version_no_room", params: { megabytes: 6 } };
    show({ manuscriptSaveVersion: vi.fn(() => Promise.reject(refused)) });
    await press("Guardar versão");
    const dialog = await findDialog("Guardar versão");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Guardar" }));
    expect(await within(dialog).findByShadowText(/passarem do limite de 6 MB/)).toBeTruthy();
  });

  it("waits for a chapter's typing still on its way before keeping a version", async () => {
    const manuscriptSaveVersion = vi.fn(() => Promise.resolve({ summary, skipped: 0, leftOut: 0 }));
    // An editor closed on chapter "n1" left its last typing saving.
    let land: () => void = () => {};
    const landed = new Promise<void>((resolve) => (land = resolve));
    const saver = { pending: true, flush: () => landed };
    noteSaves.join("n1", saver);
    show({ manuscriptSaveVersion });
    await press("Guardar versão");
    const dialog = await findDialog("Guardar versão");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Guardar" }));
    await new Promise((r) => setTimeout(r, 20));
    expect(manuscriptSaveVersion).not.toHaveBeenCalled();
    saver.pending = false;
    land();
    await waitFor(() => expect(manuscriptSaveVersion).toHaveBeenCalled());
  });

  it("keeps no version or export while a chapter's typing was refused, until its notice is closed", async () => {
    const manuscriptSaveVersion = vi.fn(() => Promise.resolve({ summary, skipped: 0, leftOut: 0 }));
    const manuscriptSave = vi.fn(() => Promise.resolve({ path: "/tmp/Tese.md", skipped: 0, leftOut: 0 }));
    // The chapter's editor is long closed: only the logbook remembers.
    noteSaves.refuse("n1");
    show({ manuscriptSaveVersion, manuscriptSave });
    const notice = await screen.findByShadowText(/digitada em Introdução não foi salva/);
    await press("Exportar .md");
    expect(await screen.findByShadowText(/Uma alteração num capítulo não foi salva/)).toBeTruthy();
    expect(manuscriptSave).not.toHaveBeenCalled();
    await press("Guardar versão");
    const dialog = await findDialog("Guardar versão");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Guardar" }));
    expect(await within(dialog).findByShadowText(/Uma alteração num capítulo não foi salva/)).toBeTruthy();
    expect(manuscriptSaveVersion).not.toHaveBeenCalled();
    // Closing the chapter's notice says it was seen: a version goes now.
    const alert = notice.closest("[role=alert]") as HTMLElement;
    fireEvent.click(within(alert).getByShadowRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByShadowText(/digitada em Introdução/)).toBeNull());
    expect(noteSaves.refused("n1")).toBe(false);
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Guardar" }));
    await waitFor(() => expect(manuscriptSaveVersion).toHaveBeenCalled());
  });

  it("checks the chapters the vault holds at export, not only the ones on screen", async () => {
    const manuscriptDocx = vi.fn(() =>
      Promise.resolve({ path: "/tmp/Tese.docx", skipped: 0, leftOut: 0, leftOutKeys: [], imagesLeftOut: 0, unknownKeys: [], sharedKeys: [], formatError: null, fontFound: true, sectionErrors: [], equationsAsText: 0 }),
    );
    // Another device added chapter n9, whose typing here was refused; the
    // view on screen was drawn before, without it.
    const later = { ...THESIS, sections: [...THESIS.sections, { ...THESIS.sections[0], id: "s9", note: "n9", title: "Novo" }] };
    const manuscriptRead = vi.fn().mockResolvedValueOnce(THESIS).mockResolvedValue(later);
    noteSaves.refuse("n9");
    show({ manuscriptDocx, manuscriptRead });
    await press("Exportar DOCX");
    expect(await screen.findByShadowText(/Uma alteração num capítulo não foi salva/)).toBeTruthy();
    expect(manuscriptDocx).not.toHaveBeenCalled();
  });

  it("keeps no version while a change on screen is refused", async () => {
    const manuscriptSaveVersion = vi.fn(() => Promise.resolve({ summary, skipped: 0, leftOut: 0 }));
    show({ manuscriptSaveVersion, manuscriptApply: vi.fn(() => Promise.reject(new Error("refused"))) });
    await press("Tirar Métodos do manuscrito (a nota continua)");
    await press("Guardar versão");
    const dialog = await findDialog("Guardar versão");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Guardar" }));
    expect(await within(dialog).findByShadowText(/Feche o aviso para voltar ao manuscrito salvo/)).toBeTruthy();
    expect(manuscriptSaveVersion).not.toHaveBeenCalled();
  });

  it("allows no new version at the limit", async () => {
    const versions = Array.from({ length: 50 }, (_, i) => ({ id: `v${i}`, name: `V${i}`, at: i, words: 1 }));
    show({}, false, { ...THESIS, versions });
    expect(await screen.findByShadowText("50 de 50")).toBeTruthy();
    expect((screen.getByShadowRole("button", { name: "Guardar versão" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("lists the versions, renames one, and deletes one only after a confirmation", async () => {
    const { manuscriptApply } = show({}, false, KEPT);
    expect(await screen.findByShadowText("Depois da banca")).toBeTruthy();
    expect(screen.getByShadowText("2 de 50")).toBeTruthy();
    await press("Renomear Enviada ao orientador");
    const rename = await findDialog("Renomear versão");
    expect((within(rename).getByShadowLabelText("Nome da versão") as HTMLInputElement).value).toBe("Enviada ao orientador");
    type(rename, "Nome da versão", "Primeira entrega");
    fireEvent.click(within(rename).getByShadowRole("button", { name: "Salvar" }));
    expect(await screen.findByShadowText("Primeira entrega")).toBeTruthy();
    await press("Apagar Depois da banca");
    const confirm = await findDialog("Apagar versão?");
    expect(within(confirm).getByShadowText(/será apagada de vez/)).toBeTruthy();
    fireEvent.click(within(confirm).getByShadowRole("button", { name: "Apagar" }));
    await waitFor(() => expect(screen.queryByShadowText("Depois da banca")).toBeNull());
    await waitFor(() =>
      expect(sent(manuscriptApply)).toEqual([
        { op: "renameVersion", id: "v1", name: "Primeira entrega" },
        { op: "removeVersion", id: "v2" },
      ]),
    );
  });

  it("exports a version's own text", async () => {
    const manuscriptSave = vi.fn(() => Promise.resolve({ path: "/tmp/Tese - Depois da banca.md", skipped: 0, leftOut: 0 }));
    show({ manuscriptSave }, false, KEPT);
    await press("Exportar Depois da banca como .md");
    expect(await screen.findByShadowText("Salvo em /tmp/Tese - Depois da banca.md")).toBeTruthy();
    expect(manuscriptSave).toHaveBeenCalledWith("m1", "v2");
  });

  it("compares a version with the text now, marking words and folding unchanged paragraphs", async () => {
    const manuscriptCompare = vi.fn(() =>
      Promise.resolve<Comparison>({
        paragraphs: [
          { kind: "same", text: "Um." },
          { kind: "same", text: "Dois." },
          { kind: "same", text: "Três." },
          {
            kind: "changed",
            pieces: [
              { change: "same", text: "O sono " },
              { change: "removed", text: "curto" },
              { change: "added", text: "fragmentado" },
              { change: "same", text: " piora a memória." },
            ],
          },
          { kind: "added", text: "Parágrafo novo da revisão." },
        ],
        addedWords: 4,
        removedWords: 1,
      }),
    );
    show({ manuscriptCompare }, false, KEPT);
    await press("Comparar Enviada ao orientador com o texto de agora");
    const dialog = await findDialog("Comparar versões");
    expect(await within(dialog).findByShadowText("+4 palavras · −1 palavras")).toBeTruthy();
    expect(manuscriptCompare).toHaveBeenCalledWith("m1", "v1", null, true);
    expect(within(dialog).getByShadowText("curto").tagName).toBe("DEL");
    expect(within(dialog).getByShadowText("fragmentado").tagName).toBe("INS");
    expect(within(dialog).getByShadowText("Parágrafo novo da revisão.").tagName).toBe("INS");
    // Three unchanged paragraphs fold into one line that opens them.
    expect(within(dialog).queryByShadowText("Dois.")).toBeNull();
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "3 parágrafos sem mudança" }));
    expect(within(dialog).getByShadowText("Dois.")).toBeTruthy();
  });

  it("shows why a comparison failed", async () => {
    show({ manuscriptCompare: vi.fn(() => Promise.reject(new Error("disk busy"))) }, false, KEPT);
    await press("Comparar");
    const dialog = await findDialog("Comparar versões");
    expect(await within(dialog).findByShadowText(/disk busy/)).toBeTruthy();
  });

  it("compares and exports versions when read-only, but keeps, renames and deletes none", async () => {
    show({}, true, KEPT);
    expect(await screen.findByShadowText("Depois da banca")).toBeTruthy();
    for (const name of ["Guardar versão", "Renomear Depois da banca", "Apagar Depois da banca"]) {
      expect(screen.queryByShadowRole("button", { name })).toBeNull();
    }
    expect(screen.getByShadowRole("button", { name: "Comparar Depois da banca com o texto de agora" })).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Exportar Depois da banca como .md" })).toBeTruthy();
  });
});

/** The thesis with its introduction sensitive, read with the drawer open. */
const GUARDED: ManuscriptView = {
  ...THESIS,
  sections: THESIS.sections.map((s) => (s.id === "s1" ? { ...s, guarded: true } : s)),
};

/** Shows manuscript "m1" with the drawer `open`; `drawer` changes it later. */
function showDrawer(open: boolean, extra: Partial<Api> = {}) {
  const manuscriptRead = vi.fn((_id: string, _shut?: boolean) => Promise.resolve(GUARDED));
  const api = fakeApi({ manuscriptRead, notes: vi.fn(() => Promise.resolve(NOTES)), ...extra });
  const ui = (now: boolean) => (
    <ApiContext.Provider value={api}>
      <SensitiveOpenContext.Provider value={now}>
        <ManuscriptEditor noteId="m1" onSummary={vi.fn()} readOnly={false} onOpenNote={vi.fn()} />
      </SensitiveOpenContext.Provider>
    </ApiContext.Provider>
  );
  const { rerender } = render(ui(open));
  return { manuscriptRead, drawer: (now: boolean) => rerender(ui(now)) };
}

describe("manuscript with a sensitive chapter", () => {
  it("holds the chapter back the moment the drawer closes, and reads it again", async () => {
    const { manuscriptRead, drawer } = showDrawer(true);
    expect(await screen.findByShadowText(/200 palavras · meta de 400/)).toBeTruthy();
    expect(manuscriptRead).toHaveBeenLastCalledWith("m1", false);
    drawer(false);
    // At once, before the vault answers again: no words, a lock, on every
    // chapter, since a mark made while it was open would not be in the view.
    expect(screen.queryByShadowText(/200 palavras/)).toBeNull();
    expect(screen.queryByShadowText("50 palavras")).toBeNull();
    expect(screen.getAllByShadowText(/^Sensível: abra a gaveta/)).toHaveLength(2);
    expect(screen.getByShadowRole("button", { name: "Abrir Introdução" })).toBeTruthy();
    await waitFor(() => expect(manuscriptRead).toHaveBeenLastCalledWith("m1", true));
    // The vault's closed answer: the other chapter comes back as it was.
    expect(await screen.findByShadowText("50 palavras")).toBeTruthy();
    expect(screen.getAllByShadowText(/^Sensível: abra a gaveta/)).toHaveLength(1);
  });

  it("holds every chapter of a view read open until the closed read lands", async () => {
    // Read open before "Objetivos" was marked: the mark is not in the view,
    // and the closed read is slow to come.
    let answer: (v: ManuscriptView) => void = () => {};
    const manuscriptRead = vi.fn((_id: string, shut?: boolean) =>
      shut ? new Promise<ManuscriptView>((done) => (answer = done)) : Promise.resolve(THESIS),
    );
    const { drawer } = showDrawer(true, { manuscriptRead });
    expect(await screen.findByShadowText("50 palavras")).toBeTruthy();
    drawer(false);
    expect(screen.queryByShadowText("50 palavras")).toBeNull();
    expect(screen.queryByShadowText(/200 palavras/)).toBeNull();
    // The vault's own answer: "Objetivos" held, "Introdução" not sensitive.
    const marked: ManuscriptView = {
      ...THESIS,
      words: 200,
      sections: THESIS.sections.map((x) => (x.id === "s2" ? { ...x, words: 0, state: "held", guarded: true } : x)),
    };
    await waitFor(() => expect(manuscriptRead).toHaveBeenLastCalledWith("m1", true));
    act(() => answer(marked));
    expect(await screen.findByShadowText(/200 palavras · meta de 400/)).toBeTruthy();
    expect(screen.queryByShadowText("50 palavras")).toBeNull();
  });

  it("puts the sensitive chapters in the file only when asked", async () => {
    const manuscriptSave = vi
      .fn()
      .mockResolvedValueOnce({ path: "/home/ana/Downloads/Tese do sono.md", skipped: 0, leftOut: 1 })
      .mockResolvedValueOnce({ path: "/home/ana/Downloads/Tese do sono (2).md", skipped: 0, leftOut: 0 });
    showDrawer(true, { manuscriptSave });
    await press("Exportar .md");
    expect(await screen.findByShadowText(/1 seção ou referência de nota sensível ficou de fora do arquivo\./)).toBeTruthy();
    expect(manuscriptSave).toHaveBeenLastCalledWith("m1", undefined, false);
    const include = screen.getByShadowRole("button", { name: "Incluir mesmo assim" });
    await waitFor(() => expect(include.hasAttribute("disabled")).toBe(false));
    fireEvent.click(include);
    await waitFor(() => expect(manuscriptSave).toHaveBeenLastCalledWith("m1", undefined, true));
    expect(await screen.findByShadowText("Salvo em /home/ana/Downloads/Tese do sono (2).md")).toBeTruthy();
    expect(screen.queryByShadowText(/ficou de fora do arquivo/)).toBeNull();
  });

  it("counts a sensitive work of the reference list with the chapters the PDF left out", async () => {
    const thesis = (leftOut: number, leftOutKeys: string[]): ThesisSaved => ({
      path: "/home/ana/Downloads/Tese do sono.pdf",
      skipped: 0,
      leftOut,
      leftOutKeys,
      imagesLeftOut: 0,
      unknownKeys: [],
      sharedKeys: [],
      formatError: null,
      fontFound: true,
      sectionErrors: [],
      equationsAsText: 0,
    });
    const manuscriptPdf = vi.fn().mockResolvedValueOnce(thesis(1, ["lima2023"])).mockResolvedValueOnce(thesis(0, []));
    showDrawer(true, { manuscriptPdf });
    await press("Exportar PDF");
    expect(await screen.findByShadowText(/2 seções ou referências de notas sensíveis ficaram de fora do arquivo\./)).toBeTruthy();
    const include = screen.getByShadowRole("button", { name: "Incluir mesmo assim" });
    await waitFor(() => expect(include.hasAttribute("disabled")).toBe(false));
    fireEvent.click(include);
    await waitFor(() => expect(manuscriptPdf).toHaveBeenLastCalledWith("m1", true));
  });

  it("says why a version waits for the drawer", async () => {
    const manuscriptSaveVersion = vi.fn(() => Promise.reject({ code: "sensitive_locked", message: "" }));
    showDrawer(false, { manuscriptSaveVersion });
    await press("Guardar versão");
    const dialog = await findDialog("Guardar versão");
    type(dialog, "Nome da versão", "Antes da banca");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Guardar" }));
    expect(await within(dialog).findByShadowText(/Um capítulo é sensível: abra a gaveta para guardar a versão/)).toBeTruthy();
  });

  it("says a version waits for the drawer while one of its chapters is sensitive", async () => {
    const locked = () => Promise.reject({ code: "sensitive_locked", message: "" });
    const manuscriptCompare = vi.fn(locked);
    const manuscriptSave = vi.fn(locked);
    const manuscriptRead = vi.fn(() => Promise.resolve({ ...GUARDED, versions: KEPT.versions }));
    showDrawer(false, { manuscriptCompare, manuscriptSave, manuscriptRead });
    await press("Exportar Enviada ao orientador como .md");
    expect(await screen.findByShadowText(/^Um capítulo deste manuscrito é sensível/)).toBeTruthy();
    expect(manuscriptSave).toHaveBeenLastCalledWith("m1", "v1");
    await press("Comparar Enviada ao orientador com o texto de agora");
    const dialog = await findDialog("Comparar versões");
    expect(await within(dialog).findByShadowText(/^Um capítulo deste manuscrito é sensível/)).toBeTruthy();
  });

  it("compares again without the sensitive chapters the moment the drawer closes", async () => {
    const changed = (text: string): Comparison => ({ paragraphs: [{ kind: "added", text }], addedWords: 1, removedWords: 0 });
    const manuscriptCompare = vi.fn((_id: string, _b: string | null, _a: string | null, shut?: boolean) =>
      Promise.resolve(changed(shut ? "Só o público." : "Paciente de 54 anos.")),
    );
    const manuscriptRead = vi.fn(() => Promise.resolve({ ...GUARDED, versions: KEPT.versions }));
    const { drawer } = showDrawer(true, { manuscriptCompare, manuscriptRead });
    await press("Comparar Enviada ao orientador com o texto de agora");
    const dialog = await findDialog("Comparar versões");
    expect(await within(dialog).findByShadowText("Paciente de 54 anos.")).toBeTruthy();
    drawer(false);
    // Gone in the render the drawer closes in, then asked again as closed.
    expect(within(dialog).queryByShadowText("Paciente de 54 anos.")).toBeNull();
    expect(await within(dialog).findByShadowText("Só o público.")).toBeTruthy();
    expect(manuscriptCompare).toHaveBeenLastCalledWith("m1", "v1", null, true);
  });
});
