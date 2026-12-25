// The brand's picture beside every vault screen: a black hole over an open
// spellbook, with the six subjects around it. The first time the window
// shows it, it plays as an opening: the disk lights up, the book appears,
// the subjects fly out of its pages, the name comes in, and the picture
// moves aside for the form.
//
// Analogy: a theater's curtain. The stage behind it is ready from the
// first second (the form is there and takes the keys typed), so whoever is
// in a hurry just walks in and the curtain is gone.
import { useLayoutEffect, useState, type CSSProperties } from "react";
import scene from "./scene.webp";
import symbols from "./symbols.webp";

/** How long the opening lasts; the steps inside it are in brand.css. */
export const OPENING_MS = 2700;

/** Where each subject is in symbols.webp, in % of the picture: center, then half width and height. */
const SUBJECTS = {
  neural: [24.6, 43.4, 8, 8],
  medicine: [33.4, 29.3, 4.8, 11.8],
  chip: [50, 22.2, 7.6, 7.8],
  science: [64.1, 27.3, 4.6, 7.7],
  physics: [75.5, 49.6, 8, 8.6],
  math: [66.3, 64.5, 6.6, 6.6],
} as const;

/** The middle of the book's pages, where the subjects come from. */
const BOOK = { x: 50, y: 75 } as const;

let shown = false;

/** Lets the opening play again, as in a window just opened (tests only). */
export function resetOpening(): void {
  shown = false;
}

/** Whether the opening is playing now: once per window, never when the system
 * asks for less motion, and over at the first key or click. */
export function useOpening(): boolean {
  const [playing, setPlaying] = useState(
    () => !shown && !window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  );
  // Before the first paint: a key pressed as soon as the window shows counts.
  useLayoutEffect(() => {
    shown = true;
    if (!playing) return;
    const stop = () => setPlaying(false);
    const timer = setTimeout(stop, OPENING_MS);
    window.addEventListener("keydown", stop);
    window.addEventListener("pointerdown", stop);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("keydown", stop);
      window.removeEventListener("pointerdown", stop);
    };
  }, [playing]);
  return playing;
}

/** What one subject needs to show only its part of the picture and to start at the book. */
function placed([x, y, w, h]: readonly [number, number, number, number], order: number): CSSProperties {
  return {
    clipPath: `inset(${y - h}% ${100 - x - w}% ${100 - y - h}% ${x - w}%)`,
    transformOrigin: `${x}% ${y}%`,
    "--qn-from": `${BOOK.x - x}%, ${BOOK.y - y}%`,
    "--qn-order": order,
  } as CSSProperties;
}

/** The picture and the name. Only decoration: the form beside it has the name
 * for screen readers, and a click here leaves the cursor in the password field. */
export function BrandScene() {
  return (
    <div className="qn-brand" aria-hidden="true" onMouseDown={(e) => e.preventDefault()}>
      <div className="qn-brand-stage">
        <img className="qn-brand-scene" src={scene} alt="" />
        <div className="qn-brand-veil" />
        {Object.entries(SUBJECTS).map(([name, box], i) => (
          <img key={name} className="qn-brand-subject" src={symbols} alt="" style={placed(box, i)} />
        ))}
      </div>
      {/* i18n-ignore: the product name */}
      <p className="qn-brand-name">Quark Notes</p>
    </div>
  );
}
