//! The passages a question is answered from.
//!
//! "Pergunte às notas" never lets the model wander through the vault: it
//! reads only what this module hands it. The question is looked up twice,
//! by its words (FTS5) and by its meaning (the passage vectors), each
//! ranking keeps its best candidates, and reciprocal rank fusion merges
//! them. The few passages that survive the cut are the whole context the
//! model sees, numbered so its answer can cite them.
//!
//! Think of a reference librarian who pulls six index cards before saying
//! a word: the answer can only come from the cards on the desk, and every
//! sentence can point at the card it came from.

use std::collections::{HashMap, HashSet};

use qn_planner::plain;
use qn_semantic::{chunk, fusion, knn};
use serde::Serialize;

use crate::{Guarded, QueryVector, Result, Workspace};

/// Candidates taken from each ranking before fusion.
pub const CANDIDATES: usize = 20;
/// Passages handed to the model at most.
pub const MAX_PASSAGES: usize = 6;
/// Passages from one note at most, so a long note cannot crowd out the
/// others.
pub const PER_NOTE: usize = 3;
/// Words handed to the model at most (about 3 000 tokens of Portuguese).
pub const MAX_WORDS: usize = 2_000;

/// One passage of a note, as the model reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Passage {
    pub note_id: String,
    pub title: String,
    /// Its position among the note's passages (0 is the start), so the
    /// window can scroll to it.
    pub seq: u32,
    /// The passage without the title line that leads it in the index.
    pub text: String,
}

/// The query's words worth matching: lower case and without accents, as
/// the word index reads them ("cafe" finds "café"), three letters or more.
fn terms(query: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    plain(query)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3 && seen.insert(w.to_string()))
        .map(str::to_owned)
        .collect()
}

/// How many of `terms` the passage contains, accents aside as in [`terms`].
fn overlap(passage: &str, terms: &[String]) -> usize {
    let folded = plain(passage);
    terms.iter().filter(|t| folded.contains(t.as_str())).count()
}

/// The map key of one passage: note id and passage number, joined by a
/// unit separator that never appears in an id.
fn key(note: &str, seq: u32) -> String {
    format!("{note}\u{1f}{seq}")
}

/// The passage without the title line `chunk::chunks` puts in front, and,
/// in the first passage, without the title again where the note's own text
/// opens with it (the index keeps the title as the body's first line).
fn body_of(passage: &str, title: &str, seq: u32) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let rest = match passage.split_once('\n') {
        Some((first, rest)) if !title.is_empty() && first == title => rest,
        _ => return passage.to_owned(),
    };
    if seq == 0 {
        if rest == title {
            return title;
        }
        if let Some(after) = rest.strip_prefix(&title).and_then(|r| r.strip_prefix(' ')) {
            return after.to_owned();
        }
    }
    rest.to_owned()
}

impl Workspace {
    /// The passages to answer `question` from, best first, at most
    /// [`MAX_PASSAGES`] and [`MAX_WORDS`]. Trashed notes are never used,
    /// nor the guarded ones unless `guarded` searches them (phase 20, 8b2):
    /// left out before either ranking is cut, so they never take an open
    /// note's place. Without `meaning` only the word ranking counts.
    pub fn ask_passages(
        &mut self,
        question: &str,
        meaning: Option<QueryVector<'_>>,
        guarded: Guarded,
    ) -> Result<Vec<Passage>> {
        // A passage says what is in a note: a guarded one is used whole or
        // not at all, never by its title.
        let guarded = match guarded {
            Guarded::Searched => Guarded::Searched,
            Guarded::ByTitle | Guarded::Left => Guarded::Left,
        };
        let mut trashed: HashSet<String> =
            self.store.trashed()?.into_iter().map(|r| r.id).collect();
        trashed.extend(self.passed_over(guarded)?);
        // Passage text by key, filled by whichever ranking found it first.
        let mut texts: HashMap<String, (String, u32, String)> = HashMap::new();

        // By words: the notes FTS5 ranks best for any of the question's
        // words (a whole question rarely shares every word with its note),
        // each with the passage that holds the most of them.
        let words: Vec<String> = self
            .store
            .search_question(question, CANDIDATES as u32, guarded)?
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| !trashed.contains(id))
            .collect();
        let wanted = terms(question);
        let mut word_keys = Vec::new();
        for (id, title, body) in self.store.indexed_texts(&words)? {
            let passages = chunk::chunks(&title, &body);
            let best = passages
                .iter()
                .enumerate()
                .max_by(|a, b| {
                    overlap(a.1, &wanted)
                        .cmp(&overlap(b.1, &wanted))
                        .then(b.0.cmp(&a.0))
                })
                .map(|(i, p)| (i as u32, p.clone()));
            if let Some((seq, text)) = best {
                let k = key(&id, seq);
                texts.insert(k.clone(), (id.clone(), seq, text));
                word_keys.push((id, k));
            }
        }
        // indexed_texts does not keep FTS5's order; put it back.
        let rank: HashMap<&str, usize> = words
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        word_keys.sort_by_key(|(id, _)| rank.get(id.as_str()).copied().unwrap_or(usize::MAX));
        let word_keys: Vec<String> = word_keys.into_iter().map(|(_, k)| k).collect();

        // By meaning: the passages closest to the question, from any note.
        let mut meaning_keys = Vec::new();
        if let Some(QueryVector {
            model,
            vector,
            window,
            // The answers cite text: pictures are not read for them.
            images: _,
        }) = meaning
        {
            // A note edited since it was indexed keeps its old passages
            // until the indexer catches up; the answer must not cite words
            // the note no longer has (the word ranking still finds it).
            let stale: HashSet<String> = self.store.semantic_stale(model)?.into_iter().collect();
            self.load_vectors(model)?;
            let cache = self.vectors.as_ref().expect("loaded above");
            let mut scored: Vec<(&str, u32, f32)> = cache
                .by_note
                .iter()
                .filter(|(id, _)| !trashed.contains(id.as_str()) && !stale.contains(id.as_str()))
                .flat_map(|(id, ps)| {
                    ps.iter()
                        .map(move |(seq, v)| (id.as_str(), *seq, knn::dot(vector, v)))
                })
                .collect();
            scored.sort_by(|a, b| {
                b.2.total_cmp(&a.2)
                    .then_with(|| a.0.cmp(b.0))
                    .then(a.1.cmp(&b.1))
            });
            let top = scored.first().map_or(0.0, |s| s.2);
            // Twice the search bar's window: the model can still say "not
            // in your notes", so a passage at the edge costs little.
            let picked: Vec<(String, u32)> = scored
                .into_iter()
                .take_while(|s| s.2 > 0.0 && s.2 >= top - 2.0 * window)
                .take(CANDIDATES)
                .map(|(id, seq, _)| (id.to_owned(), seq))
                .collect();
            for (id, seq) in picked {
                let k = key(&id, seq);
                if !texts.contains_key(&k)
                    && let Some(text) = self.store.chunk_text(&id, model, seq)?
                {
                    texts.insert(k.clone(), (id, seq, text));
                }
                if texts.contains_key(&k) {
                    meaning_keys.push(k);
                }
            }
        }

        let mut out = Vec::new();
        let mut per_note: HashMap<String, usize> = HashMap::new();
        let mut words_used = 0;
        let mut titles: HashMap<String, String> = HashMap::new();
        for (k, _) in fusion::rrf(&[&word_keys, &meaning_keys]) {
            let Some((id, seq, text)) = texts.remove(&k) else {
                continue;
            };
            let count = per_note.entry(id.clone()).or_default();
            if *count >= PER_NOTE {
                continue;
            }
            let title = match titles.get(&id) {
                Some(t) => t.clone(),
                None => {
                    let Ok(row) = self.store.note(&id) else {
                        continue;
                    };
                    if row.trashed_at.is_some() {
                        continue;
                    }
                    titles.insert(id.clone(), row.title.clone());
                    row.title
                }
            };
            let body = body_of(&text, &title, seq);
            let n = body.split_whitespace().count();
            if !out.is_empty() && words_used + n > MAX_WORDS {
                break;
            }
            words_used += n;
            *count += 1;
            out.push(Passage {
                note_id: id,
                title,
                seq,
                text: body,
            });
            if out.len() == MAX_PASSAGES {
                break;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_drop_short_words_and_repeats() {
        assert_eq!(terms("Qual é o LLM, o llm?"), vec!["qual", "llm"]);
    }

    #[test]
    fn the_title_line_is_dropped_only_when_it_is_the_title() {
        assert_eq!(body_of("Viagem\nPassagens", "Viagem", 1), "Passagens");
        assert_eq!(
            body_of("Viagem\nViagem Passagens", "Viagem", 0),
            "Passagens"
        );
        assert_eq!(
            body_of("Viagem\nViagem Passagens", "Viagem", 2),
            "Viagem Passagens"
        );
        assert_eq!(body_of("Outra\nPassagens", "Viagem", 0), "Outra\nPassagens");
        assert_eq!(body_of("Só título", "", 0), "Só título");
    }
}
