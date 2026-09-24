//! C++ ABI glue: MSVC uses thiscall, GCC x86 uses cdecl (watch out for by-value struct returns, those diverge!)

/// Vtable fn-pointer type for the platform's member-fn ABI
#[cfg(target_os = "windows")]
macro_rules! vfn {
    ($($signature:tt)*) => { unsafe extern "thiscall" fn $($signature)* };
}

#[cfg(not(target_os = "windows"))]
macro_rules! vfn {
    ($($signature:tt)*) => { unsafe extern "C" fn $($signature)* };
}

/// Callback fn exported to the engine using its member-fn ABI
#[cfg(target_os = "windows")]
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
macro_rules! vfn_impl {
    ($(
        $(#[$meta:meta])*
        fn $name:ident($($arg:ident: $arg_ty:ty),* $(,)?) $(-> $ret:ty)? $body:block
    )*) => {$(
        $(#[$meta])*
        unsafe extern "C" fn $name($($arg: $arg_ty),*) $(-> $ret)? $body
    )*};
}

pub(crate) use {vfn, vfn_impl};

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
