// Checks the manuscript as a person uses it: the outline shows each
// chapter with its level, words and goal, and the words of the whole
// against its goal; sections move, change level and get a goal; a section
// whose note is in the trash is flagged and does not open; notes come in
// from the picker in the order ticked; a new chapter is written after the
// last section once the changes are stored, and none while one is
// refused; the export says where the file
// went and what it left out; a read-only manuscript changes nothing.
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { ManuscriptEditor } from "./ManuscriptEditor";
import { fakeApi } from "../test/app";
import { findDialog } from "../test/dialog";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { ManuscriptOp, ManuscriptView, NoteSummary } from "../lib/types";

/** A thesis of three sections: a chapter with a goal, a section under it,
 * and a chapter whose note is in the trash. */
const THESIS: ManuscriptView = {
  title: "Tese do sono",
  goal: 1000,
  words: 250,
  sections: [
    { id: "s1", note: "n1", depth: 1, goal: 400, title: "Introdução", words: 200, state: "ready" },
    { id: "s2", note: "n2", depth: 2, goal: 0, title: "Objetivos", words: 50, state: "ready" },
    { id: "s3", note: "n3", depth: 1, goal: 0, title: "Métodos", words: 90, state: "trashed" },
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
    const manuscriptSave = vi.fn(() => Promise.resolve({ path: "/home/ana/Downloads/Tese do sono.md", skipped: 1 }));
    show({ manuscriptSave });
    await press("Exportar .md");
    expect(await screen.findByShadowText("Salvo em /home/ana/Downloads/Tese do sono.md")).toBeTruthy();
    expect(screen.getByShadowText(/1 seção ficou de fora do arquivo/)).toBeTruthy();
    expect(manuscriptSave).toHaveBeenCalledWith("m1");
  });

  it("changes nothing when read-only, but still exports and opens", async () => {
    const manuscriptSave = vi.fn(() => Promise.resolve({ path: "/tmp/Tese.md", skipped: 0 }));
    const { onOpenNote } = show({ manuscriptSave }, true);
    await press("Abrir Introdução");
    expect(onOpenNote).toHaveBeenCalledWith("n1");
    for (const name of ["Novo capítulo", "Incluir notas", "Meta", "Descer Introdução"]) {
      expect(screen.queryByShadowRole("button", { name })).toBeNull();
    }
    await press("Exportar .md");
    expect(await screen.findByShadowText("Salvo em /tmp/Tese.md")).toBeTruthy();
    expect(screen.queryByShadowText(/ficou de fora/)).toBeNull();
  });

  it("invites a first chapter when empty", async () => {
    show({}, false, { title: "", goal: 0, words: 0, sections: [] });
    expect(await screen.findByShadowText(/Nenhum capítulo ainda/)).toBeTruthy();
    expect(screen.getByShadowText("0 palavras")).toBeTruthy();
    expect(screen.getByShadowText("Nenhuma seção")).toBeTruthy();
  });
});
