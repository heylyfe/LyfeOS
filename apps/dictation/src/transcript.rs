use lyfe_voice::core_contract::{Language, TranscriptionEvent};

pub const MAX_TRANSCRIPT_CHARS: usize = 4_096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranscriptOutcome {
    Text(String),
    Empty,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnicodeKeyEvent {
    pub unit: u16,
    pub pressed: bool,
}

pub fn validate_text(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("the transcript is empty".to_string());
    }
    if text.chars().count() > MAX_TRANSCRIPT_CHARS {
        return Err(format!(
            "the transcript exceeds {MAX_TRANSCRIPT_CHARS} characters; nothing was typed"
        ));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}'))
    {
        return Err(
            "the transcript contains a control or line-separator character; nothing was typed"
                .to_string(),
        );
    }
    Ok(text.to_string())
}

pub fn collect_transcript(
    events: &[TranscriptionEvent],
    session_id: u64,
    language: Language,
) -> Result<TranscriptOutcome, String> {
    let mut parts = Vec::new();
    for event in events {
        match event {
            TranscriptionEvent::Partial(_) => {}
            TranscriptionEvent::Final(result) => {
                if result.session_id != session_id || !result.is_final {
                    return Err("the worker returned a transcript for the wrong session".into());
                }
                if result.language != language {
                    return Err(format!(
                        "the worker returned {} instead of the requested {}; nothing was typed",
                        result.language.as_str(),
                        language.as_str()
                    ));
                }
                // Engines may break lines. A space is safe to type, Enter is not.
                let words: Vec<_> = result.text.split_whitespace().collect();
                if !words.is_empty() {
                    parts.push(validate_text(&words.join(" "))?);
                }
            }
            TranscriptionEvent::Cancelled {
                session_id: cancelled_session,
                ..
            } => {
                if *cancelled_session == session_id {
                    return Ok(TranscriptOutcome::Cancelled);
                }
                return Err("the worker cancelled a different session".into());
            }
            TranscriptionEvent::Error {
                session_id: error_session,
                category,
                message,
                ..
            } => {
                if *error_session != session_id {
                    return Err("the worker returned an error for a different session".into());
                }
                if category == "cancelled" {
                    return Ok(TranscriptOutcome::Cancelled);
                }
                return Err(format!("speech recognition failed ({category}): {message}"));
            }
        }
    }
    if parts.is_empty() {
        return Ok(TranscriptOutcome::Empty);
    }
    validate_text(&parts.join(" ")).map(TranscriptOutcome::Text)
}

pub fn unicode_key_events(text: &str) -> Result<Vec<UnicodeKeyEvent>, String> {
    let text = validate_text(text)?;
    let mut events = Vec::new();
    for unit in text.encode_utf16() {
        events.push(UnicodeKeyEvent {
            unit,
            pressed: true,
        });
        events.push(UnicodeKeyEvent {
            unit,
            pressed: false,
        });
    }
    Ok(events)
}

pub fn unicode_batches(events: &[UnicodeKeyEvent]) -> Vec<&[UnicodeKeyEvent]> {
    let mut batches = Vec::new();
    let mut offset = 0;
    while offset < events.len() {
        let mut end = (offset + 64).min(events.len());
        if end < events.len() && (0xD800..0xDC00).contains(&events[end - 2].unit) {
            end -= 2;
        }
        batches.push(&events[offset..end]);
        offset = end;
    }
    batches
}

#[cfg(test)]
mod tests {
    use super::*;
    use lyfe_voice::core_contract::TranscriptionResult;

    fn final_event(
        session_id: u64,
        segment_id: u64,
        text: &str,
        language: Language,
    ) -> TranscriptionEvent {
        TranscriptionEvent::Final(TranscriptionResult {
            session_id,
            segment_id,
            text: text.to_string(),
            language,
            language_confidence: None,
            is_final: true,
            start_ms: 0,
            end_ms: 100,
        })
    }

    #[test]
    fn english_and_french_text_are_preserved_without_translation() {
        for (text, language) in [
            ("Hello, world!", Language::English),
            ("Bonjour, ça va très bien — été", Language::French),
        ] {
            let events = vec![final_event(7, 1, text, language)];
            assert_eq!(
                collect_transcript(&events, 7, language).unwrap(),
                TranscriptOutcome::Text(text.to_string())
            );
        }
    }

    #[test]
    fn final_segments_are_joined_and_partials_are_not_typed() {
        let events = vec![
            TranscriptionEvent::Partial(TranscriptionResult {
                session_id: 7,
                segment_id: 1,
                text: "wrong".into(),
                language: Language::English,
                language_confidence: None,
                is_final: false,
                start_ms: 0,
                end_ms: 10,
            }),
            final_event(7, 1, "hello", Language::English),
            final_event(7, 2, "world", Language::English),
        ];
        assert_eq!(
            collect_transcript(&events, 7, Language::English).unwrap(),
            TranscriptOutcome::Text("hello world".into())
        );
    }

    #[test]
    fn line_breaks_become_spaces_and_empty_segments_are_skipped() {
        let events = vec![
            final_event(7, 1, "hello\nworld\t", Language::English),
            final_event(7, 2, " ", Language::English),
        ];
        assert_eq!(
            collect_transcript(&events, 7, Language::English).unwrap(),
            TranscriptOutcome::Text("hello world".into())
        );
    }

    #[test]
    fn wrong_language_session_and_errors_fail_closed() {
        let wrong_language = vec![final_event(7, 1, "bonjour", Language::French)];
        assert!(collect_transcript(&wrong_language, 7, Language::English).is_err());
        let wrong_session = vec![final_event(8, 1, "hello", Language::English)];
        assert!(collect_transcript(&wrong_session, 7, Language::English).is_err());
        let error = vec![TranscriptionEvent::Error {
            session_id: 7,
            segment_id: None,
            category: "asr".into(),
            message: "bad audio".into(),
        }];
        assert!(collect_transcript(&error, 7, Language::English).is_err());
    }

    #[test]
    fn enter_tab_and_other_controls_are_never_emitted() {
        for text in [
            "hello\nworld",
            "hello\rworld",
            "hello\tworld",
            "hello\u{2028}world",
        ] {
            assert!(validate_text(text).is_err());
            assert!(unicode_key_events(text).is_err());
        }
        let events = unicode_key_events("Aé").unwrap();
        assert_eq!(events.len(), 4);
        assert_eq!(
            events[0],
            UnicodeKeyEvent {
                unit: 0x41,
                pressed: true
            }
        );
        assert_eq!(
            events[1],
            UnicodeKeyEvent {
                unit: 0x41,
                pressed: false
            }
        );
        assert_eq!(
            events[2],
            UnicodeKeyEvent {
                unit: 0xE9,
                pressed: true
            }
        );
        assert_eq!(
            events[3],
            UnicodeKeyEvent {
                unit: 0xE9,
                pressed: false
            }
        );
        assert!(events
            .iter()
            .all(|event| event.unit != 0x0D && event.unit != 0x09));
    }

    #[test]
    fn unicode_batches_never_split_a_surrogate_pair() {
        let text = format!("{}😀b", "a".repeat(31));
        let events = unicode_key_events(&text).unwrap();
        let batches = unicode_batches(&events);
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].len(), 62);
        assert_eq!(batches[1].len(), 6);
        assert_eq!(batches[1][0].unit, 0xD83D);
        assert_eq!(batches[1][2].unit, 0xDE00);
        assert_eq!(
            batches.concat(),
            events,
            "batching changed the Unicode event sequence"
        );
    }

    #[test]
    fn cancellation_and_empty_audio_have_distinct_outcomes() {
        let cancelled = vec![TranscriptionEvent::Cancelled {
            session_id: 7,
            segment_id: 1,
        }];
        assert_eq!(
            collect_transcript(&cancelled, 7, Language::English).unwrap(),
            TranscriptOutcome::Cancelled
        );
        assert_eq!(
            collect_transcript(&[], 7, Language::English).unwrap(),
            TranscriptOutcome::Empty
        );
    }
}
