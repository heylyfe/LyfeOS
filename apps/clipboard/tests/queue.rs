use clipboard_history::{ClipboardContent, PasteQueue};

fn text(value: &str) -> ClipboardContent {
    ClipboardContent::text(value)
}

#[test]
fn copies_are_pasted_in_the_order_they_were_made() {
    let mut queue = PasteQueue::default();
    queue.collect(&text("ignored: not collecting"));
    queue.collecting = true;
    for copy in ["one", "one", "two", "one"] {
        queue.collect(&text(copy));
    }
    let mut pasted = Vec::new();
    while let Some(next) = queue.next().cloned() {
        queue.done();
        // The paste itself is seen as a new copy.
        queue.collect(&next);
        pasted.push(next);
    }
    assert_eq!(pasted, [text("one"), text("two"), text("one")]);
}

#[test]
fn plain_text_drops_the_formatting() {
    let rich = ClipboardContent::rich_text("Hello".into(), b"{\\rtf1 {\\b Hello}}").unwrap();
    assert_eq!(rich.plain(), text("Hello"));
    let files = ClipboardContent::files(vec!["C:\\a.txt".into(), "C:\\b.txt".into()]);
    assert_eq!(files.plain(), text("C:\\a.txt\r\nC:\\b.txt"));
    let image = ClipboardContent::image(1, 1, &[0, 0, 0, 255]).unwrap();
    assert_eq!(image.plain(), image);
}
