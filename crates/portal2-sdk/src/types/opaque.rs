use std::ffi::c_int;

// TODO: Add comments explaining these opaque types.
#[repr(C)] pub struct ModelT { _private: [u8; 0] }
#[repr(C)] pub struct ClientTextMessage { _private: [u8; 0] }
#[repr(C)] pub struct CSentence { _private: [u8; 0] }
#[repr(C)] pub struct CAudioSource { _private: [u8; 0] }
#[repr(C)] pub struct ISpatialQuery { _private: [u8; 0] }
#[repr(C)] pub struct IMaterialSystem { _private: [u8; 0] }
#[repr(C)] pub struct IAchievementMgr { _private: [u8; 0] }
#[repr(C)] pub struct IRecipientFilter { _private: [u8; 0] }
/// Engine-side PVS cluster list, 0x20 bytes (`BuildEntityClusterList` fills it)
///
/// Don't move this value between `build_entity_cluster_list` and `clean_up_entity_cluster_list` - the engine stores a pointer to its inline cluster array at `+0x18`
#[repr(C, align(4))]
pub struct PVSInfoT {
    _storage: [u8; 0x20],
}

impl Default for PVSInfoT {
    fn default() -> Self {
        Self { _storage: [0; 0x20] }
    }
}
#[repr(C)] pub struct ISPSharedMemory { _private: [u8; 0] }

pub type QueryCvarCookieT = c_int;
pub type EQueryCvarValueStatus = c_int;
pub type SoundLevelT = c_int;
