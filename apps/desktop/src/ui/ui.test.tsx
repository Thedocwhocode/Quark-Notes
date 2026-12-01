import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { useState } from "react";
import { Button, Checkbox, Dialog, IconButton, List, ListItem, Menu, MenuItem, Segmented, Switch, Tabs, TextField } from ".";

describe("Material Web wrappers", () => {
  it("submits a dialog's form from a button in its action row", async () => {
    const onSubmit = vi.fn();
    const onClose = vi.fn();
    function T() {
      const [v, setV] = useState("");
      return (
        <Dialog
          open
          title="Renomear"
          onClose={onClose}
          onSubmit={() => onSubmit(v)}
          actions={
            <>
              <Button onClick={onClose}>Cancelar</Button>
              <Button type="submit" variant="filled" disabled={!v}>
                Salvar
              </Button>
            </>
          }
        >
          <TextField label="Nome" value={v} onValue={setV} />
        </Dialog>
      );
    }
    render(<T />);
    const save = await screen.findByShadowRole("button", { name: "Salvar" });
    expect((save as HTMLButtonElement).disabled).toBe(true);
    const input = await screen.findByShadowLabelText("Nome");
    fireEvent.input(input, { target: { value: "Ideias" } });
    await waitFor(() => expect((save as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(save);
    expect(onSubmit).toHaveBeenCalledWith("Ideias");
    fireEvent.click(await screen.findByShadowRole("button", { name: "Cancelar" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("asks before closing on Escape and unmounts after closing", async () => {
    function T() {
      const [open, setOpen] = useState(true);
      return (
        <Dialog open={open} title="Aviso" onClose={() => setOpen(false)}>
          <p>Corpo do aviso</p>
        </Dialog>
      );
    }
    const { container } = render(<T />);
    expect(await screen.findByShadowText("Corpo do aviso")).toBeTruthy();
    const dialog = container.querySelector("md-dialog")!;
    await waitFor(() => expect(dialog.shadowRoot?.querySelector("dialog")?.hasAttribute("open")).toBe(true));
    dialog.shadowRoot!.querySelector("dialog")!.dispatchEvent(new Event("cancel", { cancelable: true }));
    await waitFor(() => expect(container.querySelector("md-dialog")).toBeNull());
  });

  it("names icon buttons, toggles switches, checkboxes, segments and tabs", async () => {
    const onIcon = vi.fn();
    function T() {
      const [on, setOn] = useState(false);
      const [ck, setCk] = useState(false);
      const [seg, setSeg] = useState<"a" | "b">("a");
      const [tab, setTab] = useState(0);
      return (
        <>
          <IconButton label="Nova pasta" icon="create_new_folder" onClick={onIcon} />
          <Switch checked={on} onChange={setOn} aria-label="Ligado" />
          <Checkbox checked={ck} onChange={setCk} aria-label="Anotei" />
          <Segmented aria-label="Modo" value={seg} onChange={setSeg} options={[{ value: "a", text: "A" }, { value: "b", label: "B", icon: "edit" }]} />
          <Tabs value={tab} onChange={setTab} tabs={["Um", "Dois"]} />
          <span data-testid="state">{`${on}-${ck}-${seg}-${tab}`}</span>
        </>
      );
    }
    render(<T />);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Nova pasta" }));
    expect(onIcon).toHaveBeenCalled();
    fireEvent.click(await screen.findByShadowRole("switch", { name: "Ligado" }));
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: "Anotei" }));
    fireEvent.click(screen.getByRole("button", { name: "B" }));
    expect(screen.getByRole("button", { name: "B" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(await screen.findByShadowRole("tab", { name: "Dois" }));
    await waitFor(() => expect(screen.getByTestId("state").textContent).toBe("true-true-b-1"));
  });

  it("opens a menu at its anchor and closes it after a pick", async () => {
    const onPick = vi.fn();
    function T() {
      const [el, setEl] = useState<HTMLElement | null>(null);
      return (
        <>
          <ListItem headline="Pasta" onContextMenu={(e) => { e.preventDefault(); setEl(e.currentTarget); }} />
          <Menu anchor={el} open={!!el} onClose={() => setEl(null)}>
            <MenuItem onClick={onPick}>Renomear</MenuItem>
          </Menu>
        </>
      );
    }
    render(<T />);
    fireEvent.contextMenu(screen.getByRole("button", { name: "Pasta" }));
    const item = await screen.findByShadowRole("menuitem", { name: "Renomear" });
    fireEvent.click(item);
    expect(onPick).toHaveBeenCalled();
    await waitFor(() => expect(document.querySelector("md-menu")).toBeNull());
  });

  it("keeps a toggle's state in React when the action is declined", async () => {
    // md-icon-button flips `selected` on its own after a click that is not
    // cancelled; the wrapper cancels it so a declined action (no voice model
    // yet) cannot leave the button looking pressed. jsdom does not run md's
    // own flip, so the test checks the cancel the browser relies on.
    const onClick = vi.fn();
    render(<IconButton toggle selected={false} label="Ditar" icon="mic" onClick={onClick} />);
    const inner = await screen.findByShadowRole("button", { name: "Ditar" });
    const el = (inner.getRootNode() as ShadowRoot).host as HTMLElement;
    const click = new MouseEvent("click", { bubbles: true, cancelable: true, composed: true });
    el.dispatchEvent(click);
    expect(onClick).toHaveBeenCalledTimes(1);
    expect(click.defaultPrevented).toBe(true);
    expect(el.getAttribute("aria-pressed")).toBe("false");
  });

  it("gives tabs a tablist and list rows a listitem", async () => {
    render(
      <>
        <Tabs aria-label="Seções" value={0} onChange={() => {}} tabs={["Um", "Dois"]} />
        <List aria-label="Notas">
          <ListItem headline="A" onClick={() => {}} />
          <ListItem headline="B" onClick={() => {}} />
        </List>
      </>,
    );
    expect(await screen.findByShadowRole("tablist", { name: "Seções" })).toBeTruthy();
    const list = screen.getByShadowRole("list", { name: "Notas" });
    expect(list.querySelectorAll(':scope > [role="listitem"]').length).toBe(2);
  });
});
