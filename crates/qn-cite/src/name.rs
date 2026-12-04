//! Personal and corporate names, as CSL stores them: a family name, given
//! names, the particles and suffix around them, or one literal name for an
//! organization.

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Name {
    pub family: String,
    pub given: String,
    /// "van der" in "van der Berg": kept with the family name when sorting
    /// (CSL's non-dropping-particle).
    pub particle: String,
    /// "de" in "Charles de Gaulle" as CSL writes it: dropped when sorting
    /// (CSL's dropping-particle).
    pub dropping: String,
    /// "Jr.", "III".
    pub suffix: String,
    /// "World Health Organization": a name that is not split.
    pub literal: String,
    /// The name's other CSL-JSON keys ("static-ordering", "comma-suffix",
    /// "parse-names"), kept with the name they belong to and written back
    /// to CSL-JSON. BibTeX and RIS have no place for them.
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Suffixes that follow a family name. "Filho" and "Neto" are not here:
/// in Portuguese they are part of the family name. Initials written
/// without dots, as Vancouver style does ("Smith, JR", "Lee, II"), look
/// like suffixes, so "JR" in capitals counts only with a dot, and a roman
/// numeral only where a given name is also there (`roman`).
fn is_suffix(word: &str, roman: bool) -> bool {
    let bare = word.trim_end_matches('.');
    let dotted = bare.len() < word.len();
    match bare {
        "Jr" | "Sr" | "Jnr" | "Snr" => true,
        "JR" | "SR" => dotted,
        "II" | "III" | "IV" => roman,
        _ => false,
    }
}

impl Name {
    /// A person's name from the given and family names, trimmed.
    pub fn new(given: &str, family: &str) -> Name {
        Name {
            family: family.trim().into(),
            given: given.trim().into(),
            ..Default::default()
        }
    }

    /// A name kept whole, as an organization's is, trimmed.
    pub fn literal(name: &str) -> Name {
        Name {
            literal: name.trim().into(),
            ..Default::default()
        }
    }

    /// The family name without particles, or the literal name: what a
    /// citation key starts with.
    pub fn family_or_literal(&self) -> &str {
        if self.literal.is_empty() {
            &self.family
        } else {
            &self.literal
        }
    }

    /// The name as people read it: "Ana Maria Silva", "Ludwig van
    /// Beethoven", "Martin Luther King, Jr.", or the institution's name.
    pub fn display(&self) -> String {
        if !self.literal.is_empty() {
            return self.literal.clone();
        }
        let mut out = [&self.given, &self.dropping, &self.particle, &self.family]
            .into_iter()
            .filter(|p| !p.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ");
        if !self.suffix.is_empty() {
            out.push_str(", ");
            out.push_str(&self.suffix);
        }
        out
    }

    /// Whether the name has no part at all.
    pub fn is_empty(&self) -> bool {
        self.family.is_empty()
            && self.given.is_empty()
            && self.particle.is_empty()
            && self.dropping.is_empty()
            && self.suffix.is_empty()
            && self.literal.is_empty()
    }

    /// Reads a name as people and exports write it:
    /// "Silva, Ana Maria", "Ana Maria da Silva", "van der Berg, J.",
    /// "Silva, Jr., Ana" (BibTeX's family, suffix, given), "King, Martin,
    /// Jr." (RIS's family, given, suffix), "Silva," (a family name alone).
    /// Lowercase words before the family name are its particle. A name with
    /// no space and no comma is taken as a family name alone.
    pub fn parse(s: &str) -> Name {
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if s.is_empty() {
            return Name::default();
        }
        let parts: Vec<&str> = s.split(',').map(str::trim).collect();
        let (given, family, suffix) = match parts.as_slice() {
            [family, x] if is_suffix(x, false) => {
                (String::new(), family.to_string(), x.to_string())
            }
            [family, given] => (given.to_string(), family.to_string(), String::new()),
            [family, given, suffix] if is_suffix(suffix, true) && !is_suffix(given, true) => {
                (given.to_string(), family.to_string(), suffix.to_string())
            }
            [family, suffix, given, ..] => {
                (given.to_string(), family.to_string(), suffix.to_string())
            }
            _ => {
                let mut words: Vec<&str> = s.split(' ').collect();
                let suffix = if words.len() > 2 && words.last().is_some_and(|w| is_suffix(w, true))
                {
                    words.pop().unwrap_or_default().to_string()
                } else {
                    String::new()
                };
                if words.len() == 1 {
                    (String::new(), words[0].to_string(), suffix)
                } else {
                    // A lowercase particle starts the family name ("da Silva",
                    // "van der Berg"); otherwise the family is the last word.
                    let start = words[1..]
                        .iter()
                        .position(|w| w.chars().next().is_some_and(char::is_lowercase))
                        .map(|i| i + 1)
                        .filter(|&i| i < words.len() - 1 || words.len() == 2)
                        .unwrap_or(words.len() - 1);
                    (words[..start].join(" "), words[start..].join(" "), suffix)
                }
            }
        };
        let (particle, family) = split_particle(&family);
        Name {
            family,
            given: given.trim().into(),
            particle,
            suffix: suffix.trim().into(),
            ..Default::default()
        }
    }

    /// "Family, Given" (or the literal name), the form BibTeX and RIS both
    /// read without guessing: "van der Berg, Jan", "King, Jr., Martin",
    /// "Platão," for a family name alone.
    pub fn sortable(&self) -> String {
        if !self.literal.is_empty() {
            return self.literal.clone();
        }
        let von = [self.dropping.as_str(), self.particle.as_str()]
            .iter()
            .filter(|p| !p.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        let family = if von.is_empty() {
            self.family.clone()
        } else {
            format!("{von} {}", self.family)
        };
        match (self.suffix.is_empty(), self.given.is_empty()) {
            (true, true) => format!("{family},"),
            (true, false) => format!("{family}, {}", self.given),
            (false, _) => format!("{family}, {}, {}", self.suffix, self.given)
                .trim_end()
                .to_string(),
        }
    }
}

/// "van der Berg" is the particle "van der" and the family "Berg". A
/// family name that is all lowercase ("hooks") keeps every word.
fn split_particle(family: &str) -> (String, String) {
    let words: Vec<&str> = family.split_whitespace().collect();
    let n = words
        .iter()
        .take_while(|w| w.chars().next().is_some_and(char::is_lowercase))
        .count();
    if n == 0 || n == words.len() {
        (String::new(), words.join(" "))
    } else {
        (words[..n].join(" "), words[n..].join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn von(given: &str, particle: &str, family: &str) -> Name {
        Name {
            particle: particle.into(),
            ..Name::new(given, family)
        }
    }

    #[test]
    fn the_shapes_names_come_in() {
        assert_eq!(
            Name::parse("Silva, Ana Maria"),
            Name::new("Ana Maria", "Silva")
        );
        assert_eq!(
            Name::parse("Ana Maria da Silva"),
            von("Ana Maria", "da", "Silva")
        );
        assert_eq!(
            Name::parse("Johannes van der Berg"),
            von("Johannes", "van der", "Berg")
        );
        assert_eq!(
            Name::parse("van der Berg, J."),
            von("J.", "van der", "Berg")
        );
        assert_eq!(Name::parse("  Wang  Li "), Name::new("Wang", "Li"));
        assert_eq!(Name::parse("Platão"), Name::new("", "Platão"));
        assert_eq!(Name::parse("bell hooks"), Name::new("bell", "hooks"));
        assert_eq!(Name::parse(""), Name::default());
    }

    #[test]
    fn suffixes_in_every_order_exports_use() {
        let king = Name {
            suffix: "Jr.".into(),
            ..Name::new("Martin", "King")
        };
        assert_eq!(Name::parse("King, Jr., Martin"), king, "BibTeX order");
        assert_eq!(Name::parse("King, Martin, Jr."), king, "RIS order");
        assert_eq!(Name::parse("Martin King Jr."), king);
        assert_eq!(
            Name::parse("King, Jr."),
            Name {
                suffix: "Jr.".into(),
                ..Name::new("", "King")
            },
            "a suffix is not a given name"
        );
        assert_eq!(
            Name::parse("Silva Filho, João"),
            Name::new("João", "Silva Filho"),
            "Filho is part of a Portuguese family name"
        );
    }

    #[test]
    fn sortable_form() {
        assert_eq!(Name::new("Ana", "Silva").sortable(), "Silva, Ana");
        assert_eq!(Name::literal("OMS").sortable(), "OMS");
        assert_eq!(Name::new("", "Platão").sortable(), "Platão,");
        assert_eq!(
            von("Jan", "van der", "Berg").sortable(),
            "van der Berg, Jan"
        );
    }

    #[test]
    fn the_sortable_form_reads_back_as_the_same_name() {
        for n in [
            Name::new("Ana", "Silva"),
            Name::new("", "Platão"),
            Name::new("", "Grupo Silva"),
            von("Jan", "van der", "Berg"),
            Name {
                suffix: "III".into(),
                ..Name::new("Ana", "Costa")
            },
            Name {
                suffix: "Jr.".into(),
                ..Name::new("", "King")
            },
        ] {
            assert_eq!(Name::parse(&n.sortable()), n, "{}", n.sortable());
        }
    }

    #[test]
    fn initials_without_dots_are_not_suffixes() {
        assert_eq!(Name::parse("Smith, JR"), Name::new("JR", "Smith"));
        assert_eq!(Name::parse("Lee, II"), Name::new("II", "Lee"));
        assert_eq!(Name::parse("JR Smith"), Name::new("JR", "Smith"));
        let n = Name::parse("JR Smith");
        assert_eq!(Name::parse(&n.sortable()), n);
        assert_eq!(
            Name::parse("Costa, Ana, III"),
            Name {
                suffix: "III".into(),
                ..Name::new("Ana", "Costa")
            }
        );
    }

    #[test]
    fn names_display_the_way_people_read_them() {
        assert_eq!(Name::parse("Silva, Ana Maria").display(), "Ana Maria Silva");
        assert_eq!(
            Name::parse("van Beethoven, Ludwig").display(),
            "Ludwig van Beethoven"
        );
        assert_eq!(
            Name::parse("King, Jr., Martin Luther").display(),
            "Martin Luther King, Jr."
        );
        assert_eq!(
            Name::literal("Grupo de Estudos").display(),
            "Grupo de Estudos"
        );
    }
}
