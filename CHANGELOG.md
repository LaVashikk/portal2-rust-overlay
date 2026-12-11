# Changelog

All notable changes to this project will be documented in this file.

## [1.1.0] - 2026-12-10

### Added
- **Native Linux Support (`portal2-sdk`)**: Full compilation and runtime support for `i686-unknown-linux-gnu` via a cross-platform `platform` module (`dlopen`/`dlsym`), Itanium ABI/vtable handling, and `vfn!`/`vfn_impl!` macros.
- **Game Profiles (`portal2-sdk::games`)**: Decoupled C++ interface definitions (`define_interface!` / `vcall!`) from per-game factory names and vtable slot tables via `GameProfile`, `games::portal2::PROFILE`, and `Engine::initialize_with`.
- **Console Logging Listener (`portal2-sdk::logging`)**: Captures engine console output via `tier0`'s logging system (`logging::listen`) on both Windows and Linux.
- **Custom ConVars, ConCommands & Console Printing (`portal2-sdk`)**:
  - `ConVarBuilder` / `ConCommandBuilder` (and `register_new` shortcuts) for registering custom variables and commands with Rust callbacks.
  - `con_print!` / `con_color_print!` macros and `ICvar::console_print` / `console_color_print`.
  - `utils::get_dll_directory` helper.
- **Overlay Logger & Runtime Helpers**:
  - Upgraded `overlay_runtime` logger with in-game console output and toast notification forwarding.
  - Added `OverlayEvent::SetOverlayFocus` and global `edit_shared_state` helper in `custom_windows`.

### Changed
- **Dropped Byte-Signature Scanning (`portal2-sdk`)**: All engine interfaces now resolve methods directly from per-platform vtable slots in `games::portal2::PROFILE`; removed `signatures.rs` and `memory.rs`.
- **Material Inspector**: Added toggling/disabling of individual VMT properties and refined the action bar.
- **Platform Dependencies**: Scoped the `windows` dependency to Windows targets only in `portal2-sdk`.

### Fixed
- **Post-Processing Menu**: Preserved active post-processing overrides after map restarts.
- **Engine ABI & Struct Layouts (`portal2-sdk`)**:
  - Fixed `PlayerInfo` (`0x90` bytes on Windows / `0x8c` on Linux), `ConVar` (`0x58` bytes, `IConVar` sub-vtable dispatch at `+0x18`), `VPlane` (16 bytes), and `PVSInfoT` (32 bytes); removed invalid `CCommand::source`.
  - Fixed per-compiler vtable overload ordering (`IVDebugOverlay`, `IServerTools`, `IConVar`), `IServerEntity::get_handle()` reference return, `ConCommandBase::is_command()`, and variadic `ICvar::console_*printf`.

## [1.0.0] - 2026-05-04 (First Stable Release)

### Added
- **Major Framework Evolution**: Transitioned from a template to a full-featured modding plugin, providing powerful tools out of the box for modders.
- **Built-in Modding Tools**:
  - **Material Inspector**: Real-time VMT editing, property validation, and instant in-game previewing.
  - **Post-Processing Menu**: Comprehensive control over Color Correction (LUT), Motion Blur, and Bloom/Autoexposure settings.
  - **Better Fog GUI**: Advanced fog manipulation with the ability to sync settings from `env_fog_controller`.
  - **Debug Menu**: Quick toggles for engine performance, Material System flags, and Renderer debug modes.


## [0.1.0-testing.3] - 2026-05-03

### Added
- **Global Event System**: `OverlayEvent` enum and global event bus (`events::push_event`) for cross-thread and cross-window communication.
- **Input & Hotkey System**: `KeyCode` mappings and `HotkeyManager` for assigning shortcuts to framework events.
- **`overlay_types` crate**: Contains shared abstractions (Events, Input, etc.).
- **Top Panel Window**: A default control bar to easily toggle registered windows and manage overlay features.
- `SharedState` now acts as a centralized "Single Source of Truth", allowing modders to easily add custom global fields.

### Changed
- **Major Window Trait Refactor**: 
  - Replaced `toggle()` with `set_open(open: bool)`.
  - Replaced low-level `on_raw_input()` with a high-level `on_event(&mut self, event: &OverlayEvent, shared_state: &mut SharedState)` method.
- Moved window registration logic to `crates/custom_windows/src/custom.rs` (`regist()` handles hotkeys, game events, and windows).
- Moved user custom windows into the `crates/custom_windows/src/custom/` directory.


## [0.1.0-testing.2] - 2025-11-18

### Added
- Reset method for ConVar
- Focus captured overlay message (#5)

### Changed
- Improved logging and error handling
- Renamed cursor state variable for clarity

## [0.1.0-testing.1] - 2025-11-08

### Added
- Initial pre-release for testing
