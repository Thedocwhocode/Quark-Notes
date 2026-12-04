//! Rules for a new vault password, the same bar MedGap and Vaga Zero set
//! for their accounts (OWASP ASVS 2.1), adapted to a password that never
//! leaves the device:
//!
//! - at least 12 characters, any characters (spaces and accents included),
//!   no composition rules and no truncation;
//! - not made only of digits;
//! - not guessable: zxcvbn estimates how many guesses an attacker with the
//!   usual dictionaries needs, and anything below "safely unguessable"
//!   (score 3 of 4) is refused. It plays the part that the leaked-password
//!   check plays on those servers, offline: asking an online service would
//!   tell it something about a password that is meant to stay here.
//!
//! The rules apply only to new passwords (create, change, recover, link).
//! A vault made with an older, shorter password keeps opening.

use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

use crate::{CoreError, Result};

pub const MIN_PASSWORD_CHARS: usize = 12;
/// The KDF cost does not grow with the length, but the IPC and the meter do.
pub const MAX_PASSWORD_BYTES: usize = 1024;
/// zxcvbn score a new password needs (0 to 4).
pub const MIN_SCORE: u8 = 3;

/// Words that make a password easier to guess for this app and its users.
/// zxcvbn's dictionaries are English; these cover the obvious local ones.
const CONTEXT_WORDS: &[&str] = &[
    "quark",
    "notes",
    "quarknotes",
    "cofre",
    "senha",
    "minhasenha",
    "segredo",
    "brasil",
    "amor",
    "deus",
    "jesus",
    "familia",
    "flamengo",
    "corinthians",
    "palmeiras",
    "vasco",
    "gremio",
    "cruzeiro",
    "saopaulo",
    "santos",
];

/// Why a new password was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WeakPassword {
    TooShort,
    TooLong,
    OnlyDigits,
    /// Common, a known pattern (keyboard rows, repeats, dates) or close to one.
    Guessable,
}

impl std::fmt::Display for WeakPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            WeakPassword::TooShort => "the password needs at least 12 characters",
            WeakPassword::TooLong => "the password is too long",
            WeakPassword::OnlyDigits => "the password cannot be only digits",
            WeakPassword::Guessable => "the password is too easy to guess",
        })
    }
}

/// What the strength meter shows while the person types.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PasswordCheck {
    /// 0 (trivial) to 4 (very strong), zxcvbn's scale.
    pub score: u8,
    /// True when the password may be used for a vault.
    pub ok: bool,
    /// The first rule it breaks, if any.
    pub problem: Option<WeakPassword>,
    /// What makes it guessable, as a stable code the window translates
    /// (e.g. `"keyboard_rows"`), when zxcvbn can tell.
    pub hint: Option<&'static str>,
}

/// Grades a candidate password.
pub fn check_password(password: &str) -> PasswordCheck {
    // Grade what the vault protects: the key derivation applies NFKC, so a
    // fullwidth "ｐａｓｓｗｏｒｄ１２３４" is really "password1234".
    if password.len() > MAX_PASSWORD_BYTES {
        return PasswordCheck {
            score: 0,
            ok: false,
            problem: Some(WeakPassword::TooLong),
            hint: None,
        };
    }
    let normalized = zeroize::Zeroizing::new(password.nfkc().collect::<String>());
    let password = normalized.as_str();
    if password.len() > MAX_PASSWORD_BYTES {
        return PasswordCheck {
            score: 0,
            ok: false,
            problem: Some(WeakPassword::TooLong),
            hint: None,
        };
    }
    let entropy = zxcvbn::zxcvbn(password, CONTEXT_WORDS);
    let score = u8::from(entropy.score());
    let hint = entropy
        .feedback()
        .and_then(zxcvbn::feedback::Feedback::warning)
        .map(hint_code);
    let problem = if password.chars().count() < MIN_PASSWORD_CHARS {
        Some(WeakPassword::TooShort)
    } else if password.chars().all(|c| c.is_ascii_digit()) {
        Some(WeakPassword::OnlyDigits)
    } else if score < MIN_SCORE {
        Some(WeakPassword::Guessable)
    } else {
        None
    };
    PasswordCheck {
        score,
        ok: problem.is_none(),
        problem,
        hint,
    }
}

/// Refuses a password that breaks the rules.
pub(crate) fn require_strong(password: &str) -> Result<()> {
    match check_password(password).problem {
        None => Ok(()),
        Some(p) => Err(CoreError::WeakPassword(p)),
    }
}

/// The code the app translates for each of zxcvbn's warnings.
fn hint_code(w: zxcvbn::feedback::Warning) -> &'static str {
    use zxcvbn::feedback::Warning as W;
    match w {
        W::StraightRowsOfKeysAreEasyToGuess => "keyboard_rows",
        W::ShortKeyboardPatternsAreEasyToGuess => "keyboard_pattern",
        W::RepeatsLikeAaaAreEasyToGuess => "repeats",
        W::RepeatsLikeAbcAbcAreOnlySlightlyHarderToGuess => "repeated_chunk",
        W::ThisIsATop10Password | W::ThisIsATop100Password | W::ThisIsACommonPassword => {
            "common_password"
        }
        W::ThisIsSimilarToACommonlyUsedPassword => "similar_to_common",
        W::SequencesLikeAbcAreEasyToGuess => "sequence",
        W::RecentYearsAreEasyToGuess => "recent_years",
        W::AWordByItselfIsEasyToGuess => "single_word",
        W::DatesAreOftenEasyToGuess => "dates",
        W::NamesAndSurnamesByThemselvesAreEasyToGuess | W::CommonNamesAndSurnamesAreEasyToGuess => {
            "names"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_numeric_and_common_passwords_are_refused() {
        assert_eq!(
            check_password("curta").problem,
            Some(WeakPassword::TooShort)
        );
        assert_eq!(
            check_password("123456789012").problem,
            Some(WeakPassword::OnlyDigits)
        );
        for weak in [
            "password1234",
            "qwertyuiop12",
            "aaaaaaaaaaaa",
            "senhasenha12",
        ] {
            assert_eq!(
                check_password(weak).problem,
                Some(WeakPassword::Guessable),
                "{weak}"
            );
        }
        assert_eq!(
            check_password(&"x".repeat(MAX_PASSWORD_BYTES + 1)).problem,
            Some(WeakPassword::TooLong)
        );
    }

    #[test]
    fn a_weak_password_in_fullwidth_letters_is_still_weak() {
        // NFKC turns it into "password1234", which is what Argon2 sees.
        let c = check_password("ｐａｓｓｗｏｒｄ１２３４");
        assert_eq!(c.problem, Some(WeakPassword::Guessable), "{c:?}");
        assert_eq!(
            check_password("１２３４５６７８９０１２").problem,
            Some(WeakPassword::OnlyDigits)
        );
    }

    #[test]
    fn long_passphrases_pass_with_any_characters() {
        for strong in [
            "cavalo correto bateria grampo",
            "pão de queijo às três da tarde",
            "Tr3s-tigres-tristes-no-trigal",
        ] {
            let c = check_password(strong);
            assert!(c.ok, "{strong}: {c:?}");
            assert!(c.score >= MIN_SCORE);
        }
    }

    #[test]
    fn a_guessable_password_says_why_with_a_code() {
        let c = check_password("aaaaaaaaaaaa");
        assert!(!c.ok);
        assert!(c.hint == Some("repeats"), "{c:?}");
    }
}
