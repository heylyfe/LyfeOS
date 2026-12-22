use daily_core::calculator_session::{CalculatorSession, SessionMode};
use daily_core::programmer::Base;
use rust_decimal::Decimal;

#[test]
fn keypad_memory_history_and_sign_are_headless() {
    let mut session = CalculatorSession::default();
    for key in ["1", "+", "2", "*", "3"] {
        session.push(key).unwrap();
    }
    assert_eq!(session.evaluate().unwrap(), "7");
    assert_eq!(session.history()[0].expression, "1+2*3");

    session.memory_add(false).unwrap();
    session.clear();
    session.push("2").unwrap();
    session.memory_add(true).unwrap();
    assert_eq!(session.memory(), Decimal::from(5));
    session.memory_recall().unwrap();
    assert_eq!(session.expression(), "5");

    session.toggle_sign();
    assert_eq!(session.expression(), "-(5)");
    session.toggle_sign();
    assert_eq!(session.expression(), "5");
    session.backspace();
    assert_eq!(session.expression(), "");

    session.recall(0).unwrap();
    assert_eq!(session.expression(), "1+2*3");
    session.set_mode(SessionMode::Scientific);
    session.clear();
    session.push("sqrt(9)").unwrap();
    assert_eq!(session.evaluate().unwrap(), "3");
}

#[test]
fn typed_unit_conversions_use_the_same_history() {
    let mut session = CalculatorSession::default();
    session.push("convert length 10 km mi").unwrap();
    assert_eq!(
        session.evaluate().unwrap(),
        "6.2137119223733396961743418436"
    );
    assert_eq!(session.history()[0].expression, "convert length 10 km mi");
    session.recall(0).unwrap();
    assert_eq!(session.expression(), "convert length 10 km mi");
    session.clear();
    session.push("convert currency 1 USD EUR").unwrap();
    assert!(session.evaluate().is_err());
}

#[test]
fn programmer_mode_preserves_history_and_formats_results() {
    let mut session = CalculatorSession::default();
    session.set_mode(SessionMode::Programmer);
    session.push("0xF0 & 0b10110000").unwrap();
    assert_eq!(session.evaluate().unwrap(), "0xB0");
    assert_eq!(session.last_result(), Some("0xB0"));
    session.cycle_base();
    assert_eq!(session.base(), Base::Decimal);
    assert_eq!(session.expression(), "176");
    assert_eq!(session.last_result(), Some("176"));
    assert_eq!(session.history()[0].result, "0xB0");
    session.memory_add(false).unwrap();
    session.clear();
    session.memory_recall().unwrap();
    assert_eq!(session.expression(), "176");
}

#[test]
fn input_and_history_are_bounded() {
    let mut session = CalculatorSession::default();
    assert!(session.push("1".repeat(257).as_str()).is_err());
    assert!(session.push("not ascii: 日本").is_err());
    for index in 0..40 {
        session.clear();
        session.push(&index.to_string()).unwrap();
        session.evaluate().unwrap();
    }
    assert_eq!(session.history().len(), 32);
    assert_eq!(session.history()[0].expression, "8");
    assert!(session.recall(32).is_err());
}

#[test]
fn scientific_uses_degrees_until_told_otherwise() {
    let mut session = CalculatorSession::default();
    session.set_mode(SessionMode::Scientific);
    session.push("sin(90)").unwrap();
    assert_eq!(session.evaluate().unwrap(), "1");
    session.set_degrees(false);
    session.clear();
    session.push("cos(pi)").unwrap();
    assert_eq!(session.evaluate().unwrap(), "-1");
}
