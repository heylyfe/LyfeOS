use packages::{CallControl, CancellationToken, CommandOutput, CommandRunner};
use packages_app::{read_this_pc, PcFile, State};
use std::io;

const EXPORT: &str = r#"{
  "$schema": "https://aka.ms/winget-packages.schema.2.0.json",
  "CreationDate": "2026-12-22T08:00:00.000-00:00",
  "Sources": [
    {
      "Packages": [
        { "PackageIdentifier": "Mozilla.Firefox", "InitialOverrideArguments": "/evil" },
        { "PackageIdentifier": "VideoLAN.VLC", "Version": "3.0.21" }
      ],
      "SourceDetails": { "Argument": "https://cdn.winget.microsoft.com/cache", "Identifier": "Microsoft.Winget.Source_8wekyb3d8bbwe", "Name": "winget", "Type": "Microsoft.PreIndexed.Package" }
    }
  ],
  "WinGetVersion": "1.11.400"
}"#;

/// Plays WinGet: refuses the Store when told to, and writes its export.
struct Winget {
    store_refused: bool,
    calls: Vec<Vec<String>>,
}

impl CommandRunner for Winget {
    fn run(
        &mut self,
        program: &str,
        args: &[String],
        _control: Option<&CallControl>,
    ) -> io::Result<CommandOutput> {
        assert_eq!(program, "winget");
        self.calls.push(args.to_vec());
        if self.store_refused && !args.contains(&"--source".to_string()) {
            return Ok(CommandOutput::new(
                false,
                Some(1),
                String::new(),
                String::new(),
            ));
        }
        std::fs::write(&args[2], EXPORT)?;
        let said = "  - \r\u{1b}[33mInstalled package is not available from any source: Old Game: Gold\u{1b}[0m\r\nExported package requires license agreement to install: VLC\r\nLe package installé n’est disponible dans aucune source : Pilote\r\n";
        Ok(CommandOutput::new(
            true,
            Some(0),
            said.into(),
            String::new(),
        ))
    }
}

fn read(store_refused: bool) -> (PcFile, bool, usize) {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("list.json");
    let mut winget = Winget {
        store_refused,
        calls: Vec::new(),
    };
    let (file, without_store) =
        read_this_pc(&mut winget, &temp, &CancellationToken::new()).unwrap();
    assert!(!temp.exists());
    let accepts = |arg: &String| arg.contains("accept");
    assert!(!winget.calls.iter().flatten().any(accepts));
    (file, without_store, winget.calls.len())
}

#[test]
fn the_file_keeps_what_winget_can_and_cannot_reinstall() {
    let (file, without_store, calls) = read(false);
    assert_eq!((without_store, calls), (false, 1));
    let again = PcFile::parse(&format!("\u{feff}{}", file.text())).unwrap();
    assert_eq!(again, file);
    assert_eq!(again.ids(), ["Mozilla.Firefox", "VideoLAN.VLC"]);
    assert_eq!(again.by_hand(), ["Old Game: Gold", "Pilote"]);
}

#[test]
fn without_store_terms_the_rest_is_still_listed() {
    let (file, without_store, calls) = read(true);
    assert_eq!((without_store, calls), (true, 2));
    assert_eq!(file.ids().len(), 2);
}

#[test]
fn a_fresh_pc_gets_only_what_it_lacks_and_no_installer_arguments() {
    let saved = read(false).0;
    let fresh = PcFile::parse(
        r#"{"Sources":[{"Packages":[{"PackageIdentifier":"videolan.vlc"}]}],"LyfeOS":{"ReinstallByHand":["pilote"]}}"#,
    )
    .unwrap();
    assert_eq!(
        saved.compare(&fresh),
        [
            ("Mozilla.Firefox", State::Missing),
            ("Old Game: Gold", State::ByHand),
            ("Pilote", State::OnThisPc),
            ("VideoLAN.VLC", State::OnThisPc),
        ]
    );
    let import = saved.missing(&fresh);
    assert_eq!(import["Sources"][0]["SourceDetails"]["Name"], "winget");
    assert_eq!(
        import["Sources"][0]["Packages"],
        serde_json::json!([{ "PackageIdentifier": "Mozilla.Firefox" }])
    );
    assert_eq!(saved.missing(&saved)["Sources"], serde_json::json!([]));
}

#[test]
fn other_files_are_refused() {
    for text in ["", "hello", "[]", "{\"Sources\": 3}"] {
        assert!(PcFile::parse(text).is_err(), "{text}");
    }
}
