
use crate::platform::abi::define_interface;

#[repr(C)]
pub struct InputContextT { _private: [u8; 0] }

#[repr(C)] pub(crate) struct RawIInputStackSystem { _private: [u8; 0] }

define_interface! {
    /// Represents an instance of the IInputStackSystem interface
    pub struct IInputStackSystem(RawIInputStackSystem) slots IInputStackSystemSlots {
        fn push_input_context() -> *mut InputContextT;
        fn enable_input_context(context: *mut InputContextT, enable: bool);
        fn set_cursor_visible(context: *mut InputContextT, enable: bool);
        fn set_mouse_capture(context: *mut InputContextT, enable: bool);
        fn set_cursor_position(context: *mut InputContextT, x: i32, y: i32);
        fn is_topmost_enabled_context(context: *mut InputContextT) -> bool;
    }
}

impl IInputStackSystem {
    pub fn push_input_context(&self) -> *mut InputContextT {
        unsafe { (self.push_input_context)(self.this) }
    }
    pub fn enable_input_context(&self, context: *mut InputContextT, enable: bool) {
        unsafe { (self.enable_input_context)(self.this, context, enable) }
    }
    pub fn set_cursor_visible(&self, context: *mut InputContextT, enable: bool) {
        unsafe { (self.set_cursor_visible)(self.this, context, enable) }
    }
    pub fn set_mouse_capture(&self, context: *mut InputContextT, enable: bool) {
        unsafe { (self.set_mouse_capture)(self.this, context, enable) }
    }
    pub fn set_cursor_position(&self, context: *mut InputContextT, x: i32, y: i32) {
        unsafe { (self.set_cursor_position)(self.this, context, x, y) }
    }
    pub fn is_topmost_enabled_context(&self, context: *mut InputContextT) -> bool {
        unsafe { (self.is_topmost_enabled_context)(self.this, context) }
    }
}
