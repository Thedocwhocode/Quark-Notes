//! A note's structured summary: kept beside the text, a new reading of the
//! same outline leaves the person's corrections, another outline replaces
//! it whole.

use qn_core::*;

const FAST: KdfParams = KdfParams::insecure_fast();
const PW: &str = "pão de queijo às três da tarde";

fn fresh() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    (dir, ws)
}

fn note(ws: &mut Workspace, text: &str) -> String {
    let n = ws.create_note(None, NoteKind::Doc).unwrap();
    ws.edit_note(
        &n.id,
        &[TextEdit {
            from: 0,
            to: 0,
            insert: text.into(),
        }],
    )
    .unwrap();
    n.id
}

fn field(key: &str, text: &str, page: u32, quote: &str) -> SummaryField {
    SummaryField {
        key: key.into(),
        text: text.into(),
        page: Some(page),
        quote: quote.into(),
        by_person: false,
    }
}

fn reading(outline: Outline, fields: Vec<SummaryField>) -> Summary {
    Summary { outline, fields }
}

#[test]
fn a_summary_is_kept_beside_the_text() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "My own notes on the trial.");
    assert_eq!(ws.summary(&id).unwrap(), None);

    let kept = ws
        .keep_summary(
            &id,
            &reading(
                Outline::Omrc,
                vec![
                    field(
                        "objective",
                        "Test early vasopressin",
                        1,
                        "to test early vasopressin",
                    ),
                    // A reader's claim that it was the person's is not taken.
                    SummaryField {
                        by_person: true,
                        ..field("results", "Lower mortality", 2, "mortality was lower")
                    },
                ],
            ),
        )
        .unwrap();
    assert_eq!(kept.fields.len(), 4);
    assert!(kept.fields.iter().all(|f| !f.by_person));
    assert_eq!(ws.summary(&id).unwrap(), Some(kept));
    assert_eq!(
        ws.read_note(&id).unwrap().body,
        "My own notes on the trial."
    );
}

#[test]
fn a_new_reading_keeps_what_the_person_corrected() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "notes");
    ws.keep_summary(
        &id,
        &reading(
            Outline::Pcc,
            vec![
                field("population", "Adults", 1, "adults aged 18"),
                field("concept", "Telehealth", 1, "telehealth"),
            ],
        ),
    )
    .unwrap();
    let corrected = ws
        .correct_summary(&id, "population", "Adults over 65 in rural areas")
        .unwrap();
    let pop = corrected.field("population").unwrap();
    assert!(pop.by_person);
    assert_eq!(pop.text, "Adults over 65 in rural areas");
    // Where the reading found it is still shown.
    assert_eq!(pop.page, Some(1));
    assert_eq!(pop.quote, "adults aged 18");

    // The person marks a field "not found": nothing left to point at.
    let cleared = ws.correct_summary(&id, "concept", "  ").unwrap();
    let concept = cleared.field("concept").unwrap();
    assert!(concept.by_person && !concept.found());
    assert_eq!((concept.page, concept.quote.as_str()), (None, ""));

    let again = ws
        .keep_summary(
            &id,
            &reading(
                Outline::Pcc,
                vec![
                    field("population", "Adults", 2, "adults"),
                    field("concept", "Telehealth again", 1, "telehealth"),
                    field("context", "Primary care", 3, "primary care"),
                ],
            ),
        )
        .unwrap();
    assert_eq!(
        again.field("population").unwrap().text,
        "Adults over 65 in rural areas"
    );
    assert!(!again.field("concept").unwrap().found());
    assert_eq!(again.field("context").unwrap().text, "Primary care");
    assert!(!again.field("context").unwrap().by_person);

    // Another outline starts over.
    let other = ws
        .keep_summary(
            &id,
            &reading(Outline::Omrc, vec![field("objective", "x y", 1, "x y")]),
        )
        .unwrap();
    assert_eq!(other.outline, Outline::Omrc);
    assert!(other.fields.iter().all(|f| !f.by_person));
    assert_eq!(ws.summary(&id).unwrap(), Some(other));
}

#[test]
fn a_correction_needs_a_summary_and_a_field_of_its_outline() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "notes");
    assert!(matches!(
        ws.correct_summary(&id, "objective", "x"),
        Err(CoreError::NotFound(_))
    ));
    ws.keep_summary(&id, &reading(Outline::Omrc, vec![]))
        .unwrap();
    assert!(matches!(
        ws.correct_summary(&id, "population", "x"),
        Err(CoreError::Invalid(_))
    ));
    let long = ws
        .correct_summary(&id, "method", &"m".repeat(5000))
        .unwrap();
    assert_eq!(
        long.field("method").unwrap().text.chars().count(),
        MAX_FIELD_TEXT
    );
}

#[test]
fn a_correction_on_another_device_survives_a_reading_made_here_meanwhile() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "notes");
    let first = reading(
        Outline::Pcc,
        vec![
            field("population", "Adults", 1, "adults aged 18"),
            field("concept", "Telehealth", 1, "telehealth"),
        ],
    );
    ws.keep_summary(&id, &first).unwrap();

    // Before the devices sync, the other one corrects the population and
    // this one reads the pages again; then the other one's change arrives.
    let other = NoteDoc::new(77).unwrap();
    let up = other
        .canvas_put(
            &mine_key(Outline::Pcc, "population"),
            r#"{"text":"Adults over 65 in rural areas"}"#,
        )
        .unwrap()
        .unwrap();
    ws.keep_summary(
        &id,
        &reading(
            Outline::Pcc,
            vec![
                field("population", "Adults", 2, "adults"),
                field("concept", "Telehealth visits", 1, "telehealth"),
                field("context", "Primary care", 3, "primary care"),
            ],
        ),
    )
    .unwrap();
    // A correction of another field here, too.
    ws.correct_summary(&id, "context", "Rural primary care")
        .unwrap();
    ws.import_update(&id, &up).unwrap();

    let s = ws.summary(&id).unwrap().unwrap();
    let pop = s.field("population").unwrap();
    assert!(pop.by_person);
    assert_eq!(pop.text, "Adults over 65 in rural areas");
    assert_eq!(pop.page, Some(2));
    assert_eq!(s.field("concept").unwrap().text, "Telehealth visits");
    assert_eq!(s.field("context").unwrap().text, "Rural primary care");
}

#[test]
fn a_correction_keeps_the_lines_the_person_wrote() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "notes");
    ws.keep_summary(&id, &reading(Outline::Omrc, vec![]))
        .unwrap();
    let s = ws
        .correct_summary(&id, "method", "  Randomised   trial.\r\n\n Four sites. ")
        .unwrap();
    assert_eq!(
        s.field("method").unwrap().text,
        "Randomised trial.\nFour sites."
    );
}
