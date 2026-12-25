import { describe, expect, it } from "vitest";
import { DOC_CSS } from "../preview/docStyles";
import { SITE_CSP, buildSite, cleanBody, escapeHtml } from "./build";

const labels = { lang: "pt-BR", index: "Páginas <do site>", home: "Início" };

describe("cleanBody", () => {
  const pages = new Set(["pagina-c.html"]);

  it("drops scripts, styles, handlers, data attributes and forms", () => {
    const out = cleanBody(
      `<p style="color:red" data-src="1-2" onclick="x()">oi</p><script>alert(1)</script>` +
        `<form action="https://x"><input name="a"></form><iframe src="https://x"></iframe>`,
      pages,
    );
    expect(out).toBe("<p>oi</p>");
  });

  it("writes math as MathML, with no script or font", () => {
    const out = cleanBody(`<span class="qd-math" data-tex="x^2"></span>`, pages);
    expect(out).toContain("<math");
    expect(out).toContain("<msup>");
    expect(out).not.toContain("data-tex");
    // The source of the formula is not shown as loose text.
    expect(out.replace(/<[^>]+>/g, "")).not.toContain("x^2");
  });

  it("never loads a picture: it is replaced by its description", () => {
    const out = cleanBody(`<p><img src="https://example.com/a.png" alt="Gráfico"><img src="b.png"></p>`, pages);
    expect(out).toBe("<p>[Gráfico]</p>");
  });

  it("keeps a task's tick as text", () => {
    const out = cleanBody(
      `<ul><li class="qd-task"><input type="checkbox" checked disabled>feito</li><li class="qd-task"><input type="checkbox">não</li></ul>`,
      pages,
    );
    expect(out).toContain("☑ feito");
    expect(out).toContain("☐ não");
    expect(out).not.toContain("<input");
  });

  it("keeps links to the site's pages, anchors and the web; unwraps the rest", () => {
    const out = cleanBody(
      `<a href="pagina-c.html">C</a> <a href="#sec">S</a> <a href="https://e.org" target="_blank">W</a> ` +
        `<a href="mailto:a@b.c">M</a> <a href="segredo.html">X</a> <a href="javascript:alert(1)">J</a> ` +
        `<a href="file:///etc/passwd">F</a> <a data-note="abc">N</a>`,
      pages,
    );
    expect(out).toContain('<a href="pagina-c.html">C</a>');
    expect(out).toContain('<a href="#sec">S</a>');
    expect(out).toContain('<a href="https://e.org" rel="noopener noreferrer">W</a>');
    expect(out).toContain('<a href="mailto:a@b.c">M</a>');
    for (const gone of ["segredo.html", "javascript:", "file:", "data-note", "target"]) {
      expect(out).not.toContain(gone);
    }
    expect(out).toContain(" X ");
    expect(out).toContain(" J ");
  });
});

describe("buildSite", () => {
  const files = buildSite(
    [
      { file: "pagina-a.html", title: "A <b>", html: `<article class="qd-doc"><p>a</p></article>`, css: ".qd-x{color:red}\n.y{background:url(https://x)}" },
      { file: "pagina-c.html", title: "C", html: "<p>c</p>", css: "" },
    ],
    labels,
  );
  const byName = new Map(files.map((f) => [f.name, f.text]));

  it("makes the list of pages, the shared styles and each page", () => {
    expect(files.map((f) => f.name)).toEqual(["index.html", "estilo.css", "pagina-a.html", "pagina-a.css", "pagina-c.html", "icone.svg"]);
    const index = byName.get("index.html")!;
    expect(index).toContain('<a href="pagina-a.html">A &lt;b&gt;</a>');
    expect(index).toContain("<title>Páginas &lt;do site&gt;</title>");
  });

  it("puts the content policy on every page and no script anywhere", () => {
    for (const f of files) {
      expect(f.text.toLowerCase()).not.toContain("<script");
      if (f.name.endsWith(".html")) {
        expect(f.text).toContain(`<meta http-equiv="Content-Security-Policy" content="${SITE_CSP}">`);
        expect(f.text).toContain('<a href="index.html">Início</a>');
        expect(f.text).toContain('<link rel="icon" type="image/svg+xml" href="icone.svg">');
      }
    }
    expect(SITE_CSP).toContain("default-src 'none'");
    expect(SITE_CSP).toContain("form-action 'none'");
  });

  it("keeps the engine's styles but nothing that loads from elsewhere", () => {
    const css = byName.get("pagina-a.css")!;
    expect(css).toContain(".qd-x{color:red}");
    expect(css).not.toContain("url(");
    expect(byName.get("pagina-a.html")).toContain('href="pagina-a.css"');
    // A page with no styles of its own links to none.
    expect(byName.get("pagina-c.html")).not.toContain("pagina-c.css");
    for (const f of files) expect(f.text).not.toMatch(/url\s*\(|@import/i);
  });

  it("puts the narrow-screen margins after the note styles, so they win", () => {
    const css = byName.get("estilo.css")!;
    expect(css.indexOf("@media (max-width: 600px)")).toBeGreaterThan(css.indexOf(DOC_CSS) + DOC_CSS.length - 1);
  });
});

describe("escapeHtml", () => {
  it("escapes the five characters", () => {
    expect(escapeHtml(`<a href="x" title='y'>&</a>`)).toBe("&lt;a href=&quot;x&quot; title=&#39;y&#39;&gt;&amp;&lt;/a&gt;");
  });
});
