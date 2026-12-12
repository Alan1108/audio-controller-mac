//! Audio-producing processes, grouped per owning app.
use crate::error::Result;
use crate::prop::{self, addr, SCOPE_GLOBAL, SYSTEM_OBJECT};
use objc2_core_audio::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct AudioApp {
    /// Bundle id of the owning app, e.g. "com.spotify.client" (helpers grouped under their parent app).
    pub bundle_id: String,
    /// Main process pid (used by the UI to look up name/icon via NSRunningApplication).
    pub pid: i32,
    /// Core Audio process object ids of every process in the group (what a tap needs).
    pub process_objects: Vec<u32>,
    /// True if currently outputting audio.
    pub running_output: bool,
    /// True if currently capturing audio (microphone in use), e.g. during a call.
    pub running_input: bool,
}

/// `(process object id, pid, bundle id, running_output, running_input)`
pub type RawProcess = (u32, i32, String, bool, bool);

/// All processes Core Audio knows about that have/ had audio output, grouped per app.
pub fn list_audio_apps() -> Result<Vec<AudioApp>> {
    let objs: Vec<u32> = prop::get_vec(SYSTEM_OBJECT, addr(kAudioHardwarePropertyProcessObjectList, SCOPE_GLOBAL, 0))?;
    let me = std::process::id() as i32;
    let mut procs = Vec::new();
    for o in objs {
        let Ok(pid) = prop::get::<i32>(o, addr(kAudioProcessPropertyPID, SCOPE_GLOBAL, 0)) else { continue };
        if pid == me {
            continue;
        }
        let bundle = prop::get_string(o, addr(kAudioProcessPropertyBundleID, SCOPE_GLOBAL, 0)).unwrap_or_default();
        let running = prop::get::<u32>(o, addr(kAudioProcessPropertyIsRunningOutput, SCOPE_GLOBAL, 0)).map(|v| v != 0).unwrap_or(false);
        let capturing = prop::get::<u32>(o, addr(kAudioProcessPropertyIsRunningInput, SCOPE_GLOBAL, 0)).map(|v| v != 0).unwrap_or(false);
        procs.push((o, pid, bundle, running, capturing));
    }
    Ok(group_processes(procs))
}

/// Map a process bundle id to its group (parent app) id.
///
/// Heuristic: WebKit helper processes (`com.apple.WebKit.*`) belong to Safari when Safari is among
/// the processes; otherwise a ".helper" / ".Helper" component (e.g. `com.google.Chrome.helper.Renderer`,
/// `com.foo.App.helper`) and everything after it is stripped.
fn group_id(bundle: &str, safari_present: bool) -> String {
    if safari_present && bundle.starts_with("com.apple.WebKit.") {
        return "com.apple.Safari".to_string();
    }
    let parts: Vec<&str> = bundle.split('.').collect();
    if let Some(i) = parts.iter().skip(1).position(|p| p.eq_ignore_ascii_case("helper")) {
        return parts[..i + 1].join(".");
    }
    bundle.to_string()
}

/// Group `(object_id, pid, bundle_id, running_output)` tuples into apps. Empty bundle ids are skipped.
/// The group's pid is that of the member whose bundle id equals the group id, else the member with
/// the shortest bundle id, else the first. Sorted: running_output first, then bundle id.
pub fn group_processes(procs: Vec<RawProcess>) -> Vec<AudioApp> {
    let safari = procs.iter().any(|p| p.2 == "com.apple.Safari");
    let mut groups: BTreeMap<String, Vec<RawProcess>> = BTreeMap::new();
    for p in procs.into_iter().filter(|p| !p.2.is_empty()) {
        groups.entry(group_id(&p.2, safari)).or_default().push(p);
    }
    let mut out: Vec<AudioApp> = groups
        .into_iter()
        .map(|(id, members)| {
            let main = members
                .iter()
                .find(|m| m.2 == id)
                .or_else(|| members.iter().min_by_key(|m| m.2.len()))
                .unwrap();
            AudioApp {
                pid: main.1,
                process_objects: members.iter().map(|m| m.0).collect(),
                running_output: members.iter().any(|m| m.3),
                running_input: members.iter().any(|m| m.4),
                bundle_id: id,
            }
        })
        .collect();
    out.sort_by(|a, b| b.running_output.cmp(&a.running_output).then_with(|| a.bundle_id.cmp(&b.bundle_id)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(o: u32, p: i32, b: &str, r: bool) -> RawProcess {
        (o, p, b.to_string(), r, false)
    }

    #[test]
    fn groups_helpers() {
        let apps = group_processes(vec![
            t(1, 10, "com.google.Chrome.helper.Renderer", true),
            t(2, 11, "com.google.Chrome", false),
            t(3, 12, "com.spotify.client", false),
            t(4, 13, "", true),
            t(5, 14, "com.apple.WebKit.GPU", false),
            t(6, 15, "com.apple.Safari", false),
        ]);
        let ids: Vec<_> = apps.iter().map(|a| a.bundle_id.as_str()).collect();
        assert_eq!(ids, ["com.google.Chrome", "com.apple.Safari", "com.spotify.client"]);
        assert!(apps[0].running_output);
        assert_eq!(apps[0].pid, 11);
        assert_eq!(apps[0].process_objects, vec![1, 2]);
        assert_eq!(apps[1].process_objects, vec![5, 6]);
    }

    #[test]
    fn input_flag_is_any_member() {
        let apps = group_processes(vec![
            (1, 10, "net.whatsapp.WhatsApp".into(), false, false),
            (2, 11, "net.whatsapp.WhatsApp.helper.Audio".into(), true, true),
        ]);
        assert_eq!(apps.len(), 1);
        assert!(apps[0].running_input && apps[0].running_output);
    }

    #[test]
    fn webkit_without_safari_kept() {
        let apps = group_processes(vec![t(1, 1, "com.apple.WebKit.WebContent", false)]);
        assert_eq!(apps[0].bundle_id, "com.apple.WebKit.WebContent");
    }
}
