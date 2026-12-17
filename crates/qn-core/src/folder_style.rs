//! A folder's icon and color, as the manifest keeps them.
//!
//! An icon is `set:name`, where the set is one of the open icon sets the
//! window carries and the name is that set's own (lower case, digits and
//! hyphens). A color is one of the palette's names, whose light and dark
//! shades the window owns, or a free `#rrggbb`. Anything else is refused
//! when set here and dropped when it arrives from another device, so a
//! value the window cannot draw is never stored.

/// The icon sets, by the prefix an icon id starts with.
pub const ICON_SETS: &[&str] = &["tabler", "phosphor", "lucide", "health"];

/// The palette's colors, by name.
pub const PALETTE: &[&str] = &[
    "red", "orange", "amber", "green", "teal", "blue", "indigo", "purple", "pink", "brown", "gray",
];

/// Longest icon id kept.
const MAX_ICON: usize = 80;

/// Whether `id` names an icon of a known set (`set:name`, lower-case
/// words joined by hyphens), short enough to keep.
pub fn valid_icon(id: &str) -> bool {
    let Some((set, name)) = id.split_once(':') else {
        return false;
    };
    id.len() <= MAX_ICON
        && ICON_SETS.contains(&set)
        && !name.is_empty()
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Whether `color` is one of the palette's names or a `#rrggbb` color.
pub fn valid_color(color: &str) -> bool {
    if PALETTE.contains(&color) {
        return true;
    }
    let b = color.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(u8::is_ascii_hexdigit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::ManifestFolder;
    use crate::{KdfParams, Workspace};

    fn ws(dir: &std::path::Path) -> Workspace {
        Workspace::create(dir, "senha-de-teste-longa", KdfParams::insecure_fast())
            .unwrap()
            .0
    }

    #[test]
    fn a_folder_s_style_is_checked_kept_and_taken_off() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let f = w.create_folder("Cardio", None).unwrap();
        assert!(
            w.set_folder_style(&f.id, Some("fontawesome:heart"), None)
                .is_err()
        );
        assert!(w.set_folder_style(&f.id, None, Some("crimson")).is_err());
        assert!(
            w.set_folder_style("nope", Some("tabler:heart"), None)
                .is_err()
        );
        let g = w
            .set_folder_style(&f.id, Some("health:heart-organ"), Some("#AABBCC"))
            .unwrap();
        assert_eq!(g.icon.as_deref(), Some("health:heart-organ"));
        assert_eq!(g.color.as_deref(), Some("#aabbcc"));
        assert_eq!(w.folders().unwrap(), vec![g.clone()]);
        // Renaming keeps the style.
        let r = w.rename_folder(&f.id, "Cardiologia").unwrap();
        assert_eq!((r.icon, r.color), (g.icon, g.color));
        let h = w.set_folder_style(&f.id, None, None).unwrap();
        assert_eq!((h.icon, h.color), (None, None));
    }

    #[test]
    fn a_folder_change_the_manifest_cannot_take_is_undone_here_too() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let top = w.create_folder("Clínica", None).unwrap();
        let f = w.create_folder("Cardio", None).unwrap();
        let styled = w
            .set_folder_style(&f.id, Some("tabler:heart"), Some("red"))
            .unwrap();
        w.store()
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_manifest BEFORE INSERT ON manifest_updates \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(
            w.set_folder_style(&f.id, Some("health:heart-organ"), Some("blue"))
                .is_err()
        );
        assert!(w.rename_folder(&f.id, "Cardiologia").is_err());
        assert!(w.move_folder(&f.id, Some(&top.id)).is_err());
        assert!(w.create_folder("Nunca chegou", None).is_err());
        let kept = |w: &Workspace| {
            let all = w.folders().unwrap();
            assert_eq!(all.len(), 2, "{all:?}");
            assert_eq!(all.iter().find(|x| x.id == f.id), Some(&styled));
        };
        kept(&w);
        w.store()
            .run_sql_for_tests("DROP TRIGGER fail_manifest")
            .unwrap();
        drop(w);
        let w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        kept(&w);
    }

    #[test]
    fn the_style_reaches_another_device_and_a_bad_one_is_dropped() {
        let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut a, mut b) = (ws(da.path()), ws(db.path()));
        let f = a.create_folder("Direito", None).unwrap();
        a.set_folder_style(&f.id, Some("tabler:gavel"), Some("indigo"))
            .unwrap();
        let bad = a.create_folder("Estranha", None).unwrap();
        a.manifest
            .change(|m| {
                m.put_folder(&ManifestFolder {
                    id: bad.id.clone(),
                    name: "Estranha".into(),
                    parent: None,
                    sort: 1,
                    icon: Some("tabler:x\"/><script>".into()),
                    color: Some("url(javascript:x)".into()),
                    sensitive: false,
                })
            })
            .unwrap();
        b.manifest
            .import(&a.manifest.export_all().unwrap())
            .unwrap();
        b.project_manifest().unwrap();
        let on_b = b.folders().unwrap();
        let direito = on_b.iter().find(|x| x.id == f.id).unwrap();
        assert_eq!(direito.icon.as_deref(), Some("tabler:gavel"));
        assert_eq!(direito.color.as_deref(), Some("indigo"));
        let estranha = on_b.iter().find(|x| x.id == bad.id).unwrap();
        assert_eq!(
            (estranha.icon.as_deref(), estranha.color.as_deref()),
            (None, None)
        );
    }

    #[test]
    fn only_icons_from_the_known_sets_with_plain_names() {
        for ok in [
            "tabler:stethoscope",
            "phosphor:heart",
            "lucide:book-open",
            "health:i-note-action",
            "tabler:a-b-2",
        ] {
            assert!(valid_icon(ok), "{ok}");
        }
        for bad in [
            "",
            "stethoscope",
            "fontawesome:heart",
            "tabler:",
            "tabler:Heart",
            "tabler:heart--x",
            "tabler:-heart",
            "tabler:heart-",
            "tabler:heart/../x",
            "tabler:heart\"><script>",
            "tabler:heart:extra",
            &format!("tabler:{}", "a".repeat(80)),
        ] {
            assert!(!valid_icon(bad), "{bad}");
        }
    }

    #[test]
    fn a_palette_name_or_a_six_digit_hex() {
        for ok in ["red", "gray", "#1a2B3c", "#000000"] {
            assert!(valid_color(ok), "{ok}");
        }
        for bad in [
            "",
            "Red",
            "crimson",
            "#fff",
            "#1a2b3cff",
            "1a2b3c",
            "#1a2b3g",
            "rgb(0,0,0)",
            "red;",
        ] {
            assert!(!valid_color(bad), "{bad}");
        }
    }
}
