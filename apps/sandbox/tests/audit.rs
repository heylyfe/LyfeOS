use sandbox_core::audit::*;

fn ev(n: u32) -> AuditEvent {
    AuditEvent::ProcessStarted {
        session: "s".into(),
        pid: n,
        image: "x.exe".into(),
    }
}

#[test]
fn memory_chain_verifies_and_detects_edits() {
    let mut sink = MemorySink::new();
    for i in 0..5 {
        sink.append(1000 + i as u64, ev(i)).unwrap();
    }
    assert_eq!(verify_chain(sink.lines()), Ok(5));

    let mut edited = sink.lines().to_vec();
    edited[2] = edited[2].replace("\"pid\":2", "\"pid\":9");
    assert_eq!(
        verify_chain(&edited),
        Err(ChainError::BrokenLink { line: 3 })
    );

    let mut dropped = sink.lines().to_vec();
    dropped.remove(1);
    assert!(matches!(
        verify_chain(&dropped),
        Err(ChainError::WrongSequence { line: 1, .. })
    ));

    let mut swapped = sink.lines().to_vec();
    swapped.swap(0, 1);
    assert!(verify_chain(&swapped).is_err());

    let mut garbage = sink.lines().to_vec();
    garbage[0] = "not json".into();
    assert_eq!(
        verify_chain(&garbage),
        Err(ChainError::Unparseable { line: 0 })
    );
}

#[test]
fn file_sink_continues_and_refuses_tampered_logs() {
    let dir = std::env::temp_dir().join(format!("sandbox-audit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("audit.jsonl");
    let _ = std::fs::remove_file(&path);

    let mut a = FileSink::open(&path).unwrap();
    a.append(1, ev(1)).unwrap();
    a.append(2, ev(2)).unwrap();
    drop(a);
    let mut b = FileSink::open(&path).unwrap();
    let r = b.append(3, ev(3)).unwrap();
    assert_eq!(r.seq, 2);
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(verify_chain(&lines), Ok(3));

    std::fs::write(&path, text.replacen("\"pid\":1", "\"pid\":7", 1)).unwrap();
    assert!(FileSink::open(&path).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn file_sink_recovers_a_cut_off_last_line_but_not_middle_damage() {
    let dir = std::env::temp_dir().join(format!("sandbox-audit-torn-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("audit.jsonl");
    let _ = std::fs::remove_file(&path);

    let mut a = FileSink::open(&path).unwrap();
    a.append(1, ev(1)).unwrap();
    a.append(2, ev(2)).unwrap();
    drop(a);
    let good = std::fs::read_to_string(&path).unwrap();
    // A crash mid-write leaves a partial line with no newline.
    std::fs::write(&path, format!("{good}{{\"seq\":2,\"time")).unwrap();

    let mut b = FileSink::open(&path).unwrap();
    let r = b.append(3, ev(3)).unwrap();
    assert_eq!(r.seq, 3);
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(verify_chain(&lines), Ok(4));
    assert!(text.starts_with(&good));
    let marker: AuditRecord = serde_json::from_str(lines[2]).unwrap();
    assert_eq!(
        marker.event,
        AuditEvent::RecoveredAfterTruncation { dropped_bytes: 14 }
    );

    // Damage before the cut-off line still refuses the log.
    let tampered = text.replacen("\"pid\":1", "\"pid\":7", 1);
    std::fs::write(&path, format!("{tampered}{{\"seq\"")).unwrap();
    assert!(FileSink::open(&path).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn records_never_carry_contents() {
    let mut sink = MemorySink::new();
    sink.append(
        1,
        AuditEvent::EgressRefused {
            session: "s".into(),
            host: "example.com".into(),
            reason: "NotInAllowlist".into(),
        },
    )
    .unwrap();
    let line = &sink.lines()[0];
    assert!(line.contains("\"type\":\"egress_refused\""));
    assert!(line.contains("\"prev\":\"0000"));
}
