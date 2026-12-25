// The toolbar of the editors of a literature review's notes (extraction
// matrix, screening) and of the manuscript: the note's title, edited in place, the editor's own
// buttons, and the buttons that share the note or open the playground.
//
// Analogy: the spine label of a binder, with the binder's own tabs beside
// it and the "lend" slip at the end: every binder on the shelf has the
// same strip, only the tabs differ.
import type { ReactNode } from "react";
import { NoteShareButtons } from "./ShareButton";
import { TitleField } from "./TitleField";

/** The bar with title `title` (at most `maxLength` characters, stored by
 * `onTitle`; fixed when `readOnly`), then `children`, then the share and
 * playground buttons. */
export function KeyedBar({
  title,
  readOnly,
  maxLength,
  placeholder,
  label,
  onTitle,
  onShare,
  onPlayground,
  children,
}: {
  title: string;
  readOnly: boolean;
  maxLength: number;
  placeholder: string;
  label: string;
  onTitle: (title: string) => void;
  onShare?: () => void;
  onPlayground?: () => void;
  children?: ReactNode;
}) {
  return (
    <div className="qn-mx-bar">
      <TitleField
        className="qn-mx-title"
        value={title}
        readOnly={readOnly}
        maxLength={maxLength}
        placeholder={placeholder}
        label={label}
        onCommit={onTitle}
      />
      {/* The buttons move to a second line together, never one or two alone. */}
      <div className="qn-mx-tools">
        {children}
        <NoteShareButtons onShare={onShare} onPlayground={onPlayground} />
      </div>
    </div>
  );
}
