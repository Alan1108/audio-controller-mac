//! Debug CLI: probe list | probe set-output <name> | probe set-input <name> | probe volume <0..1> | probe mute|unmute
use audio_core::*;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["list"] | [] => {
            for (label, scope) in [("Output", Scope::Output), ("Input", Scope::Input)] {
                println!("{label}:");
                for d in list_devices(scope)? {
                    let vol = volume(d.id, scope).map(|v| format!("{:.0}%", v * 100.0)).unwrap_or("-".into());
                    let mute = is_muted(d.id, scope).map(|m| if m { "muted" } else { "" }).unwrap_or("");
                    println!("  {} [{}] {} (id {}, vol {vol}) {mute}", if d.is_default { "*" } else { " " }, d.transport, d.name, d.id);
                }
            }
        }
        ["set-output", name] => set_default_device(Scope::Output, find_device(Scope::Output, name)?.id)?,
        ["set-input", name] => set_default_device(Scope::Input, find_device(Scope::Input, name)?.id)?,
        ["volume", v] => set_volume(default_device(Scope::Output)?, Scope::Output, v.parse().expect("0..1"))?,
        ["mute"] => set_muted(default_device(Scope::Output)?, Scope::Output, true)?,
        ["unmute"] => set_muted(default_device(Scope::Output)?, Scope::Output, false)?,
        _ => eprintln!("usage: probe list | set-output <name> | set-input <name> | volume <0..1> | mute | unmute"),
    }
    Ok(())
}
