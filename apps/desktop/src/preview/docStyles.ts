// Styles for the engine's HTML inside the preview's shadow root. The
// engine emits semantic classes (qd-box, qd-row…) and leaves the look to us.
export const DOC_CSS = `
:host { display: block; color: var(--qn-ink); font-family: var(--qn-serif, var(--qn-sans)); }
.qd-doc { max-width: 720px; margin: 0 auto; padding: 24px 32px 30vh; line-height: 1.65; font-size: 16px; }
.qd-doc.qd-doctype-paged { background: var(--qn-page); box-shadow: 0 1px 0 var(--qn-rule), 0 12px 40px rgba(0,0,0,.06); margin: 24px auto; padding: 56px 64px; min-height: 900px; }
.qd-doc.qd-doctype-slides > h1, .qd-doc.qd-doctype-slides > h2 { border-top: 1px dashed var(--qn-rule); padding-top: 32px; margin-top: 48px; }
.qd-layout-latex { font-family: "Latin Modern Roman", "CMU Serif", Georgia, serif; text-align: justify; hyphens: auto; }
h1, h2, h3, h4, h5, h6 { font-family: var(--qn-sans); line-height: 1.25; margin: 1.6em 0 .5em; letter-spacing: -.01em; }
/* The page's first line starts at its top margin, level with the text beside it. */
.qd-doc > :first-child, .qd-doc > :first-child > :first-child { margin-top: 0; }
h1 { font-size: 1.9em; } h2 { font-size: 1.45em; } h3 { font-size: 1.2em; }
.qd-number { color: var(--qn-muted); margin-right: .4em; font-variant-numeric: tabular-nums; }
p { margin: .7em 0; }
a { color: var(--qn-accent); }
/* A link to another note: its title, underlined with dots; one you don't have, in italics and not clickable. */
a.qn-note-link { cursor: pointer; text-decoration: underline dotted; text-underline-offset: 3px; }
a.qn-note-link-missing { color: var(--qn-muted); font-style: italic; cursor: default; }
code, kbd, pre { font-family: var(--qn-mono); font-size: .9em; }
code { background: var(--qn-code-bg); border-radius: 4px; padding: .1em .35em; }
pre.qd-code { background: var(--qn-code-bg); border-radius: 8px; padding: 14px 16px; overflow: auto; }
pre.qd-code code { background: none; padding: 0; }
kbd { border: 1px solid var(--qn-rule); border-bottom-width: 2px; border-radius: 4px; padding: 0 .4em; background: var(--qn-paper); }
mark.qd-highlight { background: var(--qn-mark); color: inherit; padding: 0 .15em; border-radius: 2px; }
blockquote { border-left: 3px solid var(--qn-accent); margin: 1em 0; padding: .1em 0 .1em 1em; color: var(--qn-muted); }
img { max-width: 100%; border-radius: 6px; }
hr { border: none; border-top: 1px solid var(--qn-rule); margin: 2em 0; }
table.qd-table { border-collapse: collapse; margin: 1em 0; width: 100%; font-family: var(--qn-sans); font-size: .95em; }
table.qd-table th, table.qd-table td { border-bottom: 1px solid var(--qn-rule); padding: 6px 10px; text-align: left; }
table.qd-table th { font-weight: 650; }
li.qd-task { list-style: none; margin-left: -1.2em; }
/* Drawn here: the browser's own box, disabled in the page, is almost invisible. */
li.qd-task input { appearance: none; -webkit-appearance: none; box-sizing: border-box; width: 1em; height: 1em; margin: 0 .5em 0 0; vertical-align: -.12em; border: 1.5px solid var(--qn-muted); border-radius: 3px; background: transparent; }
li.qd-task input:checked { border-color: var(--qn-accent); background: var(--qn-accent); }
li.qd-task input:checked::after { content: ""; display: block; width: .22em; height: .5em; margin: .04em auto 0; border: solid var(--qn-page); border-width: 0 2px 2px 0; transform: rotate(45deg); }
.qd-box { border: 1px solid var(--qn-rule); border-left: 4px solid var(--qn-muted); border-radius: 8px; margin: 1.2em 0; overflow: hidden; font-family: var(--qn-sans); }
.qd-box-title { font-weight: 650; padding: 8px 14px; background: var(--qn-code-bg); }
.qd-box-body { padding: 4px 14px; }
.qd-box-tip { border-left-color: #2f9e6e; } .qd-box-warning { border-left-color: #d99a1e; } .qd-box-error { border-left-color: #d4502f; } .qd-box-note, .qd-box-callout { border-left-color: #4a6fd4; }
.qd-row { display: flex; flex-wrap: wrap; }
.qd-row > * { flex: 1 1 0; margin: 0; }
.qd-column { display: flex; flex-direction: column; }
.qd-grid { display: grid; gap: 1em; }
.qd-grid > * { margin: 0; }
.qd-center { text-align: center; }
.qd-container { border-radius: 8px; margin: 1em 0; }
details.qd-collapse { border: 1px solid var(--qn-rule); border-radius: 8px; padding: 6px 14px; margin: 1em 0; }
summary.qd-collapse-title { cursor: pointer; font-weight: 600; font-family: var(--qn-sans); }
figure.qd-figure { margin: 1.5em 0; text-align: center; }
figcaption { font-size: .9em; color: var(--qn-muted); margin-top: .4em; }
.qd-caption-label { font-weight: 600; margin-right: .3em; }
.qd-math-block { display: flex; align-items: center; justify-content: center; position: relative; margin: 1.2em 0; overflow-x: auto; }
.qd-eq-number { position: absolute; right: 0; color: var(--qn-muted); }
nav.qd-toc { border: 1px solid var(--qn-rule); border-radius: 8px; padding: 10px 18px; margin: 1.5em 0; font-family: var(--qn-sans); }
.qd-toc-title { font-weight: 650; margin-bottom: 6px; }
nav.qd-toc ol { list-style: none; padding-left: 1em; margin: 0; }
nav.qd-toc a { color: inherit; text-decoration: none; }
.qd-speakernote { border: 1px dashed var(--qn-rule); border-radius: 6px; padding: 6px 12px; color: var(--qn-muted); font-size: .9em; }
.qd-speakernote::before { content: "Nota do apresentador"; display: block; font-size: .75em; text-transform: uppercase; letter-spacing: .06em; }
.qd-pagebreak { border-top: 2px dashed var(--qn-rule); margin: 2em 0; }
.qd-error { color: #d4502f; font-family: var(--qn-mono); font-size: .85em; background: rgba(212,80,47,.08); border-radius: 4px; padding: 0 .3em; }
[data-src] { scroll-margin-top: 80px; }
[data-src].qn-flash { animation: qn-flash 1s ease-out; }
@keyframes qn-flash { from { background: var(--qn-selection); } to { background: transparent; } }
`;
