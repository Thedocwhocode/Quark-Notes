import { Children, type CSSProperties, type DragEvent, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import "@material/web/ripple/ripple.js";
import "@material/web/focus/md-focus-ring.js";

export interface ListItemProps {
  onClick?: (e: MouseEvent<HTMLElement>) => void;
  onContextMenu?: (e: MouseEvent<HTMLElement>) => void;
  selected?: boolean;
  disabled?: boolean;
  /** An icon or avatar at the start. */
  start?: ReactNode;
  /** The main line; `children` takes its place for a free layout. */
  headline?: ReactNode;
  supporting?: ReactNode;
  end?: ReactNode;
  children?: ReactNode;
  dense?: boolean;
  /** Extra indent in pixels (tree depth). */
  indent?: number;
  className?: string;
  style?: CSSProperties;
  /** A row that can be dragged elsewhere (a note onto a board). */
  draggable?: boolean;
  onDragStart?: (e: DragEvent<HTMLElement>) => void;
  /** A row something can be dropped on (a note onto a folder). */
  onDragOver?: (e: DragEvent<HTMLElement>) => void;
  onDragLeave?: (e: DragEvent<HTMLElement>) => void;
  onDrop?: (e: DragEvent<HTMLElement>) => void;
  "data-testid"?: string;
  "aria-label"?: string;
  /** For a row that opens and closes children, like a folder. */
  "aria-expanded"?: boolean;
  /** Runs before the row's own Enter and Space; preventDefault skips them. */
  onKeyDown?: (e: KeyboardEvent<HTMLDivElement>) => void;
}

/**
 * A clickable list row: a Material state layer, ripple and focus ring on a
 * plain element, so rows can hold their own small controls (a tree toggle)
 * and keep a free layout. It answers Enter and Space like a button.
 */
export function ListItem({
  onClick,
  onContextMenu,
  selected,
  disabled,
  start,
  headline,
  supporting,
  end,
  children,
  dense,
  indent,
  className,
  style,
  onKeyDown,
  ...rest
}: ListItemProps) {
  const classes = ["qn-list-item", dense ? "qn-dense" : "", selected ? "qn-selected" : "", className ?? ""]
    .join(" ")
    .trim();
  return (
    <div
      {...rest}
      role="button"
      tabIndex={disabled ? -1 : 0}
      aria-current={selected ? "true" : undefined}
      aria-disabled={disabled ? "true" : undefined}
      className={classes}
      style={indent ? { paddingInlineStart: 8 + indent, ...style } : style}
      onClick={(e) => {
        if (!disabled) onClick?.(e);
      }}
      onContextMenu={onContextMenu}
      onKeyDown={(e: KeyboardEvent<HTMLDivElement>) => {
        onKeyDown?.(e);
        if (e.defaultPrevented || disabled || e.target !== e.currentTarget) return;
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          e.currentTarget.click();
        }
      }}
    >
      <md-focus-ring />
      <md-ripple disabled={disabled} />
      <RowContent start={start} headline={headline} supporting={supporting} end={end}>
        {children}
      </RowContent>
    </div>
  );
}

/** The inside of a row, shared by the clickable and the static one. */
function RowContent({ start, headline, supporting, end, children }: Pick<ListItemProps, "start" | "headline" | "supporting" | "end" | "children">) {
  return (
    <>
      {start && <span className="qn-list-start">{start}</span>}
      {children ?? (
        <span className="qn-list-text">
          <span className="qn-list-headline">{headline}</span>
          {supporting && <span className="qn-list-supporting">{supporting}</span>}
        </span>
      )}
      {end && <span className="qn-list-end">{end}</span>}
    </>
  );
}

/**
 * A row that only shows something: the same layout as a ListItem, but no
 * button role, tab stop or ripple, and its text can be selected and copied.
 */
export function ListRow({
  start,
  headline,
  supporting,
  end,
  children,
  dense,
  className,
  style,
  "data-testid": testId,
}: Pick<ListItemProps, "start" | "headline" | "supporting" | "end" | "children" | "dense" | "className" | "style" | "data-testid">) {
  const classes = ["qn-list-item", "qn-static", dense ? "qn-dense" : "", className ?? ""].join(" ").trim();
  return (
    <div className={classes} style={style} data-testid={testId}>
      <RowContent start={start} headline={headline} supporting={supporting} end={end}>
        {children}
      </RowContent>
    </div>
  );
}

/** A plain list container. */
export function List({
  children,
  className,
  style,
  dense,
  total,
  "aria-label": ariaLabel,
}: {
  children: ReactNode;
  className?: string;
  style?: CSSProperties;
  dense?: boolean;
  /** How many rows the whole list has, when only the first ones are drawn. */
  total?: number;
  "aria-label"?: string;
}) {
  // Each row sits in its own listitem so a screen reader counts them and
  // the list stays valid ARIA; the wrapper takes no box of its own.
  return (
    <div
      role="list"
      aria-label={ariaLabel}
      className={["qn-list", dense ? "qn-dense" : "", className ?? ""].join(" ").trim()}
      style={style}
    >
      {Children.map(children, (child, i) =>
        child == null || child === false ? null : (
          <div
            role="listitem"
            className="qn-list-slot"
            aria-setsize={total}
            aria-posinset={total === undefined ? undefined : i + 1}
          >
            {child}
          </div>
        ),
      )}
    </div>
  );
}
