// The data files the PDF reader's pdf.js reads while drawing a page (phase
// 16, deliverable 1): the CMaps for East Asian text, the standard fonts a
// PDF may name without carrying them, the ICC color profiles and the
// WebAssembly image decoders. They are served from the app itself under
// pdfjs/, so the reader never fetches anything from the network (the
// window's CSP would refuse it anyway).
//
// Left out on purpose:
// - the Liberation fonts (GPL-2.0 with a font exception): a PDF that names
//   Helvetica or Arial without carrying it is drawn with the window's
//   generic sans-serif font (Foxit has no sans); Times, Courier, Symbol and
//   Dingbats still come from the Foxit fonts kept here;
// - QuickJS (the engine pdf.js runs a PDF's scripts with): the reader never
//   runs a PDF's scripts, and the copy it reads has none left.
//
// Analogy: the reader's toolbox, packed in the app's own suitcase, with
// two tools left at home because the trip never needs them.
import { createReadStream, readdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";

/** Where the files are served from, inside the app. */
const BASE = "pdfjs";

/** The folders of pdfjs-dist that are taken, each with the files it keeps. */
const FOLDERS = {
  cmaps: () => true,
  iccs: () => true,
  standard_fonts: (name) => !/liberation/i.test(name),
  wasm: (name) => !/quickjs/i.test(name),
};

/** Every file served, as its path under pdfjs/ mapped to its path on disk. */
function served() {
  const root = dirname(createRequire(import.meta.url).resolve("pdfjs-dist/package.json"));
  const files = new Map();
  for (const [folder, keep] of Object.entries(FOLDERS)) {
    for (const name of readdirSync(join(root, folder))) {
      if (keep(name)) files.set(`${folder}/${name}`, join(root, folder, name));
    }
  }
  return files;
}

/** Content types for what the dev server sends. */
const TYPES = { wasm: "application/wasm", js: "text/javascript" };

/** A Vite plugin that serves the files in dev and writes them into the build. */
export function pdfAssets() {
  let files;
  const list = () => (files ??= served());
  return {
    name: "qn-pdf-assets",
    configureServer(server) {
      // Only the names listed above are served: a request for anything else
      // (another path, "..") goes on to Vite and finds nothing.
      server.middlewares.use(`/${BASE}/`, (req, res, next) => {
        const path = decodeURIComponent((req.url ?? "").split("?")[0].replace(/^\//, ""));
        const file = list().get(path);
        if (!file) return next();
        const ext = path.split(".").pop() ?? "";
        res.setHeader("Content-Type", TYPES[ext] ?? "application/octet-stream");
        createReadStream(file).pipe(res);
      });
    },
    generateBundle() {
      for (const [path, file] of list()) {
        this.emitFile({ type: "asset", fileName: `${BASE}/${path}`, source: readFileSync(file) });
      }
    },
  };
}
