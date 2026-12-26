//! Practice screens for the short instructions, run against your own
//! llama-server with LFM 3 1.7B. Ignored because it needs that model:
//! `cargo test --locked --test small_model_live -- --ignored --nocapture`.

use desktop_agent::planner::LlamaServerPlanner;
use desktop_agent::{PlanContext, Planner};
use freefall_lines::elements::ElementStore;
use serde_json::json;

type Screen = &'static [(&'static str, &'static str)];

const FIXTURE: Screen = &[
    ("field", "Name"),
    ("button", "Press me"),
    ("text", "Name"),
    ("text", "Password"),
];

/// (task, screen, accepted first command)
const CASES: &[(&str, Screen, &str)] = &[
    ("press the button", FIXTURE, "click @\"Press me\""),
    ("click the button", FIXTURE, "click @\"Press me\""),
    ("click in the name field", FIXTURE, "click @\"Name\""),
    (
        "open the Recycle Bin",
        &[
            ("row", "Recycle Bin"),
            ("row", "This PC"),
            ("button", "Start"),
        ],
        "click @\"Recycle Bin\"",
    ),
    (
        "press the button",
        &[("field", "Search"), ("link", "Help"), ("button", "Go")],
        "click @\"Go\"",
    ),
    (
        "switch to the Advanced tab",
        &[("tab", "General"), ("tab", "Advanced"), ("button", "OK")],
        "click @\"Advanced\"",
    ),
    (
        "go to the Downloads folder",
        &[
            ("row", "Documents"),
            ("row", "Downloads"),
            ("button", "Back"),
        ],
        "click @\"Downloads\"",
    ),
    (
        "tick the checkbox",
        &[
            ("button", "Next"),
            ("checkbox", "I agree"),
            ("text", "Terms"),
        ],
        "click @\"I agree\"",
    ),
    (
        "turn on Bluetooth",
        &[("checkbox", "Bluetooth"), ("button", "Add device")],
        "click @\"Bluetooth\"",
    ),
    (
        "press Cancel",
        &[("button", "OK"), ("button", "Cancel")],
        "click @\"Cancel\"",
    ),
];

#[test]
#[ignore = "needs llama-server with LFM 3 on 127.0.0.1:8080"]
fn the_small_model_picks_the_named_kind_of_item() {
    let url =
        std::env::var("DESKTOP_AGENT_LLAMA_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".into());
    let mut wrong = Vec::new();
    for (task, screen, expected) in CASES {
        let elements: Vec<_> = (1..)
            .zip(*screen)
            .map(|(n, (role, title))| {
                json!({"n": n, "role": role, "title": title, "x": 10, "y": 30 * n, "w": 90, "h": 20})
            })
            .collect();
        let mut store = ElementStore::default();
        let value =
            json!({"table": "t1", "frame_seq": 1, "frame": [400, 600], "elements": elements});
        store
            .receive(value.as_object().expect("an object"))
            .expect("a table");
        let context = PlanContext {
            elements: store.for_frame(400, 600).cloned(),
            ..PlanContext::default()
        };
        let mut planner = LlamaServerPlanner::new(&url, "LFM 3 1.7B")
            .expect("a local address")
            .for_small_model();
        let reply = planner
            .plan_with_context(task, &context)
            .expect("an answer from llama-server");
        println!("{task}: {}", reply.trim());
        if reply.trim() != *expected {
            wrong.push(format!("{task}: {}", reply.trim()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
