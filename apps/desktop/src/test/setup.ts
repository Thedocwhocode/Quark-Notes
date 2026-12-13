import { afterEach, beforeEach } from "vitest";
import { cleanup } from "@testing-library/react";
import { setLocale } from "../i18n";
import { noteSaves } from "../lib/noteSaves";
import { installObjectUrls } from "./objectUrls";

// Without vitest globals, Testing Library cannot register its own cleanup.
// A note's refusal outlives its editor on purpose, so it is forgotten here,
// or one test's refusal would hold another test's exports.
afterEach(() => {
  cleanup();
  noteSaves.reset();
});

// Tests read the Portuguese phrases; jsdom would otherwise pick English
// from its navigator. A test that checks another language sets it itself.
beforeEach(() => setLocale("pt-BR"));

// jsdom has no object URLs; the Mermaid drawing shows its picture through one.
installObjectUrls();

// jsdom lacks a few layout APIs CodeMirror touches while measuring.
const rect = { x: 0, y: 0, top: 0, left: 0, bottom: 0, right: 0, width: 0, height: 0, toJSON() {} };
if (typeof Range !== "undefined") {
  Range.prototype.getClientRects = function () {
    return { length: 0, item: () => null, [Symbol.iterator]: function* () {} } as unknown as DOMRectList;
  };
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
}
if (typeof window !== "undefined" && !window.matchMedia) {
  window.matchMedia = (q: string) =>
    ({ matches: false, media: q, addEventListener() {}, removeEventListener() {}, onchange: null, addListener() {}, removeListener() {}, dispatchEvent: () => false }) as MediaQueryList;
}

// jsdom's ElementInternals has ARIA reflection but no form or validity
// methods; Material Web's form controls call them while they start.
if (typeof ElementInternals !== "undefined") {
  const p = ElementInternals.prototype as unknown as Record<string, unknown>;
  p.setFormValue ??= function () {};
  p.setValidity ??= function () {};
  p.checkValidity ??= () => true;
  p.reportValidity ??= () => true;
  if (!("validity" in p)) Object.defineProperty(p, "validity", { get: () => ({ valid: true }) });
  if (!("validationMessage" in p)) Object.defineProperty(p, "validationMessage", { get: () => "" });
  if (!("form" in p)) Object.defineProperty(p, "form", { get: () => null });
  if (!("labels" in p)) Object.defineProperty(p, "labels", { get: () => [] });
  if (!("willValidate" in p)) Object.defineProperty(p, "willValidate", { get: () => true });
}

// jsdom has no Web Animations or modal dialogs; Material Web's dialog and
// menu animate open and closed and call showModal(). These stand-ins finish
// at once, so components reach their open or closed state in a microtask.
if (typeof Element !== "undefined" && !Element.prototype.animate) {
  Element.prototype.animate = function () {
    const target = new EventTarget() as EventTarget & Record<string, unknown>;
    const finished = Promise.resolve(target);
    Object.assign(target, {
      finished,
      ready: Promise.resolve(target),
      playState: "finished",
      onfinish: null,
      oncancel: null,
      cancel() {},
      finish() {},
      play() {},
      pause() {},
      reverse() {},
      commitStyles() {},
      persist() {},
    });
    queueMicrotask(() => {
      const ev = new Event("finish");
      target.dispatchEvent(ev);
      (target.onfinish as ((e: Event) => void) | null)?.(ev);
    });
    return target as unknown as Animation;
  };
}
if (typeof Element !== "undefined" && !Element.prototype.getAnimations) {
  Element.prototype.getAnimations = () => [];
}
if (typeof HTMLDialogElement !== "undefined" && !HTMLDialogElement.prototype.showModal) {
  const d = HTMLDialogElement.prototype;
  d.show = function () {
    this.setAttribute("open", "");
  };
  d.showModal = function () {
    this.setAttribute("open", "");
  };
  d.close = function (this: HTMLDialogElement, value?: string) {
    if (!this.hasAttribute("open")) return;
    this.removeAttribute("open");
    if (value !== undefined) this.returnValue = value;
    this.dispatchEvent(new Event("close"));
  };
}
if (typeof window !== "undefined" && !("IntersectionObserver" in window)) {
  (window as unknown as Record<string, unknown>).IntersectionObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
    takeRecords() {
      return [];
    }
  };
}
if (typeof Element !== "undefined" && !Element.prototype.scrollTo) {
  Element.prototype.scrollTo = function () {};
}
if (typeof Element !== "undefined" && !Element.prototype.scrollIntoView) {
  Element.prototype.scrollIntoView = function () {};
}
