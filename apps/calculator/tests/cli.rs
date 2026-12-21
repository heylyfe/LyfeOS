use std::process::Command;

#[test]
fn calculator_cli_evaluates_expressions_and_conversions() {
    let standard = Command::new(env!("CARGO_BIN_EXE_calculator"))
        .args(["0.1", "+", "0.2"])
        .output()
        .unwrap();
    assert!(standard.status.success());
    assert_eq!(String::from_utf8(standard.stdout).unwrap().trim(), "0.3");

    let scientific = Command::new(env!("CARGO_BIN_EXE_calculator"))
        .args(["sci", "sqrt(9)"])
        .output()
        .unwrap();
    assert!(scientific.status.success());
    assert_eq!(String::from_utf8(scientific.stdout).unwrap().trim(), "3");

    let prefixed = Command::new(env!("CARGO_BIN_EXE_calculator"))
        .args(["calc", "1+1"])
        .output()
        .unwrap();
    assert!(prefixed.status.success());
    assert_eq!(String::from_utf8(prefixed.stdout).unwrap().trim(), "2");

    let converted = Command::new(env!("CARGO_BIN_EXE_calculator"))
        .args(["convert", "length", "12", "in", "ft"])
        .output()
        .unwrap();
    assert!(converted.status.success());
    assert_eq!(String::from_utf8(converted.stdout).unwrap().trim(), "1");

    let programmer = Command::new(env!("CARGO_BIN_EXE_calculator"))
        .args(["prog", "--base", "bin", "0xF0", "&", "0b10110000"])
        .output()
        .unwrap();
    assert!(programmer.status.success());
    assert_eq!(
        String::from_utf8(programmer.stdout).unwrap().trim(),
        "0b10110000"
    );

    let invalid = Command::new(env!("CARGO_BIN_EXE_calculator"))
        .args(["1/0"])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
}
