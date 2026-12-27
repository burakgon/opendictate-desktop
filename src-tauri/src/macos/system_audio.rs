//! What the Mac plays: a Core Audio process tap (macOS 14.4+). It delivers the sound of every app
//! but this one, whatever the output device is, without a virtual audio driver.

use std::{
    ffi::{c_char, c_void},
    ptr,
};

use anyhow::{anyhow, bail, Result};
use block2::RcBlock;
use objc2::{
    msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSUUID};

use super::ffi;

type AudioObjectId = u32;
type OSStatus = i32;

const SYSTEM: AudioObjectId = 1;

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

/// AudioStreamBasicDescription.
#[repr(C)]
#[derive(Default)]
struct Format {
    rate: f64,
    id: u32,
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

#[repr(C)]
struct Buffer {
    channels: u32,
    bytes: u32,
    data: *const c_void,
}

#[repr(C)]
struct BufferList {
    count: u32,
    buffers: [Buffer; 1],
}

type IoProc = extern "C" fn(
    AudioObjectId,
    *const c_void,
    *const BufferList,
    *const c_void,
    *mut BufferList,
    *const c_void,
    *mut c_void,
) -> OSStatus;

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyData(id: AudioObjectId, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32, data: *mut c_void) -> OSStatus;
    fn AudioObjectGetPropertyDataSize(id: AudioObjectId, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32) -> OSStatus;
    fn AudioHardwareCreateAggregateDevice(description: *const c_void, device: *mut AudioObjectId) -> OSStatus;
    fn AudioHardwareDestroyAggregateDevice(device: AudioObjectId) -> OSStatus;
    fn AudioDeviceCreateIOProcID(device: AudioObjectId, proc: IoProc, context: *mut c_void, id: *mut Option<IoProc>) -> OSStatus;
    fn AudioDeviceDestroyIOProcID(device: AudioObjectId, id: Option<IoProc>) -> OSStatus;
    fn AudioDeviceStart(device: AudioObjectId, id: Option<IoProc>) -> OSStatus;
    fn AudioDeviceStop(device: AudioObjectId, id: Option<IoProc>) -> OSStatus;
}

extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
}

const fn code(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}

fn address(selector: &[u8; 4]) -> Address {
    Address { selector: code(selector), scope: code(b"glob"), element: 0 }
}

fn get<T: Default>(id: AudioObjectId, selector: &[u8; 4]) -> Option<T> {
    let mut value = T::default();
    let mut size = size_of::<T>() as u32;
    // SAFETY: Core Audio writes at most `size` bytes of a plain-data property into `value`.
    let status = unsafe { AudioObjectGetPropertyData(id, &address(selector), 0, ptr::null(), &mut size, (&raw mut value).cast()) };
    (status == 0).then_some(value)
}

fn get_string(id: AudioObjectId, selector: &[u8; 4]) -> Option<String> {
    let mut value: *mut NSString = ptr::null_mut();
    let mut size = size_of::<*mut NSString>() as u32;
    // SAFETY: the property is a CFString we own afterwards; CFString and NSString are the same.
    let string = unsafe {
        let status = AudioObjectGetPropertyData(id, &address(selector), 0, ptr::null(), &mut size, (&raw mut value).cast());
        if status != 0 {
            return None;
        }
        Retained::from_raw(value)?
    };
    Some(string.to_string()).filter(|s| !s.is_empty())
}

/// Core Audio's object for this process, so that OpenDictate's own sounds stay out.
fn this_process() -> Option<AudioObjectId> {
    let pid = std::process::id() as i32;
    let mut id: AudioObjectId = 0;
    let mut size = 4;
    // SAFETY: translates the pid passed as qualifier into an object id.
    let status = unsafe { AudioObjectGetPropertyData(SYSTEM, &address(b"id2p"), 4, (&raw const pid).cast(), &mut size, (&raw mut id).cast()) };
    (status == 0 && id != 0).then_some(id)
}

/// The device sound comes out of right now, and how fast it runs. A tap is rebuilt when one of
/// them changes: a Bluetooth headset runs slower as soon as somebody uses its microphone.
pub fn output_device() -> String {
    let id: AudioObjectId = get(SYSTEM, b"dOut").unwrap_or(0);
    let rate: f64 = get(id, b"nsrt").unwrap_or_default();
    format!("{id} at {rate} Hz")
}

type CreateTap = extern "C" fn(*const AnyObject, *mut AudioObjectId) -> OSStatus;
type DestroyTap = extern "C" fn(AudioObjectId) -> OSStatus;

/// Looked up at run time: OpenDictate also starts on Macs that don't have them.
fn tap_functions() -> Option<(CreateTap, DestroyTap)> {
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    // SAFETY: both symbols, where they exist, have exactly these signatures (AudioHardwareTapping.h).
    unsafe {
        let create = dlsym(RTLD_DEFAULT, c"AudioHardwareCreateProcessTap".as_ptr());
        let destroy = dlsym(RTLD_DEFAULT, c"AudioHardwareDestroyProcessTap".as_ptr());
        if create.is_null() || destroy.is_null() {
            return None;
        }
        Some((std::mem::transmute::<*mut c_void, CreateTap>(create), std::mem::transmute::<*mut c_void, DestroyTap>(destroy)))
    }
}

pub fn supported() -> bool {
    tap_functions().is_some() && AnyClass::get(c"CATapDescription").is_some()
}

type Deliver = Box<dyn FnMut(&[f32]) + Send>;

struct Receiver {
    deliver: Deliver,
    mono: Vec<f32>,
}

/// A running tap. Dropping it stops the recording and removes everything it created.
pub struct Tap {
    tap: AudioObjectId,
    device: AudioObjectId,
    proc: Option<IoProc>,
    /// Owned; freed once the device has stopped calling.
    receiver: *mut Receiver,
    pub rate: u32,
}

extern "C" fn on_audio(
    _device: AudioObjectId,
    _now: *const c_void,
    input: *const BufferList,
    _input_time: *const c_void,
    _output: *mut BufferList,
    _output_time: *const c_void,
    context: *mut c_void,
) -> OSStatus {
    // SAFETY: `context` is the receiver owned by the tap, which stops the device before freeing
    // it; Core Audio calls from one thread at a time and passes valid buffers of 32-bit floats.
    unsafe {
        let receiver = &mut *context.cast::<Receiver>();
        let Some(list) = input.as_ref() else { return 0 };
        let buffers = std::slice::from_raw_parts(list.buffers.as_ptr(), list.count as usize);
        if let Some(b) = buffers.iter().find(|b| !b.data.is_null()) {
            let samples = std::slice::from_raw_parts(b.data.cast::<f32>(), b.bytes as usize / 4);
            let channels = b.channels.max(1) as usize;
            if channels == 1 {
                (receiver.deliver)(samples);
            } else {
                receiver.mono.clear();
                receiver.mono.extend(samples.chunks(channels).map(|f| f.iter().sum::<f32>() / f.len() as f32));
                (receiver.deliver)(&receiver.mono);
            }
        }
    }
    0
}

impl Tap {
    /// Starts listening. `deliver` gets the sample rate-true mono sound on Core Audio's own
    /// thread, so it must not take long.
    pub fn start(deliver: impl FnMut(&[f32]) + Send + 'static) -> Result<Self> {
        let (Some((create, _)), Some(class)) = (tap_functions(), AnyClass::get(c"CATapDescription")) else {
            bail!("Recording the computer's sound needs macOS 14.4 or later");
        };
        let ours: Vec<Retained<NSNumber>> = this_process().map(NSNumber::new_u32).into_iter().collect();
        let ours = NSArray::from_retained_slice(&ours);
        let uuid = NSUUID::new();
        let name = NSString::from_str("OpenDictate");
        // SAFETY: CATapDescription's documented initialiser and setters (CATapDescription.h).
        let description: Retained<AnyObject> = unsafe {
            let object: Allocated<AnyObject> = msg_send![class, alloc];
            let object: Retained<AnyObject> = msg_send![object, initMonoGlobalTapButExcludeProcesses: &*ours];
            let _: () = msg_send![&*object, setUUID: &*uuid];
            let _: () = msg_send![&*object, setPrivate: Bool::YES];
            let _: () = msg_send![&*object, setName: &*name];
            object
        };
        let mut this = Self { tap: 0, device: 0, proc: None, receiver: ptr::null_mut(), rate: 0 };
        check(create(&*description, &mut this.tap), "listen to the computer's sound")?;
        let format: Format = get(this.tap, b"tfmt").ok_or_else(|| anyhow!("macOS did not describe the computer's sound"))?;
        this.rate = format.rate.round() as u32;

        // A tap is read through a device that contains nothing else.
        let key = NSString::from_str;
        let (yes, no) = (NSNumber::new_i32(1), NSNumber::new_i32(0));
        let (tap_uid, device_uid) = (uuid.UUIDString(), NSUUID::new().UUIDString());
        let tap: Retained<NSDictionary<NSString, AnyObject>> =
            NSDictionary::from_slices(&[&*key("uid"), &*key("drift")], &[tap_uid.as_ref() as &AnyObject, yes.as_ref()]);
        let taps = NSArray::from_slice(&[&*tap]);
        let device: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_slices(
            &[&*key("uid"), &*key("name"), &*key("private"), &*key("stacked"), &*key("taps"), &*key("tapautostart")],
            &[device_uid.as_ref() as &AnyObject, name.as_ref(), yes.as_ref(), no.as_ref(), taps.as_ref(), no.as_ref()],
        );
        this.receiver = Box::into_raw(Box::new(Receiver { deliver: Box::new(deliver), mono: Vec::with_capacity(8192) }));
        // SAFETY: NSDictionary is toll-free bridged to CFDictionary; the ids are written to live
        // locations; the receiver outlives the device (see `Drop`).
        unsafe {
            check(AudioHardwareCreateAggregateDevice(Retained::as_ptr(&device).cast(), &mut this.device), "set up the recording")?;
            check(AudioDeviceCreateIOProcID(this.device, on_audio, this.receiver.cast(), &mut this.proc), "set up the recording")?;
            check(AudioDeviceStart(this.device, this.proc), "start the recording")?;
        }
        log::info!("recording the computer's sound ({} Hz)", this.rate);
        Ok(this)
    }
}

fn check(status: OSStatus, what: &str) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(anyhow!("macOS could not {what} (error {status})"))
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        // SAFETY: undoes, in reverse, only what `start` managed to create. AudioDeviceStop returns
        // after the last callback, so nothing uses the receiver any more.
        unsafe {
            if self.proc.is_some() {
                AudioDeviceStop(self.device, self.proc);
                AudioDeviceDestroyIOProcID(self.device, self.proc);
            }
            if self.device != 0 {
                AudioHardwareDestroyAggregateDevice(self.device);
            }
            if self.tap != 0 {
                if let Some((_, destroy)) = tap_functions() {
                    destroy(self.tap);
                }
            }
            if !self.receiver.is_null() {
                drop(Box::from_raw(self.receiver));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Permission
// ---------------------------------------------------------------------------------------------

/// macOS has no public way to ask whether the user allowed "System Audio Recording"; a tap without
/// it just stays silent. These are the functions behind the system's own prompt.
fn tcc(name: &std::ffi::CStr) -> Option<*mut c_void> {
    // SAFETY: loading a system framework by its path; both calls may fail, which is checked.
    unsafe {
        let handle = dlopen(c"/System/Library/PrivateFrameworks/TCC.framework/Versions/A/TCC".as_ptr(), 1);
        if handle.is_null() {
            return None;
        }
        Some(dlsym(handle, name.as_ptr())).filter(|f| !f.is_null())
    }
}

const SERVICE: &str = "kTCCServiceAudioCapture";

/// `granted`, `denied`, `undetermined`, or `unsupported` before macOS 14.4.
pub fn permission() -> &'static str {
    if !supported() {
        return "unsupported";
    }
    let Some(f) = tcc(c"TCCAccessPreflight") else { return "undetermined" };
    let service = NSString::from_str(SERVICE);
    // SAFETY: `int TCCAccessPreflight(CFStringRef service, CFDictionaryRef options)`.
    let answer = unsafe {
        let preflight: extern "C" fn(ffi::CFStringRef, ffi::CFDictionaryRef) -> i32 = std::mem::transmute(f);
        preflight(Retained::as_ptr(&service).cast(), ptr::null())
    };
    match answer {
        0 => "granted",
        1 => "denied",
        _ => "undetermined",
    }
}

/// Shows the system's question, once; `done` hears the answer.
pub fn request_permission(done: impl Fn(bool) + Send + 'static) {
    let Some(f) = tcc(c"TCCAccessRequest") else { return done(true) };
    let service = NSString::from_str(SERVICE);
    let block = RcBlock::new(move |granted: Bool| {
        log::info!("system audio recording {}", if granted.as_bool() { "granted" } else { "denied" });
        done(granted.as_bool());
    });
    // SAFETY: `void TCCAccessRequest(CFStringRef, CFDictionaryRef, void (^)(BOOL))`; it copies the
    // block.
    unsafe {
        let request: extern "C" fn(ffi::CFStringRef, ffi::CFDictionaryRef, *const c_void) = std::mem::transmute(f);
        request(Retained::as_ptr(&service).cast(), ptr::null(), RcBlock::as_ptr(&block).cast());
    }
}

// ---------------------------------------------------------------------------------------------
// Calls
// ---------------------------------------------------------------------------------------------

/// Bundle ids of the other apps that are listening to a microphone and playing something right now.
/// `None` before macOS 14.
pub fn apps_in_conversation() -> Option<Vec<String>> {
    let list = address(b"prs#");
    let mut size = 0u32;
    // SAFETY: asks for the size of the list, then for the list; Core Audio updates `size`.
    let ids = unsafe {
        if AudioObjectGetPropertyDataSize(SYSTEM, &list, 0, ptr::null(), &mut size) != 0 {
            return None;
        }
        let mut ids = vec![0u32; size as usize / 4];
        if AudioObjectGetPropertyData(SYSTEM, &list, 0, ptr::null(), &mut size, ids.as_mut_ptr().cast()) != 0 {
            return None;
        }
        ids.truncate(size as usize / 4);
        ids
    };
    let ours = this_process();
    let talks = |id: &u32| Some(*id) != ours && get::<u32>(*id, b"piri") == Some(1) && get::<u32>(*id, b"piro") == Some(1);
    Some(ids.into_iter().filter(talks).filter_map(|id| get_string(id, b"pbid")).collect())
}
