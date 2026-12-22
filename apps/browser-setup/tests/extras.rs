use browser_setup::{Change, EXTRAS};

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

#[test]
fn a_change_survives_the_trip_to_the_administrator_copy() {
    for off in [true, false] {
        let change = Change::new(off, EXTRAS);
        assert_eq!(Change::parse(&words(&change.args())), Ok(change.clone()));
        assert_eq!(change.extras().count(), EXTRAS.len());
    }
}

#[test]
fn the_administrator_copy_takes_known_names_only() {
    for args in [
        "",
        "off",
        "delete vpn",
        "off vpn HomepageLocation",
        "off VPN",
    ] {
        assert!(Change::parse(&words(args)).is_err(), "{args}");
    }
}

#[test]
fn an_extra_is_off_only_when_every_policy_says_so() {
    let reports = EXTRAS.iter().find(|extra| extra.id == "reports").unwrap();
    assert!(reports.is_off(|_| Some(0)));
    assert!(!reports.is_off(|policy| (policy == "BraveP3AEnabled").then_some(0)));
    let vpn = EXTRAS.iter().find(|extra| extra.id == "vpn").unwrap();
    assert!(!vpn.is_off(|_| Some(0)));
    assert!(!vpn.is_off(|_| None));
}

#[test]
fn no_two_extras_share_a_policy() {
    let mut names: Vec<_> = EXTRAS.iter().flat_map(|e| e.off).map(|p| p.0).collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count);
}
