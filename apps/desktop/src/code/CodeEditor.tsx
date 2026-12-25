// The code note's editor (phase 11): a name, a language picked from the
// list, and the code in a CodeMirror editor with line numbers and the
// language's colors. The code is saved keystroke by keystroke as a text
// note's is (same queue, same merge of other devices' changes); the name
// and the language are saved as keyed changes in order. Nothing here ever
// runs the code: the note keeps and colors it, and copying is the way out.
// A note whose language is Mermaid also shows its diagram beside the text,
// drawn on this device (`MermaidPreview`).
//
// Analogy: a recipe card in a binder. The tab on top says the dish and the
// cuisine; the card holds the recipe as written. The binder keeps and
// labels recipes, it never cooks them.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Compartment, EditorState } from "@codemirror/state";
import { EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, indentOnInput, indentUnit } from "@codemirror/language";
import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import { Alert, Button, Select, Snackbar } from "../ui";
import { KeyedNotices } from "../components/KeyedNotices";
import { NoteLoading } from "../components/NoteLoading";
import { ReloadNotice } from "../components/ReloadNotice";
import { NoteShareButtons } from "../components/ShareButton";
import { TitleField } from "../components/TitleField";
import { changesToEdits, type EditQueue } from "../editor/edits";
import { closeStaleFind, findLook, findWords } from "../editor/find";
import { fromStore, lockable, phrases, textQueue, useRemoteText, useTextRecovery } from "../editor/syncedText";
import { useOrderedView, type KeyedEditorProps } from "../lib/useOrderedView";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useT, type I18n } from "../i18n";
import type { CodeOp, CodeView } from "../lib/types";
import { codeLook } from "./theme";
import { grammar, keepable, LANGUAGES, MERMAID } from "./languages";
import { MermaidPreview } from "./MermaidPreview";

/** The longest name the vault keeps (`MAX_CODE_TITLE` in Rust). */
const MAX_TITLE = 200;

/** The picker's value for plain text: not a language name the vault keeps
 * (it holds a colon), so it never stands for a real language. */
const PLAIN = "plain:";

/** The words the editor shows by itself: its name, its hint and the find panel's. */
const editorWords = (t: I18n["t"]) => [phrases(t("code:text_label"), t("code:placeholder")), findWords(t)];

/** The note after one change to its name or language, as the vault keeps it. */
function applyOp(view: CodeView, op: CodeOp): CodeView {
  return op.op === "setTitle" ? { ...view, title: op.title } : { ...view, lang: op.lang };
}

/** The editor of code note `noteId`. Another device's change comes in when
 * `remoteVersion` goes up; `readOnly` keeps everything as it is. */
export function CodeEditor({
  noteId,
  onSummary,
  remoteVersion = 0,
  readOnly = false,
  onShare,
  onPlayground,
}: KeyedEditorProps) {
  const api = useApi();
  const { t } = useT();
  const read = useCallback((id: string) => api.codeRead(id), [api]);
  const apply = useCallback((id: string, ops: CodeOp[]) => api.codeApply(id, ops), [api]);
  const { view, error, setError, readFailed, readRecovered, write, refused, discard, reload, stale } =
    useOrderedView<CodeView, CodeOp>({
      noteId,
      read,
      apply,
      applyOp,
      onSummary,
      remoteVersion,
    });
  const [notice, setNotice] = useState<string | null>(null);
  const [lines, setLines] = useState(0);
  // The text the diagram is drawn from; kept only while the language is
  // Mermaid, so other code notes don't copy their text on every keystroke.
  const [source, setSource] = useState("");
  const lang = view?.lang ?? "";
  const diagram = lang === MERMAID;

  const host = useRef<HTMLDivElement>(null);
  const cm = useRef<EditorView | null>(null);
  const queue = useRef<EditQueue | null>(null);
  // The version of the code the editor shows; every edit is sent with it,
  // so changes merged meanwhile from other devices never shift it.
  const base = useRef("");
  const lock = useRef(new Compartment());
  const words = useRef(new Compartment());
  const colors = useRef(new Compartment());
  // A refused code edit locks the editor until the note is read again.
  const recovery = useTextRecovery(
    () => api.readNote(noteId),
    cm,
    base,
    lock,
    (e) => setError(errorText(e)),
  );
  // Read by the editor, which is built once per note.
  const latest = useRef({ view, onSummary, readOnly, t, setError, recover: recovery.recover, diagram });
  latest.current = { view, onSummary, readOnly, t, setError, recover: recovery.recover, diagram };

  // The editor is built from the first read (the code and its version);
  // later reads of the name and language leave the code to the merge below.
  const opened = view !== null;
  useEffect(() => {
    const first = latest.current.view;
    if (!first || !host.current) return;
    let gone = false;
    base.current = first.version;
    const q = textQueue(
      noteId,
      (at, edits) => api.editNote(noteId, at, edits),
      base,
      (note) => latest.current.onSummary(note),
      (e) => {
        latest.current.setError(latest.current.t("code:save_failed", { error: errorText(e) }));
        // The refused edit is gone: show the code as the vault keeps it.
        if (!gone) latest.current.recover();
      },
    );
    queue.current = q;
    const editor = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: first.body,
        extensions: [
          lock.current.of(lockable(latest.current.readOnly)),
          words.current.of(editorWords(latest.current.t)),
          colors.current.of([]),
          lineNumbers(),
          highlightActiveLineGutter(),
          highlightActiveLine(),
          highlightSelectionMatches(),
          history(),
          bracketMatching(),
          closeBrackets(),
          indentOnInput(),
          indentUnit.of("    "),
          keymap.of([...closeBracketsKeymap, ...searchKeymap, ...historyKeymap, indentWithTab, ...defaultKeymap]),
          codeLook,
          findLook,
          EditorView.updateListener.of((u) => {
            if (!u.docChanged) return;
            setLines(u.state.doc.lines);
            if (latest.current.diagram) setSource(u.state.doc.toString());
            if (!u.transactions.some((tr) => tr.annotation(fromStore))) q.push(changesToEdits(u.changes));
          }),
        ],
      }),
    });
    cm.current = editor;
    setLines(editor.state.doc.lines);
    return () => {
      gone = true;
      // What was typed last still goes out once the editor is gone, and a
      // reopened note waits for it.
      q.release();
      queue.current = null;
      editor.destroy();
      cm.current = null;
    };
  }, [api, noteId, opened]);

  // Another device changed the code: bring in only the difference. The
  // body has its own read, apart from the language and the title: asking
  // to read the note again retries both, and the warning stays until both
  // have been read. A failed body read shows its error as the "body"
  // read's, so the body's next good read takes it off.
  const body = useRemoteText(
    remoteVersion,
    () => api.readNote(noteId),
    cm,
    queue,
    base,
    (e) => readFailed("body", errorText(e)),
    noteId,
    () => readRecovered("body"),
  );

  const locked = readOnly || recovery.locked;
  useEffect(() => {
    cm.current?.dispatch({ effects: lock.current.reconfigure(lockable(locked)) });
  }, [locked, opened]);

  useEffect(() => {
    closeStaleFind(cm.current);
    cm.current?.dispatch({ effects: words.current.reconfigure(editorWords(t)) });
  }, [t, opened]);

  // Switching to Mermaid (or opening a Mermaid note) draws the text as it
  // stands; later changes come through the editor's listener above.
  useEffect(() => {
    setSource(diagram ? (cm.current?.state.doc.toString() ?? "") : "");
  }, [diagram, opened]);

  // The starter diagram (in the app's language) goes in as typing would, so
  // it is saved the same way. Like the preview, a note with only blank space
  // counts as empty: the blanks are replaced, real text is never touched.
  const starter = () => {
    const editor = cm.current;
    if (!editor || editor.state.doc.toString().trim() !== "") return;
    editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: t("code:diagram_template") } });
    editor.focus();
  };

  // The language's grammar is fetched when the note uses it; until then,
  // and for a language this version does not know, the code stays plain.
  useEffect(() => {
    let gone = false;
    grammar(lang).then(
      (g) => {
        if (!gone) cm.current?.dispatch({ effects: colors.current.reconfigure(g ?? []) });
      },
      // A grammar that fails to load leaves the code plain (not colored as
      // the language picked before); it stays readable.
      () => {
        if (!gone) cm.current?.dispatch({ effects: colors.current.reconfigure([]) });
      },
    );
    return () => {
      gone = true;
    };
  }, [lang, opened]);

  // A language set elsewhere that this list lacks still shows as picked.
  const options = useMemo(() => {
    const names = lang && !LANGUAGES.includes(lang) ? [lang, ...LANGUAGES] : LANGUAGES;
    return [{ value: PLAIN, label: t("code:lang_plain") }, ...names.map((n) => ({ value: n, label: n }))];
  }, [lang, t]);

  // Started in the click itself, which the clipboard asks for.
  const copy = () => {
    const text = cm.current?.state.doc.toString() ?? "";
    navigator.clipboard.writeText(text).then(
      () => setNotice(t("code:copied")),
      (e) => setError(t("code:copy_failed", { error: errorText(e) })),
    );
  };

  if (!view) return <NoteLoading error={error} label={t("code:loading")} />;

  return (
    <div className="qn-code-editor">
      <div className="qn-code-bar">
        <TitleField
          className="qn-code-title"
          value={view.title}
          readOnly={readOnly}
          maxLength={MAX_TITLE}
          placeholder={t("code:title_placeholder")}
          label={t("code:title_label")}
          onCommit={(title) => write([{ op: "setTitle", title }])}
        />
        <Select
          dense
          label={t("code:lang_label")}
          value={view.lang || PLAIN}
          options={options}
          disabled={readOnly}
          onChange={(v) => {
            const next = v === PLAIN ? "" : v;
            if (next !== view.lang && keepable(next)) write([{ op: "setLang", lang: next }]);
          }}
        />
        <Button variant="tonal" icon="content_copy" onClick={copy}>
          {t("code:copy")}
        </Button>
        <NoteShareButtons onShare={onShare} onPlayground={onPlayground} />
      </div>
      <KeyedNotices
        error={error}
        onClose={() => setError(null)}
        refused={refused}
        refusedText={t("code:refused")}
        onDiscard={() => void discard()}
        stale={stale || body.behind}
        onReload={() => {
          body.retry();
          void reload();
        }}
      />
      {recovery.stuck && <ReloadNotice onRetry={recovery.recover} />}
      {/* The editor's box stays the first child either way, so switching the
          language never rebuilds the editor. */}
      <div className={diagram ? "qn-code-body qn-code-split" : "qn-code-body"}>
        <div className="qn-code-host" ref={host} />
        {diagram && <MermaidPreview text={source} onStarter={locked ? undefined : starter} />}
      </div>
      <p className="qn-code-foot">
        {t("code:lines", { count: lines })} · {t("code:no_run")}
      </p>
      <Snackbar open={!!notice} onClose={() => setNotice(null)}>
        <Alert severity="success" variant="filled" onClose={() => setNotice(null)}>
          {notice}
        </Alert>
      </Snackbar>
    </div>
  );
}
