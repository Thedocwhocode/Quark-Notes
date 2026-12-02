import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { useState } from "react";
import { Button, Checkbox, Chip, Dialog, IconButton, List, ListItem, Menu, MenuItem, Popover, Segmented, Select, Switch, Tabs, TextField } from ".";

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

  it("draws a segment's focus ring inside the rounded outline, where nothing clips it", () => {
    // The row clips its pill shape; a ring drawn outside the segment showed
    // only as a stray blue sliver beside the first one.
    const { container } = render(
      <Segmented aria-label="Modo" value="a" onChange={() => {}} options={[{ value: "a", text: "A" }, { value: "b", text: "B" }]} />,
    );
    const rings = Array.from(container.querySelectorAll("md-focus-ring"));
    expect(rings).toHaveLength(2);
    for (const ring of rings) expect((ring as HTMLElement & { inward?: boolean }).inward).toBe(true);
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

  describe("controlled values stay with the parent", () => {
    const host = (inner: Element) => (inner.getRootNode() as ShadowRoot).host as HTMLElement & { selected: boolean };

    it("a filter chip shows what the parent holds, accepted or refused", async () => {
      function T({ accept }: { accept: boolean }) {
        const [on, setOn] = useState(false);
        return <Chip label="Filtro" selected={on} onClick={() => accept && setOn(!on)} />;
      }
      // The click lands on the chip's inner button, as a real one does.
      const click = (b: Element) => b.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, composed: true }));
      const { unmount } = render(<T accept={false} />);
      let inner = await screen.findByShadowRole("button", { name: "Filtro" });
      click(inner);
      expect(host(inner).selected).toBe(false);
      unmount();
      render(<T accept />);
      inner = await screen.findByShadowRole("button", { name: "Filtro" });
      click(inner);
      await waitFor(() => expect(host(inner).selected).toBe(true));
    });

    it("a refused switch change goes back to the parent's value", async () => {
      const onChange = vi.fn();
      render(<Switch label="Busca" checked onChange={onChange} />);
      const sw = (await screen.findByShadowRole("switch", { name: "Busca" })).getRootNode() as ShadowRoot;
      const el = sw.host as HTMLElement & { selected: boolean };
      const input = sw.querySelector("input") as HTMLInputElement;
      // What a click does: the input flips, md copies it on "input", then
      // passes "change" on to the host.
      input.checked = false;
      input.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
      expect(onChange).toHaveBeenCalledWith(false);
      expect(el.selected).toBe(true);
    });

    it("a refused select change goes back to the parent's value", async () => {
      const onChange = vi.fn();
      const { container } = render(
        <Select aria-label="Papel" value="reader" onChange={onChange} options={[{ value: "reader", label: "Leitor" }, { value: "editor", label: "Editor" }]} />,
      );
      const el = container.querySelector("md-outlined-select") as HTMLElement & { value: string; updateComplete: Promise<boolean> };
      await el.updateComplete;
      // md sets its own value before "change"; jsdom has no menu to pick
      // from, so stand in for that step.
      let current = "editor";
      Object.defineProperty(el, "value", { configurable: true, get: () => current, set: (v: string) => (current = v) });
      el.dispatchEvent(new Event("change", { bubbles: true }));
      expect(onChange).toHaveBeenCalledWith("editor");
      expect(current).toBe("reader");
      // Drop the stand-in before Lit's next update sees an own "value" property.
      delete (el as { value?: string }).value;
    });

    it("a tab change is cancelled so md goes back until the parent moves", async () => {
      const onChange = vi.fn();
      const { container } = render(<Tabs aria-label="Seções" value={0} onChange={onChange} tabs={["Um", "Dois"]} />);
      const el = container.querySelector("md-tabs") as HTMLElement & { activeTabIndex: number };
      await (el as unknown as { updateComplete: Promise<unknown> }).updateComplete;
      el.activeTabIndex = 1;
      await waitFor(() => expect(onChange).toHaveBeenCalledWith(1));
      await waitFor(() => expect(el.activeTabIndex).toBe(0));
    });

    it("the tab the parent picks is the one md shows", async () => {
      function Picker() {
        const [tab, setTab] = useState(0);
        return <Tabs aria-label="Seções" value={tab} onChange={setTab} tabs={["Um", "Dois"]} />;
      }
      const { container } = render(<Picker />);
      const el = container.querySelector("md-tabs") as HTMLElement & { activeTabIndex: number };
      await (el as unknown as { updateComplete: Promise<unknown> }).updateComplete;
      fireEvent.click(await screen.findByShadowRole("tab", { name: "Dois" }));
      await waitFor(() => expect(el.activeTabIndex).toBe(1));
      // And it stays there after every microtask and render has run.
      await new Promise((r) => setTimeout(r, 20));
      expect(el.activeTabIndex).toBe(1);
    });
  });

  describe("Enter in a one-line field", () => {
    function Form({ disabled, onSubmit }: { disabled?: boolean; onSubmit: () => void }) {
      const [v, setV] = useState("x");
      return (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            onSubmit();
          }}
        >
          <TextField label="Senha" value={v} onValue={setV} />
          <Button type="submit" disabled={disabled}>
            Entrar
          </Button>
        </form>
      );
    }

    it("sends the form", async () => {
      const onSubmit = vi.fn();
      const { container } = render(<Form onSubmit={onSubmit} />);
      await screen.findByShadowLabelText("Senha");
      fireEvent.keyDown(container.querySelector("md-outlined-text-field")!, { key: "Enter" });
      expect(onSubmit).toHaveBeenCalledTimes(1);
    });

    it("does nothing while the submit button is disabled", async () => {
      const onSubmit = vi.fn();
      const { container } = render(<Form disabled onSubmit={onSubmit} />);
      await screen.findByShadowLabelText("Senha");
      fireEvent.keyDown(container.querySelector("md-outlined-text-field")!, { key: "Enter" });
      expect(onSubmit).not.toHaveBeenCalled();
    });

    it("leaves Enter alone on a button in the trailing slot", async () => {
      const onSubmit = vi.fn();
      const onToggle = vi.fn();
      function T() {
        const [v, setV] = useState("x");
        return (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              onSubmit();
            }}
          >
            <TextField label="Senha" value={v} onValue={setV} trailing={<button type="button" onClick={onToggle}>Mostrar a senha</button>} />
            <Button type="submit">Entrar</Button>
          </form>
        );
      }
      render(<T />);
      const toggle = await screen.findByText("Mostrar a senha");
      const notPrevented = fireEvent.keyDown(toggle, { key: "Enter" });
      expect(notPrevented).toBe(true);
      expect(onSubmit).not.toHaveBeenCalled();
    });

    it("sends a dialog's form, whose button sits outside it", async () => {
      const onSubmit = vi.fn();
      function T() {
        const [v, setV] = useState("a");
        return (
          <Dialog open title="Nome" onClose={() => {}} onSubmit={onSubmit} actions={<Button type="submit">Salvar</Button>}>
            <TextField label="Nome" value={v} onValue={setV} />
          </Dialog>
        );
      }
      render(<T />);
      const input = await screen.findByShadowLabelText("Nome");
      const field = (input.getRootNode() as ShadowRoot).host;
      fireEvent.keyDown(field, { key: "Enter" });
      expect(onSubmit).toHaveBeenCalledTimes(1);
    });
  });

  it("a list row runs its own key handler first, and arrows can open it", async () => {
    const onKeyDown = vi.fn();
    render(
      <List aria-label="Pastas">
        <ListItem headline="Pasta" aria-expanded={false} onClick={() => {}} onKeyDown={onKeyDown} />
      </List>,
    );
    const row = screen.getByShadowRole("button", { name: "Pasta" });
    expect(row.getAttribute("aria-expanded")).toBe("false");
    fireEvent.keyDown(row, { key: "ArrowRight" });
    expect(onKeyDown).toHaveBeenCalledTimes(1);
  });

  it("a popover puts focus in its marked field on the first open", async () => {
    function T() {
      const [anchor, setAnchor] = useState<HTMLElement | null>(null);
      return (
        <>
          <button onClick={(e) => setAnchor(e.currentTarget)}>Abrir</button>
          <Popover anchor={anchor} open={!!anchor} onClose={() => setAnchor(null)} aria-label="Painel">
            <input data-autofocus aria-label="Buscar" />
          </Popover>
        </>
      );
    }
    render(<T />);
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir" }));
    const search = await screen.findByShadowRole("textbox", { name: "Buscar" });
    await waitFor(() => expect(document.activeElement).toBe(search));
  });

  it("a popover leaves focus where the close put it", async () => {
    function T() {
      const [anchor, setAnchor] = useState<HTMLElement | null>(null);
      return (
        <>
          <button onClick={(e) => setAnchor(e.currentTarget)}>Abrir</button>
          <textarea aria-label="Editor" />
          <Popover anchor={anchor} open={!!anchor} onClose={() => setAnchor(null)} aria-label="Painel">
            <button
              onClick={() => {
                setAnchor(null);
                (document.querySelector("textarea") as HTMLTextAreaElement).focus();
              }}
            >
              Escolher
            </button>
          </Popover>
        </>
      );
    }
    render(<T />);
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Escolher" }));
    await waitFor(() => expect(screen.queryByShadowRole("dialog", { name: "Painel" })).toBeNull());
    expect(document.activeElement).toBe(screen.getByShadowRole("textbox", { name: "Editor" }));
  });
});
