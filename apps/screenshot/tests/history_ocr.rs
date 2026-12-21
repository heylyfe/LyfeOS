use screenshot::{
    decode_png, prepare_ocr_frame, recognize_and_copy, validate_ocr_text, CaptureHistory,
    ClipboardBackend, ClipboardError, FakeClipboard, FakeOcr, Frame, HistoryError, OcrError,
    RetryPolicy, CAPTURE_HISTORY_LIMIT, CAPTURE_HISTORY_MEMORY_BUDGET, MAX_OCR_TEXT_BYTES,
};
use std::time::Duration;

fn frame(value: u8) -> Frame {
    Frame::packed_bgra(2, 2, vec![value; 2 * 2 * 4]).unwrap()
}

#[test]
fn png_round_trip_and_packed_bgra_preserve_pixels_without_stride_padding() {
    let pixels = vec![
        1, 2, 3, 4, 5, 6, 7, 8, 90, 91, 92, 93, 9, 10, 11, 12, 13, 14, 15, 16, 94, 95, 96, 97,
    ];
    let frame = Frame::new(2, 2, 12, pixels).unwrap();
    assert_eq!(
        frame.to_packed_bgra(),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
    );
    let decoded = decode_png(&frame.encode_png().unwrap()).unwrap();
    assert_eq!(decoded.to_rgba(), frame.to_rgba());
    assert!(decode_png(b"not a png").is_err());
}

#[test]
fn history_keeps_the_newest_twenty_and_recovers_the_previous_payload() {
    let mut history = CaptureHistory::default();
    for value in 0..25 {
        history.push_frame(&frame(value)).unwrap();
    }
    assert_eq!(history.len(), CAPTURE_HISTORY_LIMIT);
    assert!(history.memory_bytes() <= CAPTURE_HISTORY_MEMORY_BUDGET);
    assert_eq!(history.entries().count(), 20);
    assert_eq!(
        history
            .entries()
            .last()
            .unwrap()
            .to_payload()
            .unwrap()
            .frame()
            .pixel(0, 0)
            .unwrap()[0],
        5
    );
    let previous = history.previous_payload().unwrap().unwrap();
    assert_eq!(previous.frame().pixel(0, 0).unwrap()[0], 24);
    assert_eq!(history.previous().unwrap().thumbnail().width(), 2);
    assert_eq!(history.len(), 20);
}

#[test]
fn history_recopy_walks_backward_stops_at_oldest_and_resets_on_a_new_capture() {
    let mut history = CaptureHistory::default();
    assert!(history.recopy_payload().unwrap().is_none());
    history.mark_recopied();
    for value in 1..=3 {
        history.push_frame(&frame(value)).unwrap();
    }
    for expected in [3, 2, 1, 1] {
        let payload = history.recopy_payload().unwrap().unwrap();
        assert_eq!(payload.frame().pixel(0, 0).unwrap()[0], expected);
        history.mark_recopied();
    }
    history.push_frame(&frame(4)).unwrap();
    let payload = history.recopy_payload().unwrap().unwrap();
    assert_eq!(payload.frame().pixel(0, 0).unwrap()[0], 4);
    assert_eq!(history.len(), 4);
}

#[test]
fn history_evicts_oldest_entries_at_the_byte_budget_and_rejects_oversized_entries() {
    let mut history = CaptureHistory::with_limits(20, 1024);
    for value in 0..20 {
        let frame = Frame::packed_bgra(8, 8, vec![value; 8 * 8 * 4]).unwrap();
        history.push_frame(&frame).unwrap();
        assert!(history.memory_bytes() <= 1024);
    }
    assert!(history.len() < 20);
    assert_eq!(
        history
            .previous_payload()
            .unwrap()
            .unwrap()
            .frame()
            .pixel(0, 0)
            .unwrap()[0],
        19
    );

    let mut tiny = CaptureHistory::with_limits(20, 1);
    assert!(matches!(
        tiny.push_frame(&frame(1)),
        Err(HistoryError::EntryTooLarge { budget: 1, .. })
    ));
    assert!(tiny.is_empty());
}

#[test]
fn ocr_copies_unicode_text_without_creating_an_image_payload() {
    let mut clipboard = FakeClipboard::default();
    let mut ocr = FakeOcr::new("hello\nworld \u{2603}");
    let copied = recognize_and_copy(
        &mut clipboard,
        &mut ocr,
        &frame(7),
        RetryPolicy::default(),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(copied.text, "hello\nworld \u{2603}");
    assert_eq!(copied.clipboard_attempts, 1);
    assert_eq!(clipboard.texts, vec!["hello\nworld \u{2603}"]);
    assert!(clipboard.writes.is_empty());
    assert!(clipboard.payload.is_none());
    assert_eq!(ocr.calls, 1);
}

#[test]
fn ocr_retries_a_locked_text_clipboard_with_bounded_backoff() {
    let mut clipboard = FakeClipboard::default();
    clipboard.fail_next(ClipboardError::Locked);
    clipboard.fail_next(ClipboardError::Locked);
    let mut ocr = FakeOcr::new("text");
    let mut sleeps = Vec::new();
    let policy = RetryPolicy {
        attempts: 4,
        initial_delay: Duration::from_millis(5),
        maximum_delay: Duration::from_millis(40),
    };
    let copied = recognize_and_copy(
        &mut clipboard,
        &mut ocr,
        &frame(1),
        policy,
        &mut |duration| sleeps.push(duration),
    )
    .unwrap();
    assert_eq!(copied.clipboard_attempts, 3);
    assert_eq!(
        sleeps,
        vec![Duration::from_millis(5), Duration::from_millis(10)]
    );
}

#[test]
fn ocr_failures_and_invalid_text_leave_the_clipboard_untouched() {
    let mut clipboard = FakeClipboard::default();
    clipboard
        .write(&screenshot::ClipboardPayload::new(frame(3)).unwrap(), true)
        .unwrap();
    let mut ocr = FakeOcr::default();
    assert_eq!(
        recognize_and_copy(
            &mut clipboard,
            &mut ocr,
            &frame(1),
            RetryPolicy::default(),
            &mut |_| {},
        ),
        Err(OcrError::NoText)
    );
    assert!(clipboard.payload.is_some());
    assert!(clipboard.texts.is_empty());

    ocr.fail_next(OcrError::Backend("no recognizer language".to_owned()));
    assert!(matches!(
        recognize_and_copy(
            &mut clipboard,
            &mut ocr,
            &frame(1),
            RetryPolicy::default(),
            &mut |_| {},
        ),
        Err(OcrError::Backend(_))
    ));
    assert!(clipboard.payload.is_some());
    assert!(validate_ocr_text("a\0b").is_err());
    assert!(validate_ocr_text(&"x".repeat(MAX_OCR_TEXT_BYTES + 1)).is_err());
}

#[test]
fn ocr_preparation_bounds_dimensions_and_rejects_a_zero_limit() {
    let frame = Frame::packed_bgra(4, 2, vec![255; 4 * 2 * 4]).unwrap();
    let prepared = prepare_ocr_frame(&frame, 2).unwrap();
    assert_eq!((prepared.width(), prepared.height()), (2, 1));
    assert_eq!(prepared.stride(), 2 * 4);
    assert!(prepare_ocr_frame(&frame, 0).is_err());
    assert_eq!(prepare_ocr_frame(&frame, 4).unwrap(), frame);
}
