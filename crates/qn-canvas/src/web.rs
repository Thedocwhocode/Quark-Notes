//! Browser binding: owns an `Editor`, forwards DOM input to it and replays
//! the display list on a Canvas 2D context. Everything crossing the boundary
//! is plain numbers, strings or JSON text, so the host stays thin.

use std::collections::HashSet;

use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::card::card_note;
use crate::editor::{Change, Editor, Handle, Mods, Tool};
use crate::geom::{Pt, pt};
use crate::model::{Element, LINE_HEIGHT, Style, TextAlign};
use crate::render::{Cmd, PathOp, Renderer};

const ACCENT: &str = "#c8462b";
const ACCENT_FILL: &str = "rgba(200, 70, 43, 0.08)";

/// The modifier keys of a browser event.
fn mods(shift: bool, alt: bool, ctrl: bool) -> Mods {
    Mods { shift, alt, ctrl }
}

/// An error as a JavaScript string, for throwing to the page.
fn js_err(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

#[wasm_bindgen]
pub struct CanvasApp {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    ed: Editor,
    renderer: Renderer,
    dpr: f64,
    grid: bool,
}

#[wasm_bindgen]
impl CanvasApp {
    /// `seed` comes from the host's crypto RNG and seeds ids and roughness.
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement, seed: f64) -> Result<CanvasApp, JsValue> {
        let ctx: CanvasRenderingContext2d = canvas
            .get_context("2d")?
            .ok_or("no 2d context")?
            .dyn_into()?;
        let mut ed = Editor::new(seed.to_bits() ^ 0x9E37_79B9_7F4A_7C15);
        let mctx = ctx.clone();
        ed.set_measure(move |font, line| {
            mctx.set_font(font);
            mctx.measure_text(line).map(|m| m.width()).unwrap_or(0.0)
        });
        Ok(CanvasApp {
            canvas,
            ctx,
            ed,
            renderer: Renderer::default(),
            dpr: 1.0,
            grid: true,
        })
    }

    /// Opens a drawing from a JSON array of elements.
    pub fn load(&mut self, json: &str) -> Result<(), JsValue> {
        let els: Vec<Element> = serde_json::from_str(json).map_err(js_err)?;
        self.ed.load(els);
        self.renderer = Renderer::default();
        Ok(())
    }

    /// The canvas changed size: sizes its backing store for the screen's pixel
    /// ratio and tells the editor the new view size (in CSS pixels).
    pub fn resize(&mut self, width: f64, height: f64, dpr: f64) {
        self.dpr = dpr.max(1.0);
        self.canvas.set_width((width * self.dpr).round() as u32);
        self.canvas.set_height((height * self.dpr).round() as u32);
        self.ed.resize_view(width, height);
    }

    /// Pointer pressed at `(x, y)` in CSS pixels; see `Editor::pointer_down`.
    pub fn pointer_down(
        &mut self,
        x: f64,
        y: f64,
        button: i16,
        shift: bool,
        alt: bool,
        ctrl: bool,
    ) {
        self.ed
            .pointer_down(pt(x, y), button, mods(shift, alt, ctrl));
    }

    /// Pointer moved; see `Editor::pointer_move`.
    pub fn pointer_move(&mut self, x: f64, y: f64, shift: bool, alt: bool, ctrl: bool) {
        self.ed.pointer_move(pt(x, y), mods(shift, alt, ctrl));
    }

    /// Pointer released; see `Editor::pointer_up`.
    pub fn pointer_up(&mut self, x: f64, y: f64, shift: bool, alt: bool, ctrl: bool) {
        self.ed.pointer_up(pt(x, y), mods(shift, alt, ctrl));
    }

    /// Double click; see `Editor::double_click`.
    pub fn double_click(&mut self, x: f64, y: f64) {
        self.ed.double_click(pt(x, y));
    }

    /// Wheel or trackpad scroll; see `Editor::wheel`.
    pub fn wheel(&mut self, x: f64, y: f64, dx: f64, dy: f64, shift: bool, ctrl: bool) {
        self.ed.wheel(pt(x, y), dx, dy, mods(shift, false, ctrl));
    }

    /// A key press; returns whether the editor used it (the page then stops it).
    pub fn key_down(&mut self, key: &str, shift: bool, alt: bool, ctrl: bool) -> bool {
        self.ed.key_down(key, mods(shift, alt, ctrl))
    }

    /// The space bar went down or up (space-drag pans).
    pub fn set_space(&mut self, down: bool) {
        self.ed.set_space(down);
    }

    /// The CSS cursor to show at `(x, y)`.
    pub fn cursor(&self, x: f64, y: f64) -> String {
        self.ed.cursor(pt(x, y)).to_owned()
    }

    /// Picks a tool by name; false for an unknown name.
    pub fn set_tool(&mut self, name: &str) -> bool {
        match Tool::parse(name) {
            Some(t) => {
                self.ed.set_tool(t);
                true
            }
            None => false,
        }
    }

    /// Whether a drawing tool stays on after drawing one shape.
    pub fn set_tool_locked(&mut self, locked: bool) {
        self.ed.tool_locked = locked;
    }

    /// Shows or hides the dot grid.
    pub fn set_grid(&mut self, on: bool) {
        self.grid = on;
        self.ed.dirty = true;
    }

    /// Toolbar and panel state as JSON.
    pub fn state(&self) -> String {
        serde_json::json!({
            "tool": self.ed.tool,
            "toolLocked": self.ed.tool_locked,
            "zoom": self.ed.view.zoom,
            "canUndo": self.ed.can_undo(),
            "canRedo": self.ed.can_redo(),
            "selection": self.ed.selection.len(),
            "kinds": self.ed.selected_kinds(),
            "style": self.ed.current_style(),
            "editing": self.ed.editing(),
            "empty": self.ed.elements().is_empty(),
        })
        .to_string()
    }

    /// Sets the style (JSON) for new shapes and the selection.
    pub fn set_style(&mut self, json: &str) -> Result<(), JsValue> {
        let s: Style = serde_json::from_str(json).map_err(js_err)?;
        self.ed.set_style(s);
        Ok(())
    }

    /// Changes to persist, as `[{op:"put",id,element}|{op:"remove",id}]`.
    pub fn take_changes(&mut self) -> String {
        let out: Vec<serde_json::Value> = self
            .ed
            .take_changes()
            .into_iter()
            .filter_map(|c| match c {
                Change::Put(id) => self
                    .ed
                    .get(&id)
                    .map(|e| serde_json::json!({ "op": "put", "id": id, "element": e })),
                Change::Remove(id) => Some(serde_json::json!({ "op": "remove", "id": id })),
            })
            .collect();
        serde_json::Value::Array(out).to_string()
    }

    /// When the editor wants a text box shown, its position and look as JSON.
    pub fn take_text_request(&mut self) -> Option<String> {
        self.ed
            .take_text_request()
            .and_then(|t| serde_json::to_string(&t).ok())
    }

    /// The position and look of the text box for a text element, as JSON.
    pub fn text_edit_info(&self, id: &str) -> Option<String> {
        self.ed
            .text_edit_info(id)
            .and_then(|t| serde_json::to_string(&t).ok())
    }

    /// The text box changed while typing.
    pub fn update_text(&mut self, id: &str, text: &str) {
        self.ed.update_text(id, text);
    }

    /// The text box closed with this text.
    pub fn commit_text(&mut self, id: &str, text: &str) {
        self.ed.commit_text(id, text);
    }

    /// Applies an element (JSON) changed on another device.
    pub fn apply_remote(&mut self, json: &str) -> Result<(), JsValue> {
        let e: Element = serde_json::from_str(json).map_err(js_err)?;
        self.ed.apply_remote_put(e);
        Ok(())
    }

    /// Removes an element deleted on another device.
    pub fn remove_remote(&mut self, id: &str) {
        self.ed.apply_remote_remove(id);
    }

    /// Takes the scene stored in the vault after a sync (a JSON array of
    /// elements). Returns false while the user is busy; try again later.
    pub fn reload_stored(&mut self, json: &str) -> Result<bool, JsValue> {
        let els: Vec<Element> = serde_json::from_str(json).map_err(js_err)?;
        Ok(self.ed.reload_stored(els))
    }

    /// Whether the user is in the middle of a gesture or a text edit.
    pub fn busy(&self) -> bool {
        self.ed.busy()
    }

    /// Undoes the last step.
    pub fn undo(&mut self) {
        self.ed.undo();
    }

    /// Redoes the last undone step.
    pub fn redo(&mut self) {
        self.ed.redo();
    }

    /// Zooms one preset step in or out.
    pub fn zoom_step(&mut self, up: bool) {
        self.ed.zoom_step(up);
    }

    /// Back to 100%.
    pub fn reset_zoom(&mut self) {
        self.ed.reset_zoom();
    }

    /// Fits the whole drawing on screen.
    pub fn zoom_to_fit(&mut self) {
        self.ed.zoom_to_fit(false);
    }

    /// Deletes the selection.
    pub fn delete_selection(&mut self) {
        self.ed.delete_selection();
    }

    /// Duplicates the selection.
    pub fn duplicate(&mut self) {
        self.ed.duplicate();
    }

    /// Moves the selection one step (or all the way) forward or back.
    pub fn reorder(&mut self, forward: bool, to_end: bool) {
        self.ed.reorder(forward, to_end);
    }

    /// Groups the selection.
    pub fn group(&mut self) {
        self.ed.group();
    }

    /// Ungroups the selection.
    pub fn ungroup(&mut self) {
        self.ed.ungroup();
    }

    /// Locks or unlocks the selection.
    pub fn toggle_lock(&mut self) {
        self.ed.toggle_lock();
    }

    /// Selects every unlocked element.
    pub fn select_all(&mut self) {
        self.ed.select_all();
    }

    /// The selection as clipboard JSON.
    pub fn copy(&self) -> Option<String> {
        self.ed.copy()
    }

    /// The selection as clipboard JSON, then deletes it.
    pub fn cut(&mut self) -> Option<String> {
        self.ed.cut()
    }

    /// Pastes clipboard data; returns whether anything came in.
    pub fn paste(&mut self, data: &str) -> bool {
        self.ed.paste(data)
    }

    /// Draws a Mermaid flowchart as editable shapes, as one undo step.
    /// Returns how many elements came in; on a bad diagram, throws JSON
    /// `{"code": "...", "line": n|null}` and changes nothing.
    pub fn insert_mermaid(&mut self, src: &str) -> Result<u32, JsValue> {
        self.ed.insert_mermaid(src).map(|n| n as u32).map_err(|p| {
            JsValue::from_str(
                &serde_json::json!({ "code": p.code(), "line": p.line() }).to_string(),
            )
        })
    }

    /// The shapes loose actions may name, as JSON
    /// `[{id, kind, label, members}]`: the ones picked, or every shape when
    /// none is.
    pub fn shapes(&self) -> String {
        serde_json::to_string(&self.ed.shapes()).unwrap_or_else(|_| "[]".into())
    }

    /// Carries out loose actions on the shapes `listed` (a JSON array of
    /// `{id, members}` as [`Self::shapes`] gave them, in the order they
    /// were numbered), as one undo step. Returns how many actions were
    /// carried out; on a bad line or an out-of-date list, throws JSON
    /// `{"code": "...", "line": n|null}` and changes nothing.
    pub fn apply_actions(&mut self, src: &str, listed: &str) -> Result<u32, JsValue> {
        let fail = |p: crate::actions::Problem| {
            JsValue::from_str(
                &serde_json::json!({ "code": p.code(), "line": p.line() }).to_string(),
            )
        };
        let listed: Vec<crate::editor::ListedShape> =
            serde_json::from_str(listed).map_err(|_| fail(crate::actions::Problem::Gone))?;
        self.ed
            .apply_actions(src, &listed)
            .map(|n| n as u32)
            .map_err(fail)
    }

    /// Pins cards for the notes in `notes` (a JSON array of ids), centred
    /// on the screen point `(x, y)` when given (a drop), as one undo step.
    /// Returns how many came in; see `Editor::insert_cards`.
    pub fn insert_cards(&mut self, notes: &str, x: Option<f64>, y: Option<f64>) -> u32 {
        let ids: Vec<String> = serde_json::from_str(notes).unwrap_or_default();
        let at = x.zip(y).map(|(x, y)| pt(x, y));
        self.ed.insert_cards(&ids, at) as u32
    }

    /// Every card on the board as JSON `[{id, note}]`: the notes the host
    /// reads to hand their text back (`set_card_texts`).
    pub fn cards(&self) -> String {
        serde_json::to_string(&self.ed.cards()).unwrap_or_else(|_| "[]".into())
    }

    /// Changes when the list `cards` gives changes, and only then: the host
    /// checks it after each frame and reads the list when it moved.
    pub fn cards_key(&self) -> u32 {
        self.ed.cards_key()
    }

    /// The most cards one addition takes in: the picker's limit too, so
    /// the number lives in one place.
    pub fn max_cards_at_once() -> usize {
        crate::card::MAX_CARDS_AT_ONCE
    }

    /// What the cards write, as JSON `{noteId: {title, tag, body,
    /// missing}}` in the user's language; ignored when it does not parse.
    pub fn set_card_texts(&mut self, json: &str) {
        if let Ok(texts) = serde_json::from_str(json) {
            self.ed.set_card_texts(texts);
        }
    }

    /// Whether something may be added to the board now (see
    /// `Editor::free_to_insert`): the host tells "busy" from "nothing to add".
    pub fn can_insert(&self) -> bool {
        self.ed.free_to_insert()
    }

    /// The note of the card the user asked to open, once.
    pub fn take_card_request(&mut self) -> Option<String> {
        self.ed.take_card_request()
    }

    /// Whole scene as JSON, for export.
    pub fn elements(&self) -> String {
        serde_json::to_string(self.ed.elements()).unwrap_or_else(|_| "[]".into())
    }

    /// Draws the frame if anything changed. Returns whether it drew.
    pub fn render(&mut self, force: bool) -> bool {
        if !self.ed.dirty && !force {
            return false;
        }
        self.ed.dirty = false;
        let ctx = &self.ctx;
        let d = self.dpr;
        let v = self.ed.view;
        let _ = ctx.set_transform(d, 0.0, 0.0, d, 0.0, 0.0);
        ctx.set_fill_style_str("#ffffff");
        ctx.fill_rect(0.0, 0.0, v.size.x, v.size.y);
        if self.grid {
            draw_grid(ctx, v.scroll, v.zoom, v.size);
        }

        let z = v.zoom;
        let _ = ctx.set_transform(
            d * z,
            0.0,
            0.0,
            d * z,
            -v.scroll.x * z * d,
            -v.scroll.y * z * d,
        );
        let visible = v.world_rect().inflate(50.0 / z);
        let erasing = self.ed.erasing();
        let editing = self.ed.editing().map(str::to_owned);
        for e in self.ed.elements() {
            if !visible.intersects(e.world_bounds()) || editing.as_deref() == Some(e.id.as_str()) {
                continue;
            }
            let fade = if erasing.contains(&e.id) { 0.25 } else { 1.0 };
            let cmds = self.renderer.element(e);
            replay(ctx, cmds, fade);
            // A card's note text goes right after its box, so whatever is
            // drawn above the card covers its text as well.
            if card_note(e).is_some() {
                let text = self
                    .renderer
                    .card(e, self.ed.card_round(), || self.ed.card_text(e));
                replay(ctx, text, fade);
            }
        }
        let alive: HashSet<&str> = self.ed.elements().iter().map(|e| e.id.as_str()).collect();
        self.renderer.retain(|id| alive.contains(id));

        let _ = ctx.set_transform(d, 0.0, 0.0, d, 0.0, 0.0);
        draw_overlay(ctx, &self.ed);
        true
    }
}

/// Traces a path on the canvas (without stroking or filling it).
fn path(ctx: &CanvasRenderingContext2d, ops: &[PathOp]) {
    ctx.begin_path();
    for op in ops {
        match *op {
            PathOp::Move(x, y) => ctx.move_to(x, y),
            PathOp::Line(x, y) => ctx.line_to(x, y),
            PathOp::Cubic(a, b, c, d, e, f) => ctx.bezier_curve_to(a, b, c, d, e, f),
            PathOp::Close => ctx.close_path(),
        }
    }
}

/// Sets the line dash pattern (empty for solid).
fn set_dash(ctx: &CanvasRenderingContext2d, dash: &[f64]) {
    let arr = js_sys::Array::new();
    for d in dash {
        arr.push(&JsValue::from_f64(*d));
    }
    let _ = ctx.set_line_dash(&arr);
}

/// Draws the renderer's commands for one element, with its opacity
/// scaled by `fade` (faded while the eraser is over it).
fn replay(ctx: &CanvasRenderingContext2d, cmds: &[Cmd], fade: f64) {
    for c in cmds {
        match c {
            Cmd::Begin {
                origin,
                pivot,
                angle,
                alpha,
            } => {
                ctx.save();
                let _ = ctx.translate(origin.x + pivot.x, origin.y + pivot.y);
                let _ = ctx.rotate(*angle);
                let _ = ctx.translate(-pivot.x, -pivot.y);
                ctx.set_global_alpha(alpha * fade);
            }
            Cmd::End => ctx.restore(),
            Cmd::Stroke {
                path: p,
                color,
                width,
                dash,
                round,
            } => {
                path(ctx, p);
                ctx.set_stroke_style_str(color);
                ctx.set_line_width(*width);
                ctx.set_line_cap(if *round { "round" } else { "butt" });
                ctx.set_line_join("round");
                set_dash(ctx, dash);
                ctx.stroke();
            }
            Cmd::Fill { path: p, color } => {
                path(ctx, p);
                ctx.set_fill_style_str(color);
                ctx.fill();
            }
            Cmd::Text {
                lines,
                x,
                y,
                font,
                size,
                color,
                align,
            } => {
                ctx.set_font(font);
                ctx.set_fill_style_str(color);
                ctx.set_text_align(match align {
                    TextAlign::Left => "left",
                    TextAlign::Center => "center",
                    TextAlign::Right => "right",
                });
                ctx.set_text_baseline("middle");
                for (i, line) in lines.iter().enumerate() {
                    let _ = ctx.fill_text(line, *x, y + (i as f64 + 0.5) * size * LINE_HEIGHT);
                }
            }
        }
    }
}

/// Draws the dot grid, doubling the spacing until dots are at least 14
/// screen pixels apart.
fn draw_grid(ctx: &CanvasRenderingContext2d, scroll: Pt, zoom: f64, size: Pt) {
    let mut step = 20.0;
    while step * zoom < 14.0 {
        step *= 2.0;
    }
    let screen = step * zoom;
    let ox = (-scroll.x * zoom).rem_euclid(screen);
    let oy = (-scroll.y * zoom).rem_euclid(screen);
    ctx.set_fill_style_str("#d4d4d8");
    let r = if zoom > 0.6 { 1.1 } else { 0.8 };
    let mut y = oy;
    while y < size.y {
        let mut x = ox;
        while x < size.x {
            ctx.fill_rect(x - r / 2.0, y - r / 2.0, r, r);
            x += screen;
        }
        y += screen;
    }
}

/// Draws the selection boxes, their handles and the marquee in screen space.
fn draw_overlay(ctx: &CanvasRenderingContext2d, ed: &Editor) {
    let o = ed.overlay();
    ctx.set_line_width(1.0);
    for b in &o.boxes {
        set_dash(ctx, if b.dashed { &[4.0, 4.0] } else { &[] });
        ctx.set_stroke_style_str(ACCENT);
        ctx.begin_path();
        ctx.move_to(b.corners[0].x, b.corners[0].y);
        for c in &b.corners[1..] {
            ctx.line_to(c.x, c.y);
        }
        ctx.close_path();
        ctx.stroke();
        set_dash(ctx, &[]);
        for (h, p) in &b.handles {
            ctx.set_fill_style_str("#ffffff");
            ctx.begin_path();
            match h {
                Handle::Rotate | Handle::Point(_) => {
                    let _ = ctx.arc(p.x, p.y, 4.5, 0.0, std::f64::consts::TAU);
                }
                _ => ctx.rect(p.x - 4.0, p.y - 4.0, 8.0, 8.0),
            }
            ctx.fill();
            ctx.stroke();
        }
    }
    if let Some([a, b]) = o.marquee {
        ctx.set_fill_style_str(ACCENT_FILL);
        ctx.set_stroke_style_str(ACCENT);
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        let (w, h) = ((a.x - b.x).abs(), (a.y - b.y).abs());
        ctx.fill_rect(x, y, w, h);
        ctx.stroke_rect(x, y, w, h);
    }
}
