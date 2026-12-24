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

/// Plays `winget upgrade` with a fixed answer.
struct Says(&'static str, Option<i32>);

impl CommandRunner for Says {
    fn run(
        &mut self,
        _: &str,
        args: &[String],
        _: Option<&CallControl>,
    ) -> io::Result<CommandOutput> {
        assert_eq!(args[0], "upgrade");
        assert!(
            !args.contains(&"--all".to_string()),
            "looking changes nothing"
        );
        let (code, said) = (self.1, self.0.into());
        Ok(CommandOutput::new(
            code == Some(0),
            code,
            said,
            String::new(),
        ))
    }
}

#[test]
fn updates_are_read_in_every_language() {
    let french = "   - \r\u{1b}[0mNom             ID               Version    Disponible\r
-----------------------------------------------------\r
Mozilla Firefox Mozilla.Firefox  139.0      140.0.1\r
Un très long n… Quelqu.Un.Très…  < 2.0      2.1\r
2 mises à niveau disponibles.\r
\r
Les packages suivants ont une mise à niveau mais nécessitent un ciblage explicite :\r
Nom             ID               Version    Disponible\r
-----------------------------------------------------\r
Discord         Discord.Discord  1.0        1.1\r
";
    let stop = CancellationToken::new();
    let found = packages_app::read_updates(&mut Says(french, Some(0)), &stop).unwrap();
    let seen: Vec<_> = found
        .iter()
        .map(|one| (&*one.name, &*one.id, &*one.from, &*one.to))
        .collect();
    assert_eq!(
        seen,
        [
            ("Mozilla Firefox", "Mozilla.Firefox", "139.0", "140.0.1"),
            ("Un très long n…", "Quelqu.Un.Très…", "< 2.0", "2.1"),
        ]
    );
    let none = "No installed package found matching input criteria.";
    let mut quiet = Says(none, Some(0x8A15_0014_u32 as i32));
    assert_eq!(packages_app::read_updates(&mut quiet, &stop), Ok(vec![]));
    assert!(packages_app::read_updates(&mut Says("", Some(1)), &stop).is_err());
}
