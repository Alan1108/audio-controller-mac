//! Prints Core Audio events for 30s and the audio app list.
use audio_core::listener::subscribe;
use audio_core::process::list_audio_apps;
use std::time::Duration;

fn main() {
    println!("{:#?}", list_audio_apps());
    let _sub = subscribe(|e| println!("event: {e:?}")).expect("subscribe");
    std::thread::sleep(Duration::from_secs(30));
}
