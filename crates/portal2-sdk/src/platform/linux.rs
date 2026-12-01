//! Linux loader glue via glibc (we only look up already-loaded engine .so modules by bare name)

use std::ffi::{c_char, c_int, c_void, CStr, CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::Module;

type CreateInterfaceFn =
    unsafe extern "C" fn(name: *const c_char, return_code: *mut c_int) -> *mut c_void;

struct LoadedObject {
    path: PathBuf,
    text_base: *const u8,
    text_size: usize,
}

struct Search {
    wanted: &'static [u8],
    found: Option<LoadedObject>,
}

unsafe extern "C" fn visit_object(
    info: *mut libc::dl_phdr_info,
    _size: usize,
    data: *mut c_void,
) -> c_int {
    let search = unsafe { &mut *(data as *mut Search) };
    let info = unsafe { &*info };

    if info.dlpi_name.is_null() {
        return 0;
    }
    let name = unsafe { CStr::from_ptr(info.dlpi_name) }.to_bytes();
    if name.is_empty() {
        return 0;
    }

    let path = Path::new(OsStr::from_bytes(name));
    if path.file_name().map(OsStr::as_bytes) != Some(search.wanted) {
        return 0;
    }

    // PF_X only - ld.so maps alignment gaps between PT_LOAD segments as PROT_NONE
    let headers = unsafe { std::slice::from_raw_parts(info.dlpi_phdr, info.dlpi_phnum as usize) };
    let Some(text) = headers
        .iter()
        .find(|h| h.p_type == libc::PT_LOAD && (h.p_flags & libc::PF_X) != 0)
    else {
        return 0;
    };

    search.found = Some(LoadedObject {
        path: path.to_path_buf(),
        text_base: (info.dlpi_addr as usize + text.p_vaddr as usize) as *const u8,
        text_size: text.p_memsz as usize,
    });
    1
}

fn find_object_named(name: &'static [u8]) -> Option<LoadedObject> {
    let mut search = Search { wanted: name, found: None };

    unsafe {
        libc::dl_iterate_phdr(Some(visit_object), &mut search as *mut Search as *mut c_void);
    }

    search.found
}

fn find_object(module: Module) -> Option<LoadedObject> {
    find_object_named(module.file_name().to_bytes())
}

pub(super) fn module_range(module: Module) -> Option<(*const u8, usize)> {
    find_object(module).map(|obj| (obj.text_base, obj.text_size))
}

pub(super) unsafe fn find_export(module: Module, symbol: &CStr) -> *mut c_void {
    let Some(object) = find_object(module) else {
        log::warn!("Module is not loaded: {:?}", module);
        return std::ptr::null_mut();
    };

    // dl_iterate_phdr gives whatever path the .so was opened with, which goes stale once Source chdirs
    let path = match object.path.as_os_str().as_bytes() {
        bytes if bytes.first() == Some(&b'/') => Some(object.path.clone()),
        _ => absolute_object_path(object.text_base as *mut c_void),
    };
    let Some(path) = path else {
        log::error!("Failed to resolve an absolute path of {:?}", module);
        return std::ptr::null_mut();
    };
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return std::ptr::null_mut();
    };

    // RTLD_NOLOAD so we never accidentally load a second copy
    let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD) };
    if handle.is_null() {
        log::error!("Failed to open an already-loaded {:?}", module);
        return std::ptr::null_mut();
    }

    let address = unsafe { libc::dlsym(handle, symbol.as_ptr()) };
    // Drop our ref; engine holds its own so the symbol stays valid
    unsafe { libc::dlclose(handle) };

    address
}

pub(super) unsafe fn find_interface<T>(module: Module, interface_name: &CStr) -> *mut T {
    let factory = unsafe { find_export(module, c"CreateInterface") };
    if factory.is_null() {
        log::error!("'CreateInterface' not found in {:?}", module);
        return std::ptr::null_mut();
    }

    let factory: CreateInterfaceFn = unsafe { std::mem::transmute(factory) };
    unsafe { factory(interface_name.as_ptr(), std::ptr::null_mut()) as *mut T }
}

pub(super) fn module_dir_of_self() -> Option<PathBuf> {
    let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };

    if unsafe { libc::dladdr(module_dir_of_self as *const c_void, &mut info) } == 0 {
        return None;
    }
    if info.dli_fname.is_null() {
        return None;
    }

    let name = unsafe { CStr::from_ptr(info.dli_fname) };
    let path = Path::new(OsStr::from_bytes(name.to_bytes()));
    let parent = path.parent()?;
    if parent.is_absolute() {
        return Some(parent.to_path_buf());
    }

    // dladdr returns whatever name the .so was opened with (`./plugin.so`), which breaks once Source chdirs
    // /proc/self/maps keeps the absolute path from mmap time
    absolute_object_path(info.dli_fbase).and_then(|path| path.parent().map(Path::to_path_buf))
}

fn absolute_object_path(base: *mut c_void) -> Option<PathBuf> {
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    let base = base as usize;

    maps.lines().find_map(|line| {
        let mut fields = line.splitn(6, ' ');
        let range = fields.next()?;
        let (start, end) = range.split_once('-')?;
        let start = usize::from_str_radix(start, 16).ok()?;
        let end = usize::from_str_radix(end, 16).ok()?;
        let _perms = fields.next()?;
        let _offset = fields.next()?;
        let _dev = fields.next()?;
        let _inode = fields.next()?;
        // The kernel pads the pathname column with spaces
        let path = fields.next()?.trim();
        let path = path.strip_suffix(" (deleted)").unwrap_or(path);

        (start <= base && base < end && path.starts_with('/')).then(|| PathBuf::from(path))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_loaded_object() {
        let libc = find_object_named(b"libc.so.6").expect("libc.so.6 is always mapped");

        assert!(!libc.text_base.is_null());
        assert!(libc.text_size > 0);
        assert!(libc.path.is_absolute(), "got {:?}", libc.path);
        assert_eq!(libc.path.file_name().unwrap(), "libc.so.6");

        // The maps pathname column is space-padded, so this only works if trimmed
        let mapped = absolute_object_path(libc.text_base as *mut c_void).expect("libc is in /proc/self/maps");
        assert!(mapped.is_absolute(), "got {:?}", mapped);
        assert_eq!(mapped.file_name().unwrap(), "libc.so.6");
    }

    #[test]
    fn missing_object_is_none() {
        assert!(find_object_named(b"definitely-not-loaded.so").is_none());
    }

    #[test]
    fn engine_modules_are_absent_outside_the_game() {
        assert!(module_range(Module::Engine).is_none());
    }

    #[test]
    fn resolves_own_directory() {
        let dir = module_dir_of_self().expect("the test binary has a path");
        assert!(dir.is_dir(), "{:?} is not a directory", dir);
        assert!(dir.is_absolute(), "{:?} is not absolute", dir);
    }
}
