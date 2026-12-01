use std::ffi::{c_char, c_int, CStr, CString};

use crate::types::ModelT;

use super::types::{PlayerInfo, QAngle};
use crate::platform::abi::define_interface;

#[repr(C)] pub(crate) struct RawIVEngineClient { _private: [u8; 0] }

define_interface! {
    /// Represents an instance of the IVEngineClient interface
    ///
    /// Holds the C++ `this` pointer and direct function pointers resolved from the active game profile's vtable slots
    pub struct IVEngineClient(RawIVEngineClient) slots IVEngineClientSlots {
        fn get_screen_size(w: *mut c_int, h: *mut c_int);
        fn server_cmd(cmd: *const c_char, reliable: bool);
        fn client_cmd(cmd: *const c_char);
        fn get_player_info(ent_num: c_int, p_info: *mut PlayerInfo) -> bool;
        fn get_player_for_user_id(user_id: c_int) -> c_int;
        fn get_last_time_stamp() -> f32;
        fn get_view_angles(va: *mut QAngle);
        fn set_view_angles(va: *const QAngle);
        fn get_max_clients() -> c_int;
        fn is_in_game() -> bool;
        fn is_connected() -> bool;
        fn is_paused() -> bool;
        fn is_drawing_loading_image() -> bool;
        fn get_level_name() -> *const c_char;
        fn get_level_name_short() -> *const c_char;
        fn execute_client_cmd_unrestricted(cmd: *const c_char);
        fn is_singlplayer() -> bool;
        fn con_is_visible() -> bool;
        fn get_local_player() -> c_int;
        fn load_model(name: *const c_char, is_prop: bool) -> *const ModelT;
        fn key_lookup_binding(binding: *const c_char) -> *const c_char;
    }
}

impl IVEngineClient {
    /// Sends a command to the server.
    pub fn server_cmd(&self, cmd: &str, reliable: bool) {
        let c_str = CString::new(cmd).unwrap();
        unsafe { (self.server_cmd)(self.this, c_str.as_ptr(), reliable) };
    }

    /// Executes a command on the client side (with potential restrictions).
    pub fn client_cmd(&self, cmd: &str) {
        let c_str = CString::new(cmd).unwrap();
        unsafe { (self.client_cmd)(self.this, c_str.as_ptr()) };
    }

    /// Retrieves information about a player by their entity index.
    /// Indices start at 1.
    pub fn get_player_info(&self, ent_num: i32) -> Option<PlayerInfo> {
        let mut info = PlayerInfo::default();
        let success = unsafe {
            (self.get_player_info)(self.this, ent_num as c_int, &mut info)
        };
        if success { Some(info) } else { None }
    }

    /// Returns the timestamp of the last packet received from the server.
    pub fn get_last_time_stamp(&self) -> f32 {
        unsafe { (self.get_last_time_stamp)(self.this) }
    }

    /// Returns the player's current view angles
    pub fn get_view_angles(&self) -> QAngle {
        let mut angles = QAngle::default();
        unsafe { (self.get_view_angles)(self.this, &mut angles) };
        angles
    }

    /// Sets the player's view angles.
    pub fn set_view_angles(&self, angles: &QAngle) {
        unsafe { (self.set_view_angles)(self.this, angles) };
    }

    /// Returns the maximum number of clients on the server.
    pub fn get_max_clients(&self) -> i32 {
        unsafe { (self.get_max_clients)(self.this) as i32 }
    }

    /// Returns `true` if the player is fully connected and in the game.
    pub fn is_in_game(&self) -> bool {
        unsafe { (self.is_in_game)(self.this) }
    }

    /// Is the game paused?
    pub fn is_connected(&self) -> bool {
        unsafe { (self.is_connected)(self.this) }
    }

    /// Returns `true` if game in pause.
    pub fn is_paused(&self) -> bool {
        unsafe { (self.is_paused)(self.this) }
    }

    /// Returns the name of the current map (e.g., "maps/de_dust2.bsp").
    pub fn get_level_name(&self) -> String {
        unsafe {
            let c_str_ptr = (self.get_level_name)(self.this);
            if c_str_ptr.is_null() {
                return String::new();
            }
            CStr::from_ptr(c_str_ptr).to_string_lossy().into_owned()
        }
    }

    /// Returns the name of the current map (e.g., "de_dust2").
    pub fn get_level_name_short(&self) -> String {
        unsafe {
            let c_str_ptr = (self.get_level_name_short)(self.this);
            if c_str_ptr.is_null() {
                return String::new();
            }
            CStr::from_ptr(c_str_ptr).to_string_lossy().into_owned()
        }
    }

    /// Executes a client command without restrictions
    pub fn execute_client_cmd_unrestricted(&self, cmd: &str) {
        if let Ok(c_str) = CString::new(cmd) {
            unsafe { (self.execute_client_cmd_unrestricted)(self.this, c_str.as_ptr()) };
        }
    }

    /// Returns `true` if the game is in singleplayer mode
    pub fn is_singlplayer(&self) -> bool {
        unsafe { (self.is_singlplayer)(self.this) }
    }

    /// Returns `true` if the game is currently showing a loading screen
    pub fn is_loading_map(&self) -> bool {
        unsafe { (self.is_drawing_loading_image)(self.this) }
    }

    /// Returns `true` if the console is visible
    pub fn con_is_visible(&self) -> bool {
        unsafe { (self.con_is_visible)(self.this) }
    }

    /// Returns the entity index of the local player
    pub fn get_local_player(&self) -> i32 {
        unsafe { (self.get_local_player)(self.this) as i32 }
    }

    /// Loads a model by its name.
    /// Returns a pointer to the model if successful, otherwise `None`
    pub fn load_model(&self, name: &str, is_prop: bool) -> Option<*const ModelT> {
        let c_str = match CString::new(name) {
            Ok(s) => s,
            Err(_) => return None,
        };

        let model_ptr = unsafe { (self.load_model)(self.this, c_str.as_ptr(), is_prop) };

        if model_ptr.is_null() {
            None
        } else {
            Some(model_ptr)
        }
    }

    /// Looks up the key binding for a given command.
    /// Returns the key name if found, otherwise an empty string
    pub fn key_lookup_binding(&self, binding: &str) -> String {
        let c_str = match CString::new(binding) {
            Ok(s) => s,
            Err(_) => return String::new(),
        };

        let result_ptr = unsafe { (self.key_lookup_binding)(self.this, c_str.as_ptr()) };

        if result_ptr.is_null() {
            return String::new();
        }

        unsafe {
            CStr::from_ptr(result_ptr).to_string_lossy().into_owned()
        }
    }

    /// Gets the screen dimensions.
    /// Returns a tuple of (width, height)
    pub fn get_screen_size(&self) -> (i32, i32) {
        let mut width: c_int = 0;
        let mut height: c_int = 0;

        unsafe { (self.get_screen_size)(self.this, &mut width, &mut height) };

        (width as i32, height as i32)
    }

    /// Gets the player's entity index for a given user ID
    pub fn get_player_for_user_id(&self, user_id: i32) -> i32 {
        unsafe { (self.get_player_for_user_id)(self.this, user_id as c_int) as i32 }
    }
}
