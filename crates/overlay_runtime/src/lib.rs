//! overlay_runtime: Owns UiManager, global state, WndProc hook, and egui backend glue.
//!
//! Requirements respected:
//! - UiManager is a global singleton (OnceLock<Mutex<...>>).
//! - WndProc hook is NOT inside egui_backend; it lives here and cooperates with UiManager.
//! - This crate provides callbacks for d3d9_hook_core.

#![cfg(all(target_os = "windows", target_pointer_width = "32"))]

use std::sync::{Mutex, Once, OnceLock, mpsc};
use custom_windows::{SharedState, SharedStateAction};
use overlay_types::events::OverlayEvent;
use windows::core::PCSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, SetWindowLongPtrW, GWLP_WNDPROC, WNDPROC, MessageBoxA, MB_ICONERROR,
    WM_CHAR, WM_INPUT, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDBLCLK,
};
use windows::Win32::Graphics::Direct3D9::IDirect3DDevice9;

pub use d3d9_hook_core::Callbacks;
pub use overlay_types::*;
pub mod logger;


pub static OVERLAY_RUNTIME: OnceLock<Mutex<UiManager>> = OnceLock::new();
static EGUI_RENDERER: OnceLock<Mutex<egui_backend::EguiDx9Lite>> = OnceLock::new();
static mut O_WNDPROC: Option<WNDPROC> = None;
// Store the window handle used for WndProc hook restoration on unload.
#[derive(Clone, Copy)]
struct SyncHWND(HWND);
unsafe impl Send for SyncHWND {}
unsafe impl Sync for SyncHWND {}
static FOCUS_HWND: OnceLock<SyncHWND> = OnceLock::new();

/// Overlay controller that owns custom_windows windows and talks to portal2-sdk.
pub struct UiManager {
    windows: Vec<Box<dyn custom_windows::Window + Send>>,
    engine_instance: &'static portal2_sdk::Engine,
    input_context: Option<SendableContext>,

    cursor_visible_in_gui: bool,
    egui_wants_keyboard: bool,
    egui_wants_pointer: bool,
    is_inspecting: bool,

    state_action_rx: mpsc::Receiver<SharedStateAction>,
    shared_state: custom_windows::SharedState,
    event_receiver: mpsc::Receiver<events::OverlayEvent>,
}

pub struct SendableContext(pub *mut portal2_sdk::input_system::InputContextT);
unsafe impl Send for SendableContext {}

impl UiManager {
    pub fn new(engine_instance: &'static portal2_sdk::Engine) -> Self {
        // Initialize the global event bus
        let (sender, receiver) = mpsc::channel();
        events::EVENT_SENDER.set(sender).unwrap();

        // Pass the fresh state to your custom_windows crate to register everything
        let mut shared_state = SharedState::default();
        let (ss_tx, ss_rx) = mpsc::channel();
        let windows = custom_windows::regist(engine_instance, &mut shared_state);
        let _ = custom_windows::STATE_ACTION_TX.set(ss_tx);

        Self {
            windows,
            shared_state,
            engine_instance,
            cursor_visible_in_gui: false,
            input_context: None,
            egui_wants_keyboard: false,
            egui_wants_pointer: false,
            is_inspecting: false,
            event_receiver: receiver,
            state_action_rx: ss_rx,
        }
    }

    pub(crate) fn handle_state_editing(&mut self) {
        while let Ok(action) = self.state_action_rx.try_recv() {
            action(&mut self.shared_state)
        }
    }

    pub(crate) fn handle_events(&mut self) {
        // Process Event Bus
        let events: Vec<OverlayEvent> = self.event_receiver.try_iter().collect();

        for event in events.iter() {
            // Framework-level event handling
            match event {
                events::OverlayEvent::ToggleOverlay => {
                    self.shared_state.is_overlay_focused ^= true;
                    self.is_inspecting = false;
                },
                events::OverlayEvent::SetOverlayFocus(state) => {
                    self.shared_state.is_overlay_focused = *state;
                    self.is_inspecting = false;
                }

                events::OverlayEvent::ToggleWindow(name) => {
                    if let Some(win) = self.windows.iter_mut().find(|w| w.name() == *name) {
                        let state = win.is_open();
                        win.set_open(!state);
                    } else {
                        log::warn!("Unknown window for ToggleWindow event: {}", name);
                    }
                }
                events::OverlayEvent::SetWindowState(name, open) => {
                    if let Some(win) = self.windows.iter_mut().find(|w| w.name() == *name) {
                        win.set_open(*open);
                    } else {
                        log::warn!("Unknown window for SetWindowState event: {}", name);
                    }
                },
                events::OverlayEvent::CloseAllWindows => {
                    for win in self.windows.iter_mut() { win.set_open(false); }
                }
                events::OverlayEvent::OpenAllWindows => {
                    for win in self.windows.iter_mut() { win.set_open(true); }
                },

                events::OverlayEvent::EngineCommand(cmd) => {
                    self.engine_instance.client().execute_client_cmd_unrestricted(&cmd);
                },

                events::OverlayEvent::PressKey(key_code) => {
                    self.shared_state.hotkeys.fire_bind(key_code);
                },
                _ => {}
            }

            // Route events to windows
            for window in self.windows.iter_mut() {
                window.on_event(&event, &mut self.shared_state);
            }
        }
    }


    pub(crate) fn draw_ui(&mut self, ctx: &egui::Context) {
        // Apply zoom factor to text styles
        use custom_windows::BASE_TEXT_SCALE;
        let zoom = ctx.zoom_factor();
        ctx.global_style_mut(|style| {
            style.text_styles = [
                (egui::TextStyle::Heading, egui::FontId::new(18.0 * BASE_TEXT_SCALE * zoom, egui::FontFamily::Proportional)),
                (egui::TextStyle::Body, egui::FontId::new(12.5 * BASE_TEXT_SCALE * zoom, egui::FontFamily::Proportional)),
                (egui::TextStyle::Monospace, egui::FontId::new(12.0 * BASE_TEXT_SCALE * zoom, egui::FontFamily::Proportional)),
                (egui::TextStyle::Button, egui::FontId::new(12.5 * BASE_TEXT_SCALE * zoom, egui::FontFamily::Proportional)),
                (egui::TextStyle::Small, egui::FontId::new(9.0 * BASE_TEXT_SCALE * zoom, egui::FontFamily::Proportional)),
            ].into();
        });

        // Draw Windows
        for window in self.windows.iter_mut() {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique(window.name()), window.is_open()));

            if window.is_open() && window.is_should_render(&self.shared_state, &self.engine_instance) {
                window.draw(ctx, &mut self.shared_state, &self.engine_instance);
            }
        }

        // Draw Toasts
        if let Ok(mut toasts) = toasts::TOASTS.try_lock() {
            toasts.show(ctx);
        }

        self.egui_wants_keyboard = ctx.egui_wants_keyboard_input();
        self.egui_wants_pointer = ctx.egui_wants_pointer_input();
    }

    /// Raw input routing. Returns true to pass input to the game, false to consume.
    pub fn on_input(&mut self, umsg: u32, wparam: WPARAM, _lparam: LPARAM) -> bool {

        let mut should_pass_to_game = true;
        if umsg == WM_KEYUP {
            let keycode = KeyCode::from_winapi(wparam.0 as u16);
            let keybinds = &self.shared_state.hotkeys.binds;
            if let Some((event, pass_to_game)) = keybinds.get(&keycode) {
                events::push_event(event.clone());
                should_pass_to_game = *pass_to_game;
            }
        }

        let is_focused = self.shared_state.is_overlay_focused;

        // Handle inspect mode
        if self.shared_state.allow_inspect_mode && is_focused {
            if umsg == WM_RBUTTONDOWN && !self.egui_wants_pointer {
                self.is_inspecting = true;
            } else if umsg == WM_RBUTTONUP {
                self.is_inspecting = false;
            }
        } else {
            self.is_inspecting = false;
        }

        let ui_demands_cursor = (is_focused && !self.is_inspecting) || self.egui_wants_pointer;

        if ui_demands_cursor != self.cursor_visible_in_gui {
            let input_stack_system = self.engine_instance.input_stack_system();

            if self.input_context.is_none() {
                let ctx_ptr = input_stack_system.push_input_context();
                self.input_context = Some(SendableContext(ctx_ptr));
            }
            let ctx = self.input_context.as_ref().unwrap().0;

            if ui_demands_cursor {
                log::debug!("Grabbing input from game.");
                input_stack_system.enable_input_context(ctx, true);
                input_stack_system.set_cursor_visible(ctx, true);
                input_stack_system.set_mouse_capture(ctx, false);
            } else {
                log::debug!("Releasing mouse to game.");
                input_stack_system.enable_input_context(ctx, false);
            }
            self.cursor_visible_in_gui = ui_demands_cursor;
        }

        if !should_pass_to_game {
            return false;
        }

        let is_mouse_msg = matches!(
            umsg,
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
            | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK | WM_MBUTTONDBLCLK | WM_XBUTTONDBLCLK
            | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_MOUSEWHEEL | WM_INPUT
        );
        let is_keyboard_msg = matches!(umsg, WM_KEYUP | WM_KEYDOWN | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_CHAR);

        if self.is_inspecting {
            return umsg == WM_INPUT || is_keyboard_msg;
        }

        if is_mouse_msg && (is_focused || self.egui_wants_pointer) {
            return false;
        }

        let is_key_down = matches!(umsg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR);
        if is_key_down && ((self.egui_wants_keyboard && self.egui_wants_pointer) || is_focused) {
            return false;
        }

        true
    }
}

fn initialize_engine_and_app() {
    match portal2_sdk::Engine::initialize() {
        Ok(instance_ref) => {
            if OVERLAY_RUNTIME.set(Mutex::new(UiManager::new(instance_ref))).is_err() {
                log::error!("UiManager was already initialized! This is a bug.");
            }
        }
        Err(err) => {
            log::error!("Failed to initialize engine interfaces: {}", err);
            unsafe {
                MessageBoxA(
                    None,
                    PCSTR(b"Failed to initialize engine interfaces! The overlay will not work.\0".as_ptr()),
                    PCSTR(b"Initialization Error\0".as_ptr()),
                    MB_ICONERROR,
                );
            }
        }
    }
}

/// Called by d3d9_hook_core on first valid device.
pub fn on_device_created(hwnd: HWND, device: &IDirect3DDevice9) {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = FOCUS_HWND.set(SyncHWND(hwnd));

        initialize_engine_and_app();

        let renderer = egui_backend::EguiDx9Lite::init(device, hwnd, false);
        if EGUI_RENDERER.set(Mutex::new(renderer)).is_err() {
            log::warn!("Egui renderer already initialized!");
        }

        unsafe {
            O_WNDPROC = Some(std::mem::transmute(SetWindowLongPtrW(
                hwnd,
                GWLP_WNDPROC,
                hooked_wndproc as *const () as usize as i32,
            )));
        }
    });
}

/// Called by d3d9_hook_core every Present.
pub fn on_present(device: &IDirect3DDevice9) {
    if let Some(mutex) = EGUI_RENDERER.get() {
        if let Ok(mut renderer) = mutex.lock() {
            renderer.present(device, |ctx| {
                if let Some(app) = OVERLAY_RUNTIME.get() {
                    if let Ok(mut app) = app.lock() {
                        app.handle_events();
                        app.handle_state_editing();
                        app.draw_ui(ctx);
                    }
                }
            });
        }
    }
}

/// Called by d3d9_hook_core before Reset.
pub fn on_pre_reset() {
    if let Some(mutex) = EGUI_RENDERER.get() {
        if let Ok(mut renderer) = mutex.lock() {
            renderer.pre_reset();
        }
    }
}

/// Called by d3d9_hook_core after Reset.
pub fn on_post_reset(device: &IDirect3DDevice9) {
    if let Some(mutex) = EGUI_RENDERER.get() {
        if let Ok(mut renderer) = mutex.lock() {
            renderer.post_reset(device);
        }
    }
}

/// Our global WndProc hook. Collects input for egui backend and consults UiManager about routing.
pub unsafe extern "stdcall" fn hooked_wndproc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT { unsafe {
    // Preserve special-case: lose mouse capture messages
    if umsg == 533 {
        return CallWindowProcW(O_WNDPROC.unwrap(), hwnd, umsg, wparam, lparam);
    }

    // Feed input into egui backend
    if let Some(mutex) = EGUI_RENDERER.get() {
        if let Ok(mut renderer) = mutex.lock() {
            renderer.wnd_proc(umsg, wparam, lparam);
        }
    }

    // Route via UiManager
    let mut should_pass_to_game = true;
    if let Some(app_mutex) = OVERLAY_RUNTIME.get() {
        if let Ok(mut app) = app_mutex.try_lock() {
            should_pass_to_game = app.on_input(umsg, wparam, lparam);
        }
    }

    if !should_pass_to_game {
        LRESULT(0)
    } else {
        CallWindowProcW(O_WNDPROC.unwrap(), hwnd, umsg, wparam, lparam)
    }
}}

pub static CALLBACKS: Callbacks = Callbacks {
    on_device_created,
    on_pre_reset,
    on_post_reset,
    on_present,
};

/// Restores original WndProc and clears overlay state.
/// Safe to call multiple times; no-op if nothing to restore.
pub fn uninstall_overlay() {
    if let Some(app_mutex) = OVERLAY_RUNTIME.get() {
        if let Ok(mut app) = app_mutex.try_lock() {
            std::mem::take(&mut app.windows).into_iter().for_each(drop);
            app.engine_instance.game_event_manager().shutdown_all_listeners();
        }
    }

    unsafe {
        if let Some(SyncHWND(hwnd)) = FOCUS_HWND.get().copied() {
            #[allow(static_mut_refs)]
            if let Some(old) = O_WNDPROC.take() {
                // Restore original WndProc
                let _ = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, old.unwrap() as usize as i32);
            }
        }
    }
    // EGUI_RENDERER and overlay_runtime will be dropped with DLL, but we detach hooks now.
}
