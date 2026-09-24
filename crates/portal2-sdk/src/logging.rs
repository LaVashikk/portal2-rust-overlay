//! Capturing the game's console output.
//!
//! Portal 2 does not use the old `SpewOutputFunc` hook - `tier0` never exports it.
//! Everything goes through the channel-based **logging system** instead: `Msg`,
//! `Warning`, `DevMsg`, `ConMsg`, `Error` and friends all funnel into
//! `CLoggingSystem::LogDirect`, which walks a list of registered
//! `ILoggingListener`s. The engine registers one of its own (that is what paints
//! the developer console); this module registers another next to it.
//!
//! The coverage is close to total: even text printed straight through
//! `Con_Printf` is fed back into `Msg()` by the engine unless it originated from
//! the logging system in the first place. What does *not* pass through here is
//! output written directly to `ICvar::ConsolePrintf` - including this crate's own
//! [`con_print!`](crate::con_print), which is deliberate: it keeps our printing
//! from feeding back into our own listener.
//!
//! Only `tier0` is needed, so this works before (and independently of)
//! [`Engine::initialize`](crate::Engine::initialize) - including on the native
//! Linux build, where engine initialization currently bails out.
//!
//! ```rust,no_run
//! use portal2_sdk::logging::{self, Severity};
//!
//! let id = logging::listen(|record| {
//!     if record.severity >= Severity::Warning {
//!         // Careful: do not print to the console from here, see `listen`.
//!         let _ = std::fs::write("warnings.log", record.message);
//!     }
//! }).expect("tier0 exports the logging system");
//!
//! logging::unlisten(id);
//! ```

use std::cell::Cell;
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{OnceLock, RwLock};

use bitflags::bitflags;

use crate::platform::abi::{vfn, vfn_impl, VTable};
use crate::platform::{self, Module};
use crate::Color;

/// A unique ID for a registered callback. Use it to [`unlisten`] later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ListenerId(usize);

/// How severe a logged message is, as the caller classified it.
///
/// Ordered, so `severity >= Severity::Warning` filters out chatter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Informational output - `Msg`, `DevMsg`, `ConMsg`.
    Message,
    /// A warning, typically non-fatal - `Warning`, `DevWarning`.
    Warning,
    /// Raised by a failed `Assert**()`.
    Assert,
    /// An error. The engine treats these as fatal and calls `Sys_Error` right
    /// after the listeners have run, so this is often the last thing you see.
    Error,
}

impl Severity {
    fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Self::Warning,
            2 => Self::Assert,
            3 => Self::Error,
            _ => Self::Message,
        }
    }
}

bitflags! {
    /// Behaviour flags of the channel a message came from, set when the channel
    /// was registered.
    #[repr(transparent)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct ChannelFlags: i32 {
        /// The output is only meaningful for an interactive console.
        const CONSOLE_ONLY = 1 << 0;
        /// The output should not be echoed to any output device. Listeners that
        /// persist messages elsewhere (a file log, say) are expected to honour it.
        const DO_NOT_ECHO = 1 << 1;
    }
}

/// A single message on its way through the logging system.
///
/// Borrowed for the duration of the callback - copy out whatever you need to keep.
pub struct LogRecord<'a> {
    /// Name of the channel, e.g. `General`, `Console`, `Developer`. Empty if the
    /// channel table could not be read.
    pub channel: &'a str,
    /// The channel's numeric ID. Stable within a run, so it is the cheaper thing
    /// to compare against if you are filtering on a hot path.
    pub channel_id: i32,
    /// Severity the message was logged at.
    pub severity: Severity,
    /// Flags of the channel the message came from.
    pub flags: ChannelFlags,
    /// Colour the caller asked for, falling back to the channel's own colour.
    /// `None` is Valve's `UNSPECIFIED_LOGGING_COLOR`, meaning "pick a sensible
    /// default" - the engine's own listener substitutes white for messages and
    /// red for warnings at this point.
    pub color: Option<Color>,
    /// The formatted text. Usually newline-terminated, but not guaranteed to be:
    /// the engine builds console lines out of several partial messages.
    pub message: &'a str,
}

/// Registers a callback invoked for every message the logging system emits.
///
/// The callback runs **synchronously, on whichever thread logged the message**,
/// with the engine blocked until it returns. Keep it short.
///
/// Two things not to do inside it:
///
/// - **Print to the console.** Anything that ends up back in `Msg`/`Con_Printf`
///   would re-enter this listener. The recursion is caught and the nested message
///   is dropped, so it will not hang - but the message is silently lost.
/// - **Call [`listen`] or [`unlisten`].** The registry lock is held across the
///   dispatch, and re-entering it from the callback deadlocks.
///
/// # Errors
///
/// Fails if `tier0` is missing its `LoggingSystem_RegisterLoggingListener` export.
/// Only the first call actually touches the engine; later ones reuse the result.
pub fn listen<F>(callback: F) -> Result<ListenerId, String>
where
    F: Fn(&LogRecord) + Send + Sync + 'static,
{
    install()?;

    let id = ListenerId(NEXT_ID.fetch_add(1, Ordering::Relaxed));
    registry().write().unwrap().push((id, Box::new(callback)));
    Ok(id)
}

/// Removes a single callback. Unknown IDs are ignored.
pub fn unlisten(id: ListenerId) {
    registry().write().unwrap().retain(|(listener, _)| *listener != id);
}

/// Removes every callback registered through [`listen`].
///
/// Our listener object stays registered with `tier0` either way - the shipped
/// `tier0` has no `LoggingSystem_UnregisterLoggingListener` export - but with an
/// empty registry it does nothing beyond a load and a branch.
pub fn unlisten_all() {
    registry().write().unwrap().clear();
}

type LogCallback = Box<dyn Fn(&LogRecord) + Send + Sync + 'static>;

static REGISTRY: OnceLock<RwLock<Vec<(ListenerId, LogCallback)>>> = OnceLock::new();
static NEXT_ID: AtomicUsize = AtomicUsize::new(1);

fn registry() -> &'static RwLock<Vec<(ListenerId, LogCallback)>> {
    REGISTRY.get_or_init(|| RwLock::new(Vec::new()))
}

thread_local! {
    // Guards against callback -> Msg() recursion on the same thread (like engine's g_bInSpew)
    static IN_DISPATCH: Cell<bool> = const { Cell::new(false) };
}

#[repr(C)]
struct MasterListener {
    vtable: *const ILoggingListenerVtable,
}

static MASTER_LISTENER_VTABLE: VTable<ILoggingListenerVtable> =
    VTable::new(ILoggingListenerVtable { log: master_listener_log });

vfn_impl! {
    fn master_listener_log(
        _this: *mut c_void,
        context: *const LoggingContext,
        message: *const c_char,
    ) {
        if context.is_null() || message.is_null() {
            return;
        }

        if IN_DISPATCH.replace(true) {
            return;
        }
        dispatch(unsafe { &*context }, message);
        IN_DISPATCH.set(false);
    }
}

fn dispatch(context: &LoggingContext, message: *const c_char) {
    let Ok(callbacks) = registry().read() else {
        return;
    };
    if callbacks.is_empty() {
        return;
    }

    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    let record = LogRecord {
        channel: channel_name(context.channel_id).unwrap_or(""),
        channel_id: context.channel_id,
        severity: Severity::from_raw(context.severity),
        flags: ChannelFlags::from_bits_truncate(context.flags),
        color: (context.color != UNSPECIFIED_LOGGING_COLOR).then_some(context.color),
        message: &text,
    };

    for (_, callback) in callbacks.iter() {
        callback(&record);
    }
}

fn install() -> Result<(), String> {
    static INSTALLED: OnceLock<Result<(), String>> = OnceLock::new();

    INSTALLED
        .get_or_init(|| {
            let Some(register) = tier0_export(c"LoggingSystem_RegisterLoggingListener") else {
                return Err("tier0 does not export LoggingSystem_RegisterLoggingListener".to_string());
            };
            let register: FnRegisterLoggingListener = unsafe { std::mem::transmute(register) };

            // Leaked on purpose - shipped tier0 has no UnregisterLoggingListener export
            let listener = Box::into_raw(Box::new(MasterListener {
                vtable: MASTER_LISTENER_VTABLE.vptr(),
            }));

            unsafe { register(listener as *mut c_void) };
            Ok(())
        })
        .clone()
}

const UNSPECIFIED_LOGGING_COLOR: Color = Color::rgba(0, 0, 0, 0);
const MAX_CHANNEL_NAME_LEN: usize = 32;

type FnRegisterLoggingListener = unsafe extern "C" fn(listener: *mut c_void);
type FnGetChannel = unsafe extern "C" fn(channel_id: i32) -> *const LoggingChannel;

#[repr(C)]
struct LoggingContext {
    channel_id: i32,
    flags: i32,
    severity: i32,
    color: Color,
}

#[repr(C)]
struct LoggingChannel {
    id: i32,
    flags: i32,
    minimum_severity: i32,
    color: Color,
    name: [c_char; MAX_CHANNEL_NAME_LEN],
    first_tag: *const c_void,
}

// No dtor on ILoggingListener, so Log sits at slot 0 on both MSVC and Itanium
#[repr(C)]
struct ILoggingListenerVtable {
    log: vfn!((this: *mut c_void, context: *const LoggingContext, message: *const c_char)),
}

fn tier0_export(symbol: &CStr) -> Option<*mut c_void> {
    let address = unsafe { platform::find_export(Module::Tier0, symbol) };
    (!address.is_null()).then_some(address)
}

// Channel table lives for the whole process in tier0's global, so &'static is fine
fn channel_name(channel_id: i32) -> Option<&'static str> {
    static GET_CHANNEL: OnceLock<Option<FnGetChannel>> = OnceLock::new();

    let get_channel = (*GET_CHANNEL.get_or_init(|| {
        tier0_export(c"LoggingSystem_GetChannel").map(|address| unsafe { std::mem::transmute(address) })
    }))?;

    if channel_id < 0 {
        return None;
    }
    // tier0 indexes straight into its array with no bounds check
    let channel = unsafe { get_channel(channel_id).as_ref()? };

    // Fixed buffer, might not be NUL-terminated when full
    let name = unsafe {
        std::slice::from_raw_parts(channel.name.as_ptr() as *const u8, MAX_CHANNEL_NAME_LEN)
    };
    let end = name.iter().position(|&byte| byte == 0).unwrap_or(name.len());
    std::str::from_utf8(&name[..end]).ok()
}

const _: () = {
    assert!(size_of::<LoggingContext>() == 16);
    assert!(std::mem::offset_of!(LoggingContext, channel_id) == 0);
    assert!(std::mem::offset_of!(LoggingContext, flags) == 4);
    assert!(std::mem::offset_of!(LoggingContext, severity) == 8);
    assert!(std::mem::offset_of!(LoggingContext, color) == 12);
    assert!(std::mem::offset_of!(LoggingChannel, name) == 16);
    assert!(size_of::<ILoggingListenerVtable>() / size_of::<usize>() == 1);
};

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<LoggingChannel>() == 52);
