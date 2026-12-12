//! Property-change notifications via AudioObjectAddPropertyListenerBlock on a private serial queue.
use crate::error::{check, Result};
use crate::prop::{self, addr, ObjectId, SCOPE_GLOBAL, SCOPE_INPUT, SCOPE_OUTPUT, SYSTEM_OBJECT};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2_core_audio::*;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Device list changed (plug/unplug).
    DevicesChanged,
    DefaultOutputChanged,
    DefaultInputChanged,
    /// Volume or mute of the default output/input device changed.
    VolumeChanged,
    /// A process started/stopped using audio.
    ProcessesChanged,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tag {
    Static,
    Volume,
    Process,
}

type Block = RcBlock<dyn Fn(u32, NonNull<AudioObjectPropertyAddress>)>;

struct Reg {
    obj: ObjectId,
    addr: AudioObjectPropertyAddress,
    block: Block,
    tag: Tag,
    /// Process object this registration belongs to (Tag::Process only).
    key: ObjectId,
}

struct Shared {
    callback: Box<dyn Fn(Event) + Send + Sync>,
    queue: DispatchRetained<DispatchQueue>,
    regs: Mutex<Vec<Reg>>,
    closed: AtomicBool,
}
// Blocks/queue are only used through Core Audio / libdispatch, which are thread-safe.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    fn add(self: &Arc<Self>, obj: ObjectId, a: AudioObjectPropertyAddress, tag: Tag, key: ObjectId, handler: impl Fn(&Arc<Shared>) + 'static) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        let weak: Weak<Shared> = Arc::downgrade(self);
        let block: Block = RcBlock::new(move |_n: u32, _a: NonNull<AudioObjectPropertyAddress>| {
            if let Some(s) = weak.upgrade() {
                if !s.closed.load(Ordering::SeqCst) {
                    handler(&s);
                }
            }
        });
        let mut a2 = a;
        let st = unsafe {
            AudioObjectAddPropertyListenerBlock(obj, NonNull::from(&mut a2), Some(&self.queue), &*block as *const _ as *mut _)
        };
        if let Err(e) = check(st) {
            log::debug!("add listener {obj} {:#x}: {e}", a.mSelector);
            return;
        }
        self.regs.lock().unwrap().push(Reg { obj, addr: a, block, tag, key });
    }

    fn remove_where(&self, f: impl Fn(&Reg) -> bool) {
        let removed: Vec<Reg> = {
            let mut g = self.regs.lock().unwrap();
            let (rm, keep): (Vec<Reg>, Vec<Reg>) = std::mem::take(&mut *g).into_iter().partition(|r| f(r));
            *g = keep;
            rm
        };
        for mut r in removed {
            unsafe {
                AudioObjectRemovePropertyListenerBlock(r.obj, NonNull::from(&mut r.addr), Some(&self.queue), &*r.block as *const _ as *mut _);
            }
        }
    }

    fn emit(&self, e: Event) {
        (self.callback)(e);
    }

    /// (Re)register volume/mute listeners on the current default output and input devices.
    fn sync_volume(self: &Arc<Self>) {
        self.remove_where(|r| r.tag == Tag::Volume);
        for (sel, scope) in [
            (kAudioHardwarePropertyDefaultOutputDevice, SCOPE_OUTPUT),
            (kAudioHardwarePropertyDefaultInputDevice, SCOPE_INPUT),
        ] {
            let Ok(dev) = prop::get::<u32>(SYSTEM_OBJECT, addr(sel, SCOPE_GLOBAL, 0)) else { continue };
            if dev == 0 {
                continue;
            }
            let mut cands = vec![addr(prop::SEL_VIRTUAL_MAIN_VOLUME, scope, 0)];
            for el in 0..=2 {
                cands.push(addr(kAudioDevicePropertyVolumeScalar, scope, el));
                cands.push(addr(kAudioDevicePropertyMute, scope, el));
            }
            for a in cands {
                if prop::has(dev, a) {
                    self.add(dev, a, Tag::Volume, 0, |s| s.emit(Event::VolumeChanged));
                }
            }
        }
    }

    /// Keep running-output and running-input listeners on every current process object.
    fn sync_processes(self: &Arc<Self>) {
        let list: Vec<u32> = prop::get_vec(SYSTEM_OBJECT, addr(kAudioHardwarePropertyProcessObjectList, SCOPE_GLOBAL, 0)).unwrap_or_default();
        self.remove_where(|r| r.tag == Tag::Process && !list.contains(&r.key));
        for p in list {
            let have = self.regs.lock().unwrap().iter().any(|r| r.tag == Tag::Process && r.key == p);
            if !have {
                self.add(p, addr(kAudioProcessPropertyIsRunningOutput, SCOPE_GLOBAL, 0), Tag::Process, p, |s| s.emit(Event::ProcessesChanged));
                // Microphone use starting/stopping is how a call is detected.
                self.add(p, addr(kAudioProcessPropertyIsRunningInput, SCOPE_GLOBAL, 0), Tag::Process, p, |s| s.emit(Event::ProcessesChanged));
            }
        }
    }
}

/// Keeps listeners registered; removes them on drop.
pub struct Subscription {
    shared: Arc<Shared>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::SeqCst);
        self.shared.remove_where(|_| true);
    }
}

/// Register for events. `callback` may be invoked on any thread (a private serial dispatch queue).
pub fn subscribe(callback: impl Fn(Event) + Send + Sync + 'static) -> Result<Subscription> {
    let shared = Arc::new(Shared {
        callback: Box::new(callback),
        queue: DispatchQueue::new("audio-core.listener", DispatchQueueAttr::SERIAL),
        regs: Mutex::new(Vec::new()),
        closed: AtomicBool::new(false),
    });
    let g = |sel| addr(sel, SCOPE_GLOBAL, 0);
    shared.add(SYSTEM_OBJECT, g(kAudioHardwarePropertyDevices), Tag::Static, 0, |s| s.emit(Event::DevicesChanged));
    shared.add(SYSTEM_OBJECT, g(kAudioHardwarePropertyDefaultOutputDevice), Tag::Static, 0, |s| {
        s.sync_volume();
        s.emit(Event::DefaultOutputChanged);
    });
    shared.add(SYSTEM_OBJECT, g(kAudioHardwarePropertyDefaultInputDevice), Tag::Static, 0, |s| {
        s.sync_volume();
        s.emit(Event::DefaultInputChanged);
    });
    shared.add(SYSTEM_OBJECT, g(kAudioHardwarePropertyProcessObjectList), Tag::Static, 0, |s| {
        s.sync_processes();
        s.emit(Event::ProcessesChanged);
    });
    shared.sync_volume();
    shared.sync_processes();
    Ok(Subscription { shared })
}
