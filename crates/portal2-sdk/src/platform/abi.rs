//! C++ ABI glue: MSVC uses thiscall, GCC x86 uses cdecl (watch out for by-value struct returns, those diverge!)

/// Vtable fn-pointer type for the platform's member-fn ABI (`thiscall` on Windows, `cdecl` on Linux)
#[cfg(target_os = "windows")]
#[macro_export]
macro_rules! vfn {
    ($($signature:tt)*) => { unsafe extern "thiscall" fn $($signature)* };
}

#[cfg(target_os = "windows")]
#[macro_export]
macro_rules! vfn_impl {
    ($(
        $(#[$meta:meta])*
        fn $name:ident($($arg:ident: $arg_ty:ty),* $(,)?) $(-> $ret:ty)? $body:block
    )*) => {$(
        $(#[$meta])*
        unsafe extern "thiscall" fn $name($($arg: $arg_ty),*) $(-> $ret)? $body
    )*};
}

#[cfg(not(target_os = "windows"))]
#[macro_export]
macro_rules! vfn {
    ($($signature:tt)*) => { unsafe extern "C" fn $($signature)* };
}

/// Callback fn exported to the engine using its member-fn ABI
#[cfg(not(target_os = "windows"))]
#[macro_export]
macro_rules! vfn_impl {
    ($(
        $(#[$meta:meta])*
        fn $name:ident($($arg:ident: $arg_ty:ty),* $(,)?) $(-> $ret:ty)? $body:block
    )*) => {$(
        $(#[$meta])*
        unsafe extern "C" fn $name($($arg: $arg_ty),*) $(-> $ret)? $body
    )*};
}

macro_rules! iface_fn_ty {
    (fn, $raw:ty, ($($arg:ident: $arg_ty:ty),* $(,)?) $(-> $ret:ty)?) => {
        $crate::platform::abi::vfn!((this: *mut $raw, $($arg: $arg_ty),*) $(-> $ret)?)
    };
    (cdecl, $raw:ty, ($($arg:ident: $arg_ty:ty),*, ...) $(-> $ret:ty)?) => {
        unsafe extern "C" fn(this: *mut $raw, $($arg: $arg_ty),*, ...) $(-> $ret)?
    };
    (cdecl, $raw:ty, ($($arg:ident: $arg_ty:ty),* $(,)?) $(-> $ret:ty)?) => {
        unsafe extern "C" fn(this: *mut $raw, $($arg: $arg_ty),*) $(-> $ret)?
    };
}

/// Generates a Source interface wrapper struct, a matching `*Slots` table, and `from_raw(this, slots)`
///
/// Method signatures stay decoupled from vtable slot indices so different game profiles can plug in their own layouts without duplicating the wrapper
macro_rules! define_interface {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident ($raw:ty) slots $slots:ident {
            $(
                $(#[$mmeta:meta])*
                $abi:ident $method:ident ($($args:tt)*) $(-> $ret:ty)?;
            )*
        }
        $(extra {
            $( $evis:vis $extra_name:ident : $extra_ty:ty ),* $(,)?
        })?
    ) => {
        #[doc = concat!("Vtable slot indices for `", stringify!($name), "`")]
        #[derive(Debug, Clone, Copy)]
        pub struct $slots {
            $( pub $method: usize, )*
        }

        $(#[$meta])*
        $vis struct $name {
            pub(crate) this: *mut $raw,
            $(
                $(#[$mmeta])*
                pub(crate) $method: $crate::platform::abi::iface_fn_ty!($abi, $raw, ($($args)*) $(-> $ret)?),
            )*
            $( $( $evis $extra_name: $extra_ty, )* )?
        }

        impl $name {
            pub(crate) unsafe fn from_raw(
                this: *mut $raw,
                slots: &$slots,
                $( $( $extra_name: $extra_ty, )* )?
            ) -> Self {
                unsafe {
                    let vtable = *(this as *const *const usize);
                    Self {
                        this,
                        $(
                            $method: std::mem::transmute(vtable.add(slots.$method).read()),
                        )*
                        $( $( $extra_name, )* )?
                    }
                }
            }
        }
    };
}

/// One-off virtual call on a raw C++ object whose first word is its vptr
macro_rules! vcall {
    ($this:expr, $idx:expr => ($this_ty:ty $(, $arg_ty:ty)* $(,)?) $(-> $ret:ty)? $(, $arg:expr)* $(,)?) => {{
        let this_ptr: $this_ty = $this;
        let vtable = *(this_ptr as *const *const usize);
        let func: $crate::platform::abi::vfn!(($this_ty $(, $arg_ty)*) $(-> $ret)?) =
            std::mem::transmute(vtable.add($idx).read());
        func(this_ptr $(, $arg)*)
    }};
}

pub(crate) use {define_interface, iface_fn_ty, vcall, vfn, vfn_impl};

/// Itanium splits a leading virtual dtor into two slots, shifting methods down by 1
#[cfg(target_os = "windows")]
pub(crate) const DTOR_SHIFT: usize = 0;

#[cfg(not(target_os = "windows"))]
pub(crate) const DTOR_SHIFT: usize = 1;

/// Fabricated vtable with Itanium's 2-word prefix ahead of the slots (null type_info is fine, engine never dynamic_casts us)
#[cfg(target_os = "windows")]
#[repr(C)]
pub(crate) struct VTable<T> {
    fns: T,
}

#[cfg(not(target_os = "windows"))]
#[repr(C)]
pub(crate) struct VTable<T> {
    offset_to_top: isize,
    type_info: usize,
    fns: T,
}

impl<T> VTable<T> {
    #[cfg(target_os = "windows")]
    pub(crate) const fn new(fns: T) -> Self {
        Self { fns }
    }

    #[cfg(not(target_os = "windows"))]
    pub(crate) const fn new(fns: T) -> Self {
        Self { offset_to_top: 0, type_info: 0, fns }
    }

    pub(crate) const fn vptr(&self) -> *const T {
        &self.fns
    }
}

const _: () = assert!(
    std::mem::offset_of!(VTable<[usize; 2]>, fns) == if cfg!(target_os = "windows") { 0 } else { 2 * size_of::<usize>() }
);
