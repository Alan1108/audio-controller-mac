//! Per-app volume via Core Audio process taps (macOS 14.2+).
//!
//! One `Session` per controlled app: a private process tap (app audio muted on its normal path)
//! feeding a private aggregate device whose IOProc copies tap input to the output device,
//! scaled by the gain. A session only exists while gain != 1.0.
use crate::device::{default_device, Scope};
use crate::error::{check, AudioError, Result};
use crate::prop::{addr, get_string, ELEMENT_MAIN, SCOPE_GLOBAL};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::AnyThread;
use objc2_core_audio::*;
use objc2_core_audio_types::{AudioBufferList, AudioTimeStamp};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{NSArray, NSCopying, NSMutableDictionary, NSNumber, NSString, NSUUID};
use std::collections::HashMap;
use std::ffi::CStr;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub const MAX_GAIN: f32 = 1.5;

// ---------------------------------------------------------------- pure DSP helpers

pub fn clamp_gain(g: f32) -> f32 {
    if g.is_nan() {
        1.0
    } else {
        g.clamp(0.0, MAX_GAIN)
    }
}

/// Gain applied to frame `i` of `n`, ramping linearly from `prev` (exclusive) to `target` (reached on the last frame).
#[inline]
pub fn ramp_gain(prev: f32, target: f32, i: usize, n: usize) -> f32 {
    if n == 0 {
        return target;
    }
    prev + (target - prev) * ((i + 1) as f32 / n as f32)
}

/// Copy interleaved `inp` into interleaved `out` scaled by a ramp from `prev` to `target`.
/// Handles differing channel/frame counts: copies min of both, zeroes the rest of `out`.
/// Real-time safe: no allocation.
pub fn process_interleaved(inp: &[f32], in_ch: usize, out: &mut [f32], out_ch: usize, prev: f32, target: f32) {
    if out_ch == 0 {
        return;
    }
    let out_frames = out.len() / out_ch;
    let in_frames = inp.len().checked_div(in_ch).unwrap_or(0);
    let frames = in_frames.min(out_frames);
    let ch = in_ch.min(out_ch);
    for f in 0..frames {
        let g = ramp_gain(prev, target, f, frames);
        let (ib, ob) = (f * in_ch, f * out_ch);
        for c in 0..ch {
            out[ob + c] = inp[ib + c] * g;
        }
        for c in ch..out_ch {
            out[ob + c] = 0.0;
        }
    }
    for s in &mut out[frames * out_ch..] {
        *s = 0.0;
    }
}

// ---------------------------------------------------------------- Core Audio plumbing

fn nsstr(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}
fn key(k: &CStr) -> Retained<NSString> {
    nsstr(k.to_str().unwrap_or_default())
}

fn map_tap_error(status: i32) -> AudioError {
    if status == kAudioHardwareIllegalOperationError || status == kAudioHardwareUnsupportedOperationError {
        AudioError::PermissionDenied
    } else {
        check(status).unwrap_err()
    }
}

type Dict = Retained<NSMutableDictionary<NSString, AnyObject>>;

fn put(d: &Dict, k: &CStr, v: &AnyObject) {
    let k = key(k);
    unsafe { d.setObject_forKey(v, ProtocolObject::<dyn NSCopying>::from_ref(&*k)) };
}

struct Session {
    tap: u32,
    agg: u32,
    proc_id: AudioDeviceIOProcID,
    started: bool,
    target: Arc<AtomicU32>,
}

impl Session {
    fn create(process_objects: &[u32], gain: f32) -> Result<Session> {
        let out_dev = default_device(Scope::Output)?;
        let out_uid = get_string(out_dev, addr(kAudioDevicePropertyDeviceUID, SCOPE_GLOBAL, ELEMENT_MAIN))?;

        let mut s = Session { tap: 0, agg: 0, proc_id: None, started: false, target: Arc::new(AtomicU32::new(gain.to_bits())) };

        // Tap description.
        let nums: Vec<Retained<NSNumber>> = process_objects.iter().map(|&p| NSNumber::new_u32(p)).collect();
        let arr = NSArray::from_retained_slice(&nums);
        let desc = unsafe { CATapDescription::initStereoMixdownOfProcesses(CATapDescription::alloc(), &arr) };
        let uuid = NSUUID::new();
        unsafe {
            desc.setUUID(&uuid);
            desc.setName(&nsstr("audio-controller tap"));
            desc.setMuteBehavior(CATapMuteBehavior::MutedWhenTapped);
            desc.setPrivate(true);
        }
        let mut tap = 0u32;
        let st = unsafe { AudioHardwareCreateProcessTap(Some(&desc), &mut tap) };
        if st != 0 {
            return Err(map_tap_error(st));
        }
        s.tap = tap;
        let tap_uid = get_string(tap, addr(kAudioTapPropertyUID, SCOPE_GLOBAL, ELEMENT_MAIN))
            .unwrap_or_else(|_| uuid.UUIDString().to_string());

        // Aggregate device description.
        let agg_uid = NSUUID::new().UUIDString();
        let d: Dict = NSMutableDictionary::new();
        put(&d, kAudioAggregateDeviceNameKey, &nsstr("audio-controller aggregate"));
        put(&d, kAudioAggregateDeviceUIDKey, &agg_uid);
        put(&d, kAudioAggregateDeviceMainSubDeviceKey, &nsstr(&out_uid));
        put(&d, kAudioAggregateDeviceIsPrivateKey, &NSNumber::new_i32(1));
        put(&d, kAudioAggregateDeviceTapAutoStartKey, &NSNumber::new_i32(1));
        let sub: Dict = NSMutableDictionary::new();
        put(&sub, kAudioSubDeviceUIDKey, &nsstr(&out_uid));
        let subs = NSArray::from_retained_slice(&[sub]);
        put(&d, kAudioAggregateDeviceSubDeviceListKey, &subs);
        let tapd: Dict = NSMutableDictionary::new();
        put(&tapd, kAudioSubTapUIDKey, &nsstr(&tap_uid));
        put(&tapd, kAudioSubTapDriftCompensationKey, &NSNumber::new_i32(1));
        let taps = NSArray::from_retained_slice(&[tapd]);
        put(&d, kAudioAggregateDeviceTapListKey, &taps);

        // NSDictionary is toll-free bridged to CFDictionary.
        let cf: &CFDictionary = unsafe { &*(Retained::as_ptr(&d) as *const CFDictionary) };
        let mut agg = 0u32;
        check(unsafe { AudioHardwareCreateAggregateDevice(cf, NonNull::from(&mut agg)) })?;
        s.agg = agg;

        // IOProc.
        let target = s.target.clone();
        let prev = Arc::new(AtomicU32::new(gain.to_bits()));
        let block = RcBlock::new(
            move |_now: NonNull<AudioTimeStamp>,
                  inp: NonNull<AudioBufferList>,
                  _in_t: NonNull<AudioTimeStamp>,
                  out: NonNull<AudioBufferList>,
                  _out_t: NonNull<AudioTimeStamp>| unsafe {
                let tgt = f32::from_bits(target.load(Ordering::Relaxed));
                let prv = f32::from_bits(prev.load(Ordering::Relaxed));
                let (ip, op) = (inp.as_ptr(), out.as_ptr());
                let n_in = (*ip).mNumberBuffers as usize;
                let n_out = (*op).mNumberBuffers as usize;
                let ib = (*ip).mBuffers.as_ptr();
                let ob = (*op).mBuffers.as_mut_ptr();
                // Tap streams come last in the input list (sub-device inputs, if any, precede them).
                let off = n_in.saturating_sub(n_out);
                for j in 0..n_out {
                    let o = &mut *ob.add(j);
                    if o.mData.is_null() {
                        continue;
                    }
                    let o_ch = (o.mNumberChannels as usize).max(1);
                    let o_len = o.mDataByteSize as usize / 4;
                    let out_s = std::slice::from_raw_parts_mut(o.mData as *mut f32, o_len);
                    let i_idx = off + j;
                    if i_idx < n_in && !(*ib.add(i_idx)).mData.is_null() {
                        let i = &*ib.add(i_idx);
                        let in_s = std::slice::from_raw_parts(i.mData as *const f32, i.mDataByteSize as usize / 4);
                        process_interleaved(in_s, (i.mNumberChannels as usize).max(1), out_s, o_ch, prv, tgt);
                    } else {
                        out_s.fill(0.0);
                    }
                }
                prev.store(tgt.to_bits(), Ordering::Relaxed);
            },
        );
        let mut pid: AudioDeviceIOProcID = None;
        let blk: *mut block2::DynBlock<_> = &*block as *const _ as *mut _;
        check(unsafe { AudioDeviceCreateIOProcIDWithBlock(NonNull::from(&mut pid), agg, None, blk) })?;
        s.proc_id = pid;
        check(unsafe { AudioDeviceStart(agg, pid) })?;
        s.started = true;
        Ok(s)
    }

    fn teardown(&mut self) {
        unsafe {
            if self.agg != 0 {
                if self.started {
                    AudioDeviceStop(self.agg, self.proc_id);
                    self.started = false;
                }
                if self.proc_id.is_some() {
                    AudioDeviceDestroyIOProcID(self.agg, self.proc_id);
                    self.proc_id = None;
                }
                AudioHardwareDestroyAggregateDevice(self.agg);
                self.agg = 0;
            }
            if self.tap != 0 {
                AudioHardwareDestroyProcessTap(self.tap);
                self.tap = 0;
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.teardown();
    }
}

// ---------------------------------------------------------------- public controller

struct Entry {
    gain: f32,
    process_objects: Vec<u32>,
    session: Option<Session>,
}

pub struct AppVolumeController {
    apps: HashMap<String, Entry>,
}

impl Default for AppVolumeController {
    fn default() -> Self {
        Self::new()
    }
}

impl AppVolumeController {
    pub fn new() -> Self {
        Self { apps: HashMap::new() }
    }

    /// Set gain for an app (1.0 = untouched, 0.0 = mute, up to 1.5). At 1.0 the tap is torn down.
    /// `process_objects` are from `AudioApp::process_objects`.
    pub fn set_gain(&mut self, bundle_id: &str, process_objects: &[u32], gain: f32) -> Result<()> {
        let gain = clamp_gain(gain);
        if (gain - 1.0).abs() < 1e-3 {
            self.apps.remove(bundle_id); // Drop tears the session down
            return Ok(());
        }
        if let Some(e) = self.apps.get_mut(bundle_id) {
            let same = e.process_objects == process_objects;
            if same {
                if let Some(s) = &e.session {
                    s.target.store(gain.to_bits(), Ordering::Relaxed);
                    e.gain = gain;
                    return Ok(());
                }
            }
            // Process set changed (or no live session): rebuild.
            e.session = None;
            let s = Session::create(process_objects, gain)?;
            e.session = Some(s);
            e.process_objects = process_objects.to_vec();
            e.gain = gain;
            return Ok(());
        }
        let s = Session::create(process_objects, gain)?;
        self.apps.insert(
            bundle_id.to_string(),
            Entry { gain, process_objects: process_objects.to_vec(), session: Some(s) },
        );
        Ok(())
    }

    pub fn gain(&self, bundle_id: &str) -> f32 {
        self.apps.get(bundle_id).map_or(1.0, |e| e.gain)
    }

    /// Rebuild all active sessions against the (new) default output device.
    pub fn rebuild_for_default_output(&mut self) -> Result<()> {
        let mut first_err = None;
        for (id, e) in self.apps.iter_mut() {
            e.session = None; // tear down old first (tap must be released before re-tapping)
            match Session::create(&e.process_objects, e.gain) {
                Ok(s) => e.session = Some(s),
                Err(err) => {
                    log::warn!("rebuild tap for {id} failed: {err}");
                    first_err.get_or_insert(err);
                }
            }
        }
        // Entries that failed keep their gain but have no session; drop them so state stays truthful.
        self.apps.retain(|_, e| e.session.is_some());
        first_err.map_or(Ok(()), Err)
    }

    /// Drop sessions whose bundle id is not in `alive` (process exited).
    pub fn retain_alive(&mut self, alive: &[String]) {
        self.apps.retain(|id, _| alive.iter().any(|a| a == id));
    }

    /// Tear everything down (also done on Drop).
    pub fn shutdown(&mut self) {
        self.apps.clear();
    }
}

impl Drop for AppVolumeController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_endpoints() {
        assert_eq!(ramp_gain(0.0, 1.0, 3, 4), 1.0);
        assert!((ramp_gain(0.0, 1.0, 0, 4) - 0.25).abs() < 1e-6);
        assert_eq!(ramp_gain(0.5, 0.5, 2, 8), 0.5);
        assert_eq!(ramp_gain(0.2, 0.9, 0, 0), 0.9);
    }

    #[test]
    fn clamp() {
        assert_eq!(clamp_gain(-1.0), 0.0);
        assert_eq!(clamp_gain(9.0), MAX_GAIN);
        assert_eq!(clamp_gain(f32::NAN), 1.0);
    }

    #[test]
    fn steady_gain_and_zero_fill() {
        let inp = [1.0f32, 1.0, 1.0, 1.0]; // 2 frames stereo
        let mut out = [9.0f32; 12]; // 2 frames of 4ch + extra 1 frame
        process_interleaved(&inp, 2, &mut out, 4, 0.5, 0.5);
        assert_eq!(&out[..4], &[0.5, 0.5, 0.0, 0.0]);
        assert_eq!(&out[4..8], &[0.5, 0.5, 0.0, 0.0]);
        assert_eq!(&out[8..], &[0.0; 4]);
    }

    #[test]
    fn ramps_within_buffer() {
        let inp = [1.0f32; 4]; // 4 frames mono
        let mut out = [0.0f32; 4];
        process_interleaved(&inp, 1, &mut out, 1, 0.0, 1.0);
        assert!((out[0] - 0.25).abs() < 1e-6 && (out[3] - 1.0).abs() < 1e-6);
        assert!((out[2] - 0.75).abs() < 1e-6);
    }
}
