import { screen } from "shadow-dom-testing-library";

/**
 * The open md-dialog's host element. The `dialog` role sits on the native
 * <dialog> inside its shadow root, which does not contain the slotted
 * content; queries scoped to the host reach both the content and the shadow.
 */
export async function findDialog(name?: string | RegExp): Promise<HTMLElement> {
  const inner = await screen.findByShadowRole("dialog", name ? { name } : undefined);
  const root = inner.getRootNode();
  return root instanceof ShadowRoot ? (root.host as HTMLElement) : inner;
}
