import { describe, expect, it } from "vitest";
import { placeBlock } from "./insert";

/** The note once the draft is in. */
function put(doc: string, cursor: number, text: string): string {
  const { from, insert } = placeBlock(doc, cursor, text);
  return doc.slice(0, from) + insert + doc.slice(from);
}

describe("placeBlock", () => {
  it("puts the draft after the cursor's line, a blank line on each side", () => {
    const doc = "# Título\nPrimeira linha.\nSegunda linha.";
    expect(put(doc, doc.indexOf("Primeira") + 3, "- Ponto")).toBe(
      "# Título\nPrimeira linha.\n\n- Ponto\n\nSegunda linha.",
    );
  });

  it("does not stack blank lines that are already there", () => {
    expect(put("Um.\n\nDois.", 1, "Meio.")).toBe("Um.\n\nMeio.\n\nDois.");
    expect(put("", 0, "  Só isto.  ")).toBe("Só isto.\n");
    expect(put("Fim.", 4, "Mais.")).toBe("Fim.\n\nMais.\n");
  });

  it("never lands inside a code block", () => {
    const doc = "Antes.\n```python\nprint(1)\n```\nDepois.";
    const inside = doc.indexOf("print");
    expect(put(doc, inside, "Texto.")).toBe("Antes.\n```python\nprint(1)\n```\n\nTexto.\n\nDepois.");
    // On the line that opens the block too.
    expect(put(doc, doc.indexOf("```"), "Texto.")).toBe(
      "Antes.\n```python\nprint(1)\n```\n\nTexto.\n\nDepois.",
    );
  });

  it("never lands inside a formula block, nor in one left open", () => {
    const doc = "$$\nx^2\n$$\nFim.";
    expect(put(doc, 3, "Nota.")).toBe("$$\nx^2\n$$\n\nNota.\n\nFim.");
    const open = "Antes.\n~~~~\ncódigo\n~~~\nainda código";
    expect(put(open, open.indexOf("código"), "Nota.")).toBe(`${open}\n\nNota.\n`);
  });

  it("a block that ends before the cursor changes nothing", () => {
    const doc = "```\na\n```\nTexto aqui.\nOutro.";
    expect(put(doc, doc.indexOf("Texto"), "Novo.")).toBe("```\na\n```\nTexto aqui.\n\nNovo.\n\nOutro.");
  });

  it("three backticks with a backtick after them are inline code, not a block", () => {
    const doc = "```npm i``` instala.\nOutra linha.";
    expect(put(doc, 2, "Nota.")).toBe("```npm i``` instala.\n\nNota.\n\nOutra linha.");
  });

  it("a $$$ block closes at a line that starts with $$$, id and all", () => {
    const doc = "$$$\nx^2\n$$$ {#eq1}\nFim.";
    expect(put(doc, doc.indexOf("x^2"), "Nota.")).toBe("$$$\nx^2\n$$$ {#eq1}\n\nNota.\n\nFim.");
  });

  it("a block opened in a quote ends with the quote", () => {
    const doc = "> ```\n> código\nDepois.\nMais.";
    expect(put(doc, 2, "Nota.")).toBe("> ```\n> código\n\nNota.\n\nDepois.\nMais.");
  });

  it("a block opened after a list item's mark ends with the item", () => {
    const doc = "- ```\n  código\nFora.\nMais.";
    expect(put(doc, 2, "Nota.")).toBe("- ```\n  código\n\nNota.\n\nFora.\nMais.");
  });

  it("does not split a table, a quote or a list item's lines", () => {
    const table = "| a | b |\n|---|---|\n| 1 | 2 |\nDepois.";
    expect(put(table, 2, "Nota.")).toBe("| a | b |\n|---|---|\n| 1 | 2 |\n\nNota.\n\nDepois.");
    const quote = "> um\n> dois\nDepois.";
    expect(put(quote, 3, "Nota.")).toBe("> um\n> dois\n\nNota.\n\nDepois.");
    const item = "- item\n  continua\n- outro";
    expect(put(item, 3, "Nota.")).toBe("- item\n  continua\n\nNota.\n\n- outro");
    const call = ".box {Título}\n    corpo\nDepois.";
    expect(put(call, 1, "Nota.")).toBe(".box {Título}\n    corpo\n\nNota.\n\nDepois.");
  });

  it("reads lines that end in \\r\\n the same way", () => {
    const doc = "```\r\ncódigo\r\n```\r\nDepois.";
    expect(put(doc, doc.indexOf("código"), "Nota.")).toBe("```\r\ncódigo\r\n```\r\n\nNota.\n\nDepois.");
  });
});
