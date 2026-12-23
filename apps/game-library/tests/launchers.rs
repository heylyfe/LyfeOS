use game_library_core::launchers::*;
use game_library_core::{Cover, Source, Start};

fn address(start: &Start) -> &str {
    match start {
        Start::Address(address) => address,
        Start::Program { .. } => panic!("not an address"),
    }
}

fn program(start: &Start) -> (&str, &str, &str) {
    match start {
        Start::Program {
            exe,
            arguments,
            folder,
        } => (exe, arguments, folder),
        Start::Address(_) => panic!("not a program"),
    }
}

#[test]
fn steam_folders_are_read_in_the_new_and_the_old_form() {
    let new = r#""libraryfolders" { "0" { "path" "C:\\Steam" "apps" { "620" "1" } } "1" { "path" "D:\\SteamLibrary" } }"#;
    assert_eq!(steam_folders(new), [r"C:\Steam", r"D:\SteamLibrary"]);
    let old = r#""LibraryFolders" { "TimeNextStatsReport" "1" "1" "E:\\Games" }"#;
    assert_eq!(steam_folders(old), [r"E:\Games"]);
    assert!(steam_folders("rubbish").is_empty());
}

#[test]
fn a_steam_game_is_installed_and_no_tool() {
    let acf = |id: &str, name: &str, flags: &str| {
        format!(
            r#""AppState" {{ "appid" "{id}" "name" "{name}" "StateFlags" "{flags}" "installdir" "Portal 2" "LastPlayed" "0" }}"#
        )
    };
    let game = steam_game(&acf("620", "Portal™ 2", "1028"), r"D:\SteamLibrary").unwrap();
    assert_eq!(game.name, "Portal 2");
    assert_eq!(game.folder, r"D:\SteamLibrary\steamapps\common\Portal 2");
    assert_eq!(address(&game.start), "steam://rungameid/620");
    assert_eq!(game.last_played, None);
    for other in [
        acf("620", "Portal 2", "1026"),
        acf("228980", "Steamworks Common Redistributables", "4"),
        acf("1493710", "Proton Experimental", "4"),
        acf("620&x", "Portal 2", "4"),
    ] {
        assert_eq!(steam_game(&other, "D:"), None);
    }
}

#[test]
fn steam_times_come_from_the_users_file() {
    let text = r#""UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { "620" { "LastPlayed" "1766000000" "Playtime" "615" } "7" { } } } } } }"#;
    assert_eq!(steam_times(text), [(620, 1_766_000_000, 615), (7, 0, 0)]);
}

#[test]
fn steam_covers_are_tall_ones_only() {
    assert_eq!(steam_picture_rank("library_600x900.jpg", false), Some(0));
    assert_eq!(
        steam_picture_rank("library_600x900_french.jpg", false),
        Some(0)
    );
    assert_eq!(steam_picture_rank("library_capsule.jpg", false), Some(1));
    for other in [
        "library_hero.jpg",
        "logo.png",
        "header.jpg",
        "library_600x900",
    ] {
        assert_eq!(steam_picture_rank(other, false), None, "{other}");
    }
    assert_eq!(steam_picture_rank("library_hero.jpg", true), Some(0));
    assert_eq!(steam_picture_rank("library_hero_blur.jpg", true), None);
}

#[test]
fn epic_games_are_games_and_not_extras() {
    let item = |main: &str, kind: &str, incomplete: bool| {
        format!(
            r#"{{"DisplayName":"Hades","AppName":"Min","MainGameAppName":"{main}","CatalogNamespace":"a b","CatalogItemId":"c","InstallLocation":"D:\\Epic\\Hades","LaunchExecutable":"x64/Hades.exe","AppCategories":["{kind}"],"bIsIncompleteInstall":{incomplete}}}"#
        )
    };
    let game = epic_game(&item("Min", "games", false)).unwrap();
    assert_eq!(
        address(&game.start),
        "com.epicgames.launcher://apps/a%20b%3Ac%3AMin?action=launch&silent=true"
    );
    assert_eq!(game.exe.as_deref(), Some(r"D:\Epic\Hades\x64\Hades.exe"));
    assert_eq!(epic_game(&item("Other", "games", false)), None);
    assert_eq!(epic_game(&item("Min", "engines", false)), None);
    assert_eq!(epic_game(&item("Min", "games", true)), None);
    assert_eq!(epic_game("{}"), None);
}

#[test]
fn xbox_games_start_through_their_package() {
    let mut root = b"RGBX\x01\0\0\0".to_vec();
    root.extend("XboxGames\0".encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(gaming_root(&root), ["XboxGames"]);
    assert!(gaming_root(b"RG").is_empty());

    let manifest = r#"<Package><Identity Name="Micro.Forza" Publisher="CN=A &amp; B" /><Properties><DisplayName>ms-resource:x</DisplayName></Properties><Applications><Application Id="Game"/></Applications></Package>"#;
    let config = r#"<Game><ExecutableList><Executable Name="Forza.exe" Id="Game"/></ExecutableList><ShellVisuals DefaultDisplayName="Forza Horizon 5" Square480x480Logo="Big.png"/></Game>"#;
    let family = |name: &str, publisher: &str| {
        assert_eq!(publisher, "CN=A & B");
        Some(format!("{name}_abc"))
    };
    let folder = r"D:\XboxGames\Forza\Content";
    let game = xbox_game(manifest, config, folder, family).unwrap();
    assert_eq!(game.name, "Forza Horizon 5");
    assert_eq!(
        address(&game.start),
        r"shell:AppsFolder\Micro.Forza_abc!Game"
    );
    assert_eq!(game.cover, Cover::Square(format!(r"{folder}\Big.png")));
    assert_eq!(game.exe, Some(format!(r"{folder}\Forza.exe")));
    // Without a real name, the folder's.
    let game = xbox_game(manifest, "", folder, family).unwrap();
    assert_eq!(game.name, "Forza");
}

#[test]
fn gog_games_start_by_themselves() {
    let value = |name: &str| {
        let text = match name {
            "gameName" => "Cyberpunk 2077",
            "path" => r"D:\GOG\Cyberpunk",
            "exe" => r"D:\GOG\Cyberpunk\bin\game.exe",
            _ => return None,
        };
        Some(text.to_owned())
    };
    let game = gog_game("1423049311", value).unwrap();
    assert_eq!(
        program(&game.start),
        (
            r"D:\GOG\Cyberpunk\bin\game.exe",
            "",
            r"D:\GOG\Cyberpunk\bin"
        )
    );
    let extra = |name: &str| {
        (name == "dependsOn")
            .then(|| "1".to_owned())
            .or(value(name))
    };
    assert_eq!(gog_game("2", extra), None);
}

#[test]
fn ea_games_start_with_their_own_program() {
    let xml = r#"<DiPManifest><contentIDs><contentID>1026023</contentID></contentIDs>
<gameTitles><gameTitle locale="de_DE">Falsch</gameTitle><gameTitle locale="en_US">Battlefield™ V</gameTitle></gameTitles>
<runtime><launcher uid="1"><name locale="en_US">Trial</name><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Battlefield V\Install Dir]bfvTrial.exe</filePath><trial>1</trial></launcher>
<launcher uid="2"><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Battlefield V\Install Dir]bfv.exe</filePath><trial>0</trial></launcher></runtime></DiPManifest>"#;
    let game = ea_game(xml, r"D:\EA\Battlefield V\").unwrap();
    assert_eq!(game.name, "Battlefield V");
    assert_eq!(game.exe.as_deref(), Some(r"D:\EA\Battlefield V\bfv.exe"));
    assert_eq!(game.key, "ea:1026023");
}

#[test]
fn riot_games_start_through_the_riot_client() {
    let client =
        riot_client(r#"{"rc_default":"C:/Riot Games/Riot Client/RiotClientServices.exe"}"#);
    let client = client.unwrap();
    let text = "product_install_full_path: \"D:/Riot Games/VALORANT/live\"\nx: 1\n";
    let game = riot_game("valorant.live.product_settings.yaml", text, &client).unwrap();
    assert_eq!(game.folder, r"D:\Riot Games\VALORANT\live");
    assert_eq!(
        program(&game.start),
        (
            r"C:\Riot Games\Riot Client\RiotClientServices.exe",
            "--launch-product=valorant --launch-patchline=live",
            ""
        )
    );
    let test = riot_game("valorant.pbe.product_settings.yaml", text, &client).unwrap();
    assert_eq!(test.name, "VALORANT (pbe)");
    for other in [
        "Riot Client..product_settings.yaml",
        "valorant.a b.product_settings.yaml",
    ] {
        assert_eq!(riot_game(other, text, &client), None);
    }
}

#[test]
fn some_launchers_are_known_by_how_their_games_are_removed() {
    let app = |key: &str, name: &str, folder: &str, remove: &str| Installed {
        key: key.into(),
        name: name.into(),
        folder: folder.into(),
        remove: remove.into(),
    };
    let all = [
        app(
            "Battle.net",
            "Battle.net",
            r"C:\Battle.net",
            r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=battle.net --displayname="Battle.net""#,
        ),
        app(
            "Diablo IV",
            "Diablo IV",
            r"D:\Diablo IV",
            r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=fenris --displayname="Diablo IV""#,
        ),
        app(
            "Diablo IV",
            "Diablo IV",
            r"D:\Diablo IV",
            r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=fen --displayname="Diablo IV""#,
        ),
        app(
            "{1}",
            "Grand Theft Auto V",
            r"D:\GTAV\",
            r#""C:\Program Files\Rockstar Games\Launcher\Launcher.exe" -enableFullMode -uninstall=gta5"#,
        ),
        app(
            "AmazonGames/Fallout",
            "Fallout",
            r"D:\Amazon\Fallout",
            r#""C:\Amazon Games\App\Amazon Game Remover.exe" -m Game -p 1a-2b"#,
        ),
        app("VLC", "VLC", r"C:\VLC", r"C:\VLC\uninstall.exe"),
    ];
    let found: Vec<_> = all.iter().map(|app| installed_game(app, &all)).collect();
    assert!(found[0].is_none() && found[5].is_none());
    let arguments = |index: usize| {
        let game: &game_library_core::Game = found[index].as_ref().unwrap();
        program(&game.start).1.to_owned()
    };
    assert_eq!(arguments(1), "--game=fenris");
    assert_eq!(arguments(2), "--exec=\"launch Fen\"");
    assert_eq!(arguments(3), "-launchTitleInFolder \"D:\\GTAV\"");
    let amazon = found[4].as_ref().unwrap();
    assert_eq!(amazon.source, Source::Amazon);
    assert_eq!(address(&amazon.start), "amazon-games://play/1a-2b");
}

#[test]
fn a_ubisoft_number_is_a_number() {
    let game = ubisoft_game("635", r"D:\Ubisoft\Rainbow Six Siege\", None).unwrap();
    assert_eq!(game.name, "Rainbow Six Siege");
    assert_eq!(address(&game.start), "uplay://launch/635/0");
    assert_eq!(ubisoft_game("6/../x", "D:", None), None);
}

#[test]
fn helpers_are_not_the_game() {
    assert!(can_be_the_game(r"D:\x\bf6.exe"));
    for other in [
        "UnityCrashHandler64.exe",
        "unins000.exe",
        "EasyAntiCheat_EOS.exe",
        "a.dll",
    ] {
        assert!(!can_be_the_game(other), "{other}");
    }
}

#[test]
fn epic_pictures_come_from_epic_only() {
    assert_eq!(from_base64("SGFkZXM=").as_deref(), Some(&b"Hades"[..]));
    assert_eq!(from_base64("a b"), None);
    let list = |host: &str| {
        format!(
            r#"[{{"keyImages":5}},{{"releaseInfo":[{{"appId":"Min"}}],"keyImages":[{{"type":"DieselGameBoxTall","url":"https://{host}/a.jpg"}}]}}]"#
        )
    };
    let good = epic_pictures(&list("cdn1.epicgames.com"), "epic:Min");
    assert_eq!(good.0.as_deref(), Some("https://cdn1.epicgames.com/a.jpg"));
    assert_eq!(good.1, None);
    for host in ["evil.com/.epicgames.com", "x@evil.com", "notepicgames.com"] {
        assert_eq!(
            epic_pictures(&list(host), "epic:Min"),
            (None, None),
            "{host}"
        );
    }
    assert_eq!(
        epic_pictures(&list("cdn1.epicgames.com"), "epic:Other").0,
        None
    );
}

#[test]
fn a_package_family_ends_in_its_publishers_mark() {
    // SHA-256 of Microsoft's publisher in UTF-16, first eight bytes.
    let mut hash = [0; 32];
    hash[..8].copy_from_slice(&0x471D_3F2C_6D42_D7C7_u64.to_be_bytes());
    assert_eq!(
        family_name("Microsoft.GamingApp", &hash),
        "Microsoft.GamingApp_8wekyb3d8bbwe"
    );
}
