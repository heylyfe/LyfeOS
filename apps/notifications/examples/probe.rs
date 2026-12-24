#[cfg(windows)]
fn main() {
    use windows::core::HSTRING;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::DateTime;
    use windows::UI::Notifications::*;
    let id = HSTRING::from("LyfeOS.Notifications");
    let n = ToastNotificationManager::CreateToastNotifierWithId(&id);
    println!("notifier {:?}", n.as_ref().err());
    let n = n.unwrap();
    println!("setting {:?}", n.Setting());
    let p = n.GetScheduledToastNotifications();
    println!("pending {:?}", p.as_ref().err());
    if let Ok(p) = p {
        println!("size {:?}", p.Size());
    }
    let xml = XmlDocument::new().unwrap();
    println!("load {:?}", xml.LoadXml(&HSTRING::from("<toast><visual><binding template='ToastGeneric'><text>hi</text></binding></visual></toast>")));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let at = DateTime { universal_time: (now + 600_000) * 10_000 + 11_644_473_600 * 10_000_000 };
    let t = ScheduledToastNotification::CreateScheduledToastNotification(&xml, at);
    println!("create {:?}", t.as_ref().err());
    let t = t.unwrap();
    println!("tag {:?}", t.SetTag(&HSTRING::from("s0")));
    println!("group {:?}", t.SetGroup(&HSTRING::from("clock")));
    println!("add {:?}", n.AddToSchedule(&t));
    match n.GetScheduledToastNotifications() {
        Ok(p) => {
            println!("size {:?}", p.Size());
            for i in 0..p.Size().unwrap_or(0) {
                let t = p.GetAt(i);
                println!("at {:?} group {:?}", t.as_ref().err(), t.as_ref().map(|t| t.Group()));
                if let Ok(t) = t {
                    println!("remove {:?}", n.RemoveFromSchedule(&t));
                }
            }
        }
        Err(e) => println!("pending2 {e:?}"),
    }
    let t = ToastNotification::CreateToastNotification(&xml).unwrap();
    println!("show {:?}", n.Show(&t));
}
#[cfg(not(windows))]
fn main() {}
