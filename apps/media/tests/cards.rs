use media::cards::{default_note, save, Line};

fn words(text: &str) -> Vec<String> {
    Line::new(text).words().map(str::to_owned).collect()
}

#[test]
fn a_line_becomes_words_and_a_gap() {
    let line = Line::new("<i>- L'eau est\nfroide, l'eau !</i>");
    assert_eq!(
        line.words().collect::<Vec<_>>(),
        ["L'eau", "est", "froide", "l'eau"]
    );
    assert_eq!(line.card(2).unwrap(), "- L'eau est ____, l'eau ! :: froide");
    assert!(line.card(9).is_err());
    assert_eq!(
        words("{\\an8}It's a well-known one-- 1 < 2"),
        ["It's", "a", "well-known", "one", "1", "2"]
    );
    assert!(Line::new("Attention !").card(0).is_err());
    assert_eq!(words("♪ …"), [] as [&str; 0]);
    let odd = Line::new("std::env is here");
    assert_eq!(odd.card(0).unwrap(), "____:env is here :: std");
}

#[test]
fn japanese_is_split_where_the_writing_changes() {
    assert_eq!(
        words("今日は学校に行きます。コーヒー飲む？"),
        ["今日は", "学校に", "行きます", "コーヒー", "飲む"]
    );
}

#[test]
fn cards_are_added_to_the_end_of_the_note_once() {
    let home = std::env::temp_dir().join(format!("lyfeos-media-cards-{}", std::process::id()));
    let note = default_note(&home);
    assert!(save(&note, "a ____ :: b").unwrap());
    assert!(!save(&note, "a ____ :: b").unwrap());
    let text = std::fs::read_to_string(&note).unwrap();
    assert_eq!(text, "#flashcards\n\na ____ :: b\n");
    // The person wrote in it, without a line end.
    std::fs::write(&note, format!("{text}mine")).unwrap();
    assert!(save(&note, "c ____ :: d").unwrap());
    let text = std::fs::read_to_string(&note).unwrap();
    assert_eq!(text, "#flashcards\n\na ____ :: b\nmine\nc ____ :: d\n");
    std::fs::remove_dir_all(home).unwrap();
}
