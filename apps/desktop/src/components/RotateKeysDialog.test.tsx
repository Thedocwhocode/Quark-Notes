import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import { RotateKeysDialog } from "./RotateKeysDialog";
import { t } from "../i18n";

afterEach(cleanup);

describe("RotateKeysDialog", () => {
  it("drops a slower answer to an earlier opening", async () => {
    // Two openings: the first answer (true) arrives after the second (false).
    const answers: Array<(v: boolean) => void> = [];
    const api = {
      masterRotationPending: vi.fn(() => new Promise<boolean>((r) => answers.push(r))),
    } as unknown as Api;
    const view = (open: boolean) => (
      <ApiContext.Provider value={api}>
        <RotateKeysDialog open={open} onClose={() => {}} onDone={() => {}} />
      </ApiContext.Provider>
    );
    const { rerender } = render(view(true));
    rerender(view(false));
    rerender(view(true));
    expect(answers).toHaveLength(2);
    await act(async () => answers[1](false));
    await act(async () => answers[0](true));
    expect(screen.queryByShadowText(t("keys:pending"))).toBeNull();
  });

  it("shows the answer to the current opening", async () => {
    const api = { masterRotationPending: vi.fn(() => Promise.resolve(true)) } as unknown as Api;
    render(
      <ApiContext.Provider value={api}>
        <RotateKeysDialog open onClose={() => {}} onDone={() => {}} />
      </ApiContext.Provider>,
    );
    expect(await screen.findByShadowText(t("keys:pending"))).toBeTruthy();
  });
});
