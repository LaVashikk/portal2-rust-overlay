# portal2-sdk

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-%23000000.svg?style=flat&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Source Engine](https://img.shields.io/badge/Source%20Engine-Compatible-orange)](https://developer.valvesoftware.com/wiki/Source)

Rust bindings for Portal 2's internal Source Engine interfaces, for plugins and mods.

Evolved from [source-plugin-rs](https://github.com/LaVashikk/source-plugin-rs). Instead of linking against the Valve C++ SDK or scanning byte signatures, the crate resolves interfaces at runtime via `CreateInterface` and calls methods directly by vtable slot.

## Features

* **Engine & Server (`IVEngineClient`, `IVEngineServer`):** Run console commands, query player info, view angles, map state, and server utilities.
* **CVars & Console (`ICvar`):** Read/write existing cvars, register custom `ConVar`s and `ConCommand`s with Rust callbacks, and print to the developer console with `con_print!` / `con_color_print!`.
* **Entities (`IServerTools`, `Entities`):** Iterate server entities, read/write KeyValues, spawn and manipulate entities.
* **Game Events (`IGameEventManager2`):** Subscribe to game events with Rust closures.
* **Console Logging (`logging`):** Hook `tier0`'s logging system to capture engine console output (works before `Engine::initialize`).
* **Tracing & Overlays (`IEngineTrace`, `IVDebugOverlay`):** Raycasts and debug shapes/text.
* **Game Profiles (`games::GameProfile`):** Interface names and vtable slot tables are decoupled from the wrappers so custom profiles can be passed to `Engine::initialize_with`.

## Quick Start

Add to `Cargo.toml`:

```toml
[dependencies]
portal2-sdk = "1.1.0"
```

Set a 32-bit target in `.cargo/config.toml`:

```toml
[build]
target = "i686-pc-windows-msvc" # or i686-pc-windows-gnu / i686-unknown-linux-gnu
```

## Usage

### 1. Initialization

Call `Engine::initialize` once (e.g. on plugin load). To use a custom `GameProfile`, call `Engine::initialize_with(&my_profile)` instead.

```rust
use portal2_sdk::Engine;

let engine = Engine::initialize().expect("failed to initialize portal2-sdk");
```

### 2. Console Commands & Printing

```rust
use portal2_sdk::{Color, con_color_print, con_print};

engine.client().execute_client_cmd_unrestricted("sv_gravity 300");

con_print!("Plugin loaded\n");
con_color_print!(Color::rgb(0, 255, 0), "[OK] Ready\n");
```

### 3. Custom ConCommands, ConVars & Existing CVars

```rust
use portal2_sdk::{CCommand, Color, ConCommand, ConVar, CvarFlags, con_color_print, con_print};

extern "C" fn teleport_cmd(cmd: &CCommand) {
    if let Some(target) = cmd.arg(1) {
        con_color_print!(Color::rgb(0, 255, 255), "Teleporting to: {}\n", target);
    } else {
        con_print!("Usage: my_teleport <destination>\n");
    }
}

ConCommand::register_new(
    "my_teleport",
    "Teleports the player to a target location",
    CvarFlags::NONE,
    teleport_cmd,
).expect("failed to register ConCommand");

let fov = ConVar::builder("my_custom_fov", "90.0")
    .help_text("Custom field of view")
    .flags(CvarFlags::ARCHIVE)
    .min(60.0)
    .max(140.0)
    .register()
    .expect("failed to register ConVar");

println!("Current FOV: {}", fov.get_float());

if let Some(cheats) = engine.cvar_system().find_var("sv_cheats") {
    cheats.set_value_int(1);
    cheats.remove_flags(CvarFlags::HIDDEN);
}
```

### 4. Game Events

```rust
let events = engine.game_event_manager();

events.listen("player_spawn", |event| {
    let user_id = event.get_int("userid", 0);
    println!("Player {user_id} spawned");
});

events.listen("portal_fired", |event| {
    let color = if event.get_bool("leftportal", false) { "Blue" } else { "Orange" };
    println!("Fired a {color} portal");
});
```

### 5. Capturing Console Output

Only requires `tier0`, so it works even before `Engine::initialize()`.

```rust
use portal2_sdk::logging::{self, Severity};

let id = logging::listen(|record| {
    if record.severity >= Severity::Warning {
        // Don't print back to the game console from inside the callback
        eprintln!("[{}] {}", record.channel, record.message);
    }
}).expect("tier0 logging listener failed");

logging::unlisten(id);
```

### 6. Entities

```rust
let entities = engine.entities();

for ent in entities.iter().filter(|e| e.get_classname() == "prop_weighted_cube") {
    println!("Cube at {}", ent.get_origin());
}

if let Some(player) = entities.find_by_classname(None, "player") {
    println!("Player health: {}", player.get_health());

    let mut origin = player.get_origin();
    let angles = player.get_angles();
    origin.z += 50.0;

    engine.server_tools().snap_player_to_position(&origin, &angles, None);
}
```

### 7. Player Info

```rust
let local_idx = engine.client().get_local_player();

if let Some(info) = engine.client().get_player_info(local_idx) {
    println!("Name: {}", info.name());
    println!("GUID: {}", info.guid());
    println!("Bot: {}", info.fake_player);
}
```

## How It Works

1. Locates each loaded engine module's `CreateInterface` export (`GetProcAddress` on Windows, `dlopen(..., RTLD_NOLOAD)` + `dlsym` on Linux).
2. Requests the raw interface pointer (`this`) using the factory names in `games::GameProfile` (defaulting to `games::portal2::PROFILE`).
3. Reads method pointers from the interface vtable at the profile's per-platform slot indices.
4. Calls them using the platform's member-function ABI (`thiscall` on Windows, `cdecl` on 32-bit Linux; `cdecl` on both for variadic methods).

## License

MIT - see [LICENSE](LICENSE).
