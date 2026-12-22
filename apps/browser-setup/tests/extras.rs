use browser_setup::{Change, EXTRAS};

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

#[test]
fn a_change_survives_the_trip_to_the_administrator_copy() {
    let change = Change::new((0..EXTRAS.len()).map(|index| (index, index % 2 == 0)));
    assert_eq!(Change::parse(&words(&change.args())), Ok(change.clone()));
    assert_eq!(change.extras().count(), EXTRAS.len());
    let mixed = Change::parse(&words("+vpn -leo")).unwrap();
    let mixed: Vec<_> = mixed.extras().map(|(extra, set)| (extra.id, set)).collect();
    assert_eq!(mixed, [("vpn", true), ("leo", false)]);
}

#[test]
fn the_administrator_copy_takes_known_names_only() {
    for args in ["", "vpn", "+", "+vpn HomepageLocation", "+vpn -Tor", "+VPN"] {
        assert!(Change::parse(&words(args)).is_err(), "{args}");
    }
}

#[test]
fn an_extra_is_set_only_when_every_policy_says_so() {
    let reports = EXTRAS.iter().find(|extra| extra.id == "reports").unwrap();
    assert!(reports.is_set(|_| Some(0)));
    assert!(!reports.is_set(|policy| (policy == "BraveP3AEnabled").then_some(0)));
    let vpn = EXTRAS.iter().find(|extra| extra.id == "vpn").unwrap();
    assert!(!vpn.is_set(|_| Some(0)));
    assert!(!vpn.is_set(|_| None));
}

#[test]
fn no_two_extras_share_a_policy() {
    let mut names: Vec<_> = EXTRAS
        .iter()
        .flat_map(|e| e.policies)
        .map(|p| p.0)
        .collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count);
}
