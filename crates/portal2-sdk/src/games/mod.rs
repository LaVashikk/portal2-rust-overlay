//! Per-game interface factory names and vtable slot layouts
//!
//! [`Engine::initialize`](crate::Engine::initialize) defaults to [`portal2::PROFILE`]; other Source branches can plug in their own [`GameProfile`] via [`Engine::initialize_with`](crate::Engine::initialize_with)

use std::ffi::CStr;

pub mod portal2;

pub use crate::client::IVEngineClientSlots;
pub use crate::cvar::ICvarSlots;
pub use crate::debug_overlay::IVDebugOverlaySlots;
pub use crate::engine_trace::IEngineTraceSlots;
pub use crate::game_events::IGameEventManager2Slots;
pub use crate::input_system::IInputStackSystemSlots;
pub use crate::server::IVEngineServerSlots;
pub use crate::server_tools::IServerToolsSlots;

/// Everything that varies between Source engine branches: `CreateInterface` names and vtable slot tables
#[derive(Debug, Clone, Copy)]
pub struct GameProfile {
    pub name: &'static str,

    pub client_iface: &'static CStr,
    pub input_stack_iface: &'static CStr,
    pub cvar_iface: &'static CStr,
    pub game_events_iface: &'static CStr,
    pub server_iface: &'static CStr,
    pub engine_trace_iface: &'static CStr,
    pub debug_overlay_iface: &'static CStr,
    pub server_tools_iface: &'static CStr,

    pub client: IVEngineClientSlots,
    pub input_stack: IInputStackSystemSlots,
    pub cvar: ICvarSlots,
    pub game_events: IGameEventManager2Slots,
    pub server: IVEngineServerSlots,
    pub engine_trace: IEngineTraceSlots,
    pub debug_overlay: IVDebugOverlaySlots,
    pub server_tools: IServerToolsSlots,
}
