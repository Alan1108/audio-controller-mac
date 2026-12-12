//! Apply a gain to one app for 10 seconds via a process tap, then tear down.
//!   tap_probe <bundle-id> <gain>            (looks the app up via process::list_audio_apps)
//!   tap_probe --raw <obj_id[,obj_id..]> <gain>   (raw Core Audio process object ids)
//! Needs System Audio Recording permission for the host binary/app; this alters real audio.
use audio_core::tap::AppVolumeController;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (id, objs, gain): (String, Vec<u32>, f32) = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["--raw", ids, g] => (
            "raw".into(),
            ids.split(',').map(|s| s.parse().expect("object id")).collect(),
            g.parse().expect("gain"),
        ),
        [bundle, g] => {
            let apps = audio_core::process::list_audio_apps().expect("list_audio_apps");
            let app = apps.into_iter().find(|a| a.bundle_id == *bundle).unwrap_or_else(|| {
                eprintln!("app {bundle} not found among audio processes");
                std::process::exit(1)
            });
            (app.bundle_id, app.process_objects, g.parse().expect("gain"))
        }
        _ => {
            eprintln!("usage: tap_probe <bundle-id> <gain> | tap_probe --raw <id[,id]> <gain>");
            std::process::exit(2)
        }
    };
    let mut c = AppVolumeController::new();
    match c.set_gain(&id, &objs, gain) {
        Ok(()) => println!("gain {} applied to {id} ({objs:?}); holding 10s", c.gain(&id)),
        Err(e) => {
            eprintln!("set_gain failed: {e}");
            std::process::exit(1)
        }
    }
    std::thread::sleep(Duration::from_secs(10));
    c.shutdown();
    println!("torn down");
}
