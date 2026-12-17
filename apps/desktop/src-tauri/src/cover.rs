//! Covers through the window's commands: the templates, each note's
//! choice, and the covers drawn by the engine. The note's data reaches the
//! engine as files of the request (see `qn_core::cover`), never as text of
//! the template.

use qn_core::{CoverChoice, CoverContext, CoverKind, CoverRequest, CoverTemplate, NoteCover};
use qn_engine_client::{Diagnostic, RenderRequest, byte_to_utf16};
use serde::Serialize;

use crate::CmdResult;
use crate::backend::Backend;
use crate::msg::Msg;

/// Most covers drawn in one call. The window asks for the notes of its
/// list in pieces of this size.
pub const MAX_COVERS_PER_CALL: usize = 200;

/// One note's cover, drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CoverRendered {
    pub note_id: String,
    /// The template it was made from; empty for one being written.
    pub template: String,
    pub kind: CoverKind,
    pub html: String,
    pub css: String,
    /// What the engine found wrong in the template, with offsets in the
    /// template's text as the editor counts them (UTF-16).
    pub diagnostics: Vec<Diagnostic>,
}

impl Backend {
    /// The app's cover templates, then the account's, by name.
    pub fn cover_templates(&self) -> CmdResult<Vec<CoverTemplate>> {
        self.with(qn_core::Workspace::cover_templates)
    }

    /// Keeps a cover template: a new one when `id` is none, otherwise the account's
    /// template `id`, rewritten. The app's own cannot be changed.
    pub fn cover_save(
        &self,
        id: Option<&str>,
        name: &str,
        kind: CoverKind,
        source: &str,
    ) -> CmdResult<CoverTemplate> {
        self.change(|ws| ws.save_cover_template(id, name, kind, source))
    }

    /// Deletes the account's template `id`; notes that used it take the default cover again.
    pub fn cover_delete(&self, id: &str) -> CmdResult<()> {
        self.change(|ws| ws.delete_cover_template(id))
    }

    /// Note `id`'s cover: what was chosen and the template in effect.
    pub fn note_cover(&self, id: &str) -> CmdResult<NoteCover> {
        self.with(|ws| ws.note_cover(id))
    }

    /// Sets note `id`'s cover and tells sync to push.
    pub fn note_cover_set(&self, id: &str, choice: &CoverChoice) -> CmdResult<NoteCover> {
        self.change(|ws| ws.set_note_cover(id, choice))
    }

    /// The covers of `ids`, for the list. A note with no cover, one that is
    /// not a text note or one gone meanwhile is left out; so is a cover the
    /// engine could not draw, which the list then shows without one. A
    /// guarded note is left out too: a cover can show its first line and
    /// its excerpt.
    pub fn covers(&self, ids: &[String], ctx: &CoverContext) -> CmdResult<Vec<CoverRendered>> {
        if ids.len() > MAX_COVERS_PER_CALL {
            return Err(Msg::new("invalid_input").with("detail", "too many notes"));
        }
        // The requests are made under the vault's lock; the engine draws
        // them after it is let go, so a slow drawing holds nothing up.
        let requests: Vec<(String, CoverRequest)> = self.with(|ws| {
            Ok(ids
                .iter()
                .filter_map(|id| {
                    if !matches!(ws.note_guarded(id), Ok(false)) {
                        return None;
                    }
                    match ws.cover_request(id, None, None, ctx) {
                        Ok(Some(r)) => Some((id.clone(), r)),
                        _ => None,
                    }
                })
                .collect())
        })?;
        Ok(requests
            .into_iter()
            .filter_map(|(id, r)| self.draw_cover(id, r).ok())
            .collect())
    }

    /// Note `id`'s cover made from template `template`, or from `source`
    /// (a template being written, of kind `kind`), or, with neither, from
    /// the note's own; none when the note has no cover.
    pub fn cover_preview(
        &self,
        id: &str,
        template: Option<&str>,
        source: Option<(&str, CoverKind)>,
        ctx: &CoverContext,
    ) -> CmdResult<Option<CoverRendered>> {
        let request = self.with_note(id, |ws| ws.cover_request(id, template, source, ctx))?;
        request
            .map(|r| self.draw_cover(id.to_owned(), r))
            .transpose()
    }

    /// Renders one cover request with the engine, with its diagnostics moved to the UTF-16
    /// positions the editor uses.
    fn draw_cover(&self, note_id: String, r: CoverRequest) -> CmdResult<CoverRendered> {
        let req = RenderRequest {
            source: r.source,
            doctype: None,
            files: r.files,
        };
        let out = self.render_request(&req)?;
        let diagnostics = out
            .diagnostics
            .into_iter()
            .map(|mut d| {
                d.start = byte_to_utf16(&req.source, d.start);
                d.end = byte_to_utf16(&req.source, d.end);
                d
            })
            .collect();
        Ok(CoverRendered {
            note_id,
            template: r.template,
            kind: r.kind,
            html: out.html,
            css: out.css,
            diagnostics,
        })
    }
}
