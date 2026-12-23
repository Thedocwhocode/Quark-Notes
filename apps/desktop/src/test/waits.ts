import { afterAll, beforeAll } from "vitest";
import { configure, getConfig } from "@testing-library/react";

/** Gives every `findBy…` and `waitFor` in the calling test file `ms` of
 * patience instead of the one-second default, and gives the default back
 * when the file ends. For files whose screens hold many shadow roots, where
 * one shadow-DOM query costs a large part of a second on a busy CI machine
 * and the default wait gets only a few looks. The condition waited on stays
 * the same: a right screen passes as soon as it shows, a wrong one still
 * fails, only later. Like a doorman who waits longer for a guest on a day
 * of heavy traffic, but still lets in only the guest on the list. */
export function patientWaits(ms = 5000): void {
  let before = 1000;
  beforeAll(() => {
    before = getConfig().asyncUtilTimeout;
    configure({ asyncUtilTimeout: ms });
  });
  afterAll(() => configure({ asyncUtilTimeout: before }));
}
