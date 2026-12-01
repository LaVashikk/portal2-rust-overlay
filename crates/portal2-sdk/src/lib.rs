//! # Portal 2 Rust SDK (`portal2-sdk`)
//!
//! A high-level, safe, and ergonomic Rust library for interacting with the Source engine's internal C++ virtual
//! interfaces and subsystems in **Portal 2**.
//!
//! This crate resolves interfaces through the engine's own factories and borrows their vtables to interact
//! directly with the game's core systems cleanly, without raw C++ wrappers or hardcoded absolute pointers.
//!
//! ## Core Capabilities
//!
//! - **CVar & Command Management (`ICvar`)**: High-level builders (`ConVarBuilder`, `ConCommandBuilder`) to register custom console settings and commands with Rust callbacks.
//! - **Developer Console Printing**: Direct, formatted printing to the in-game developer console (`~`) with custom RGBA colors via `con_print!` and `con_color_print!`.
//! - **Engine & Server Interfaces**: Access to `IVEngineClient`, `IVEngineServer`, `IGameEventManager2`, entity systems, ray tracing, and debug overlays.
//!
//! ## Platform Support
//!
//! Portal 2 is a **32-bit** game, so plugins must be built for `i686-pc-windows-msvc`, `i686-pc-windows-gnu`, or `i686-unknown-linux-gnu`
//!
//! Both the **Windows** build (natively or under Proton) and the **native Linux** build are supported.
//! Methods are read directly from vtable slots described in [`games::GameProfile`] (defaulting to [`games::portal2::PROFILE`]), no byte-signature scanning
//!
//! ## Quick Start Examples
//!
//! ### 1. Printing to the Developer Console (`~`)
//!
//! ```rust,no_run
//! use portal2_sdk::{con_print, con_color_print, Color};
//!
//! // Print standard white text:
//! con_print!("Loaded mod version {}\n", 1.0);
//!
//! // Print colored status text:
//! con_color_print!(Color::rgb(0, 255, 0), "[OK] Initialization successful!\n");
//! con_color_print!(Color::rgb(255, 100, 0), "[WARN] High ping detected: {}ms\n", 150);
//! ```
//!
//! ### 2. Registering a Custom Console Command (`ConCommand`)
//!
//! ```rust,no_run
//! use portal2_sdk::{ConCommand, CCommand, CvarFlags, con_print, con_color_print, Color};
//!
//! extern "C" fn my_teleport_cmd(cmd: &CCommand) {
//!     if let Some(target) = cmd.arg(1) {
//!         con_color_print!(Color::rgb(0, 255, 255), "Teleporting to: {}\n", target);
//!     } else {
//!         con_print!("Usage: my_teleport <destination>\n");
//!     }
//! }
//!
//! fn setup_commands() {
//!     ConCommand::register_new(
//!         "my_teleport",
//!         "Teleports the player to a target location",
//!         CvarFlags::NONE,
//!         my_teleport_cmd,
//!     ).expect("Failed to register ConCommand");
//! }
//! ```
//!
//! ### 3. Registering a Bounded Console Variable (`ConVar`)
//!
//! ```rust,no_run
//! use portal2_sdk::{ConVar, CvarFlags, con_print};
//!
//! fn setup_cvars() {
//!     let fov = ConVar::builder("my_custom_fov", "90.0")
//!         .help_text("Custom field of view setting")
//!         .flags(CvarFlags::ARCHIVE)
//!         .min(60.0)
//!         .max(140.0)
//!         .register()
//!         .expect("Failed to register ConVar");
//!
//!     con_print!("Current custom FOV: {}", fov.get_float());
//! }
//! ```
use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

pub mod games;
pub mod types;
pub mod platform;
mod entities;
pub mod utils;

mod server;
mod server_tools;
mod client;
mod cvar;
pub mod input_system;
pub mod game_events;
pub mod engine_trace;
pub mod debug_overlay;
pub mod logging;

pub use crate::entities::Entities;
use crate::games::GameProfile;
use crate::platform::Module;
use crate::input_system::IInputStackSystem;
use crate::server::IVEngineServer;
use crate::server_tools::IServerTools;
pub use client::IVEngineClient;
pub use cvar::{ICvar, CvarFlags, ConVar, ConVarBuilder, ConCommand, ConCommandBuilder, ConCommandBase, CCommand, Color};
pub use game_events::IGameEventManager2;
pub use engine_trace::IEngineTrace;
pub use debug_overlay::IVDebugOverlay;

pub static ENGINE: OnceLock<Engine> = OnceLock::new();

pub fn get_engine() -> &'static Engine {
    ENGINE.get().expect("Engine not initialized!")
}

/// Holds pointers to all engine interfaces resolved for the active [`GameProfile`]
pub struct Engine {
    profile: &'static GameProfile,
    client: IVEngineClient,
    input_stack_system: IInputStackSystem,
    icvar: ICvar,
    game_event_manager: IGameEventManager2,
    engine_server: IVEngineServer,
    engine_trace: IEngineTrace,
    debug_overlay: IVDebugOverlay,
    server_tools: OnceLock<IServerTools>,
}

// Written once during init, read-only afterwards
unsafe impl Send for Engine {}
unsafe impl Sync for Engine {}

impl Engine {
    pub fn profile(&self) -> &'static GameProfile {
        self.profile
    }

    pub fn client(&self) -> &IVEngineClient {
        &self.client
    }

    /// Returns an immutable reference to the IInputStackSystem interface
    pub fn input_stack_system(&self) -> &IInputStackSystem {
        &self.input_stack_system
    }

    /// Returns an immutable reference to the ICvar interface
    pub fn cvar_system(&self) -> &ICvar {
        &self.icvar
    }

    pub fn game_event_manager(&self) -> &IGameEventManager2 {
        &self.game_event_manager
    }

    pub fn engine_server(&self) -> &IVEngineServer {
        &self.engine_server
    }

    pub fn engine_trace(&self) -> &IEngineTrace {
        &self.engine_trace
    }

    pub fn debug_overlay(&self) -> &IVDebugOverlay {
        &self.debug_overlay
    }

    pub fn server_tools(&self) -> &IServerTools {
        if let Some(tools) = self.server_tools.get() {
            return tools;
        }

        // Okay, lets try init this now...
        if let Some(tools) = Self::initialize_server_tools(self.profile) {
            let _ = self.server_tools.set(tools);
            if let Some(tools) = self.server_tools.get() {
                return tools;
            }
        }

        panic!("Failed to initialize IServerTools interface. Possibly called too early.")
    }

    pub fn entities(&self) -> Entities<'_> {
        Entities::new(self.server_tools())
    }
}

fn require_interface<T>(module: Module, name: &CStr, label: &str) -> Result<*mut T, String> {
    let ptr = unsafe { platform::find_interface::<T>(module, name) };
    if ptr.is_null() {
        Err(format!("Failed to find {label} interface pointer"))
    } else {
        Ok(ptr)
    }
}

impl Engine {
    /// Initializes all engine interfaces using the default Portal 2 profile; must be called once before [`get_engine`]
    pub fn initialize() -> Result<&'static Engine, String> {
        Self::initialize_with(&games::portal2::PROFILE)
    }

    /// Initializes all engine interfaces using a custom [`GameProfile`]; must be called once before [`get_engine`]
    pub fn initialize_with(profile: &'static GameProfile) -> Result<&'static Engine, String> {
        static INITED: AtomicBool = AtomicBool::new(false);
        if INITED.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return Err("Re-initialization is prohibited!".to_string());
        }

        let client_this = require_interface(Module::Engine, profile.client_iface, "IVEngineClient")?;
        let input_this = require_interface(Module::InputSystem, profile.input_stack_iface, "IInputStackSystem")?;
        let cvar_this = require_interface(Module::VStdLib, profile.cvar_iface, "ICvar")?;
        let events_this = require_interface(Module::Engine, profile.game_events_iface, "IGameEventManager2")?;
        let server_this = require_interface(Module::Engine, profile.server_iface, "IVEngineServer")?;
        let trace_this = require_interface(Module::Engine, profile.engine_trace_iface, "IEngineTrace")?;
        let overlay_this = require_interface(Module::Engine, profile.debug_overlay_iface, "IVDebugOverlay")?;

        let (client, input_stack_system, icvar, game_event_manager, engine_server, engine_trace, debug_overlay) = unsafe {
            (
                IVEngineClient::from_raw(client_this, &profile.client),
                IInputStackSystem::from_raw(input_this, &profile.input_stack),
                ICvar::from_raw(cvar_this, &profile.cvar),
                IGameEventManager2::from_raw(events_this, &profile.game_events, game_events::create_master_listener()),
                IVEngineServer::from_raw(server_this, &profile.server),
                IEngineTrace::from_raw(trace_this, &profile.engine_trace),
                IVDebugOverlay::from_raw(overlay_this, &profile.debug_overlay),
            )
        };

        let server_tools = OnceLock::new();
        if let Some(st) = Self::initialize_server_tools(profile) {
            let _ = server_tools.set(st);
        }

        let engine = Engine {
            profile,
            client,
            input_stack_system,
            icvar,
            game_event_manager,
            engine_server,
            engine_trace,
            debug_overlay,
            server_tools,
        };

        ENGINE.set(engine).map_err(|_| "Engine already initialized!")?;
        Ok(ENGINE.get().unwrap())
    }

    fn initialize_server_tools(profile: &GameProfile) -> Option<IServerTools> {
        let server_tools_this = unsafe {
            platform::find_interface::<c_void>(Module::Server, profile.server_tools_iface)
        };
        if server_tools_this.is_null() {
            return None;
        }
        Some(unsafe { IServerTools::from_raw(server_tools_this, &profile.server_tools) })
    }
}

/// Prints a formatted message directly to the in-game developer console (`~`).
#[macro_export]
macro_rules! con_print {
    ($($arg:tt)*) => {
        $crate::console_print(&std::format!($($arg)*))
    };
}

/// Prints a colored formatted message directly to the in-game developer console (`~`).
///
/// Accepts a `Color` (RGBA/RGB) struct as the first argument, followed by standard `format!` arguments.
///
/// # Example
///
/// ```rust,no_run
/// use portal2_sdk::{con_color_print, Color};
///
/// con_color_print!(Color::rgb(0, 255, 0), "[SUCCESS] Plugin enabled successfully.\n");
/// con_color_print!(Color::rgb(255, 50, 50), "[ERROR] Failed to read config code {}\n", 404);
/// ```
#[macro_export]
macro_rules! con_color_print {
    ($color:expr, $($arg:tt)*) => {
        $crate::console_color_print($color, &std::format!($($arg)*))
    };
}

/// Prints a raw string directly to the in-game developer console (`~`).
pub fn console_print(msg: &str) {
    if let Some(engine) = ENGINE.get() {
        engine.cvar_system().console_print(msg);
    }
}

/// Prints a raw colored (`RGBA`) string directly to the in-game developer console (`~`).
pub fn console_color_print(color: Color, msg: &str) {
    if let Some(engine) = ENGINE.get() {
        engine.cvar_system().console_color_print(color, msg);
    }
}
