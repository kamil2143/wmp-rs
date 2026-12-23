//! Minimal, zero-build-dependency C-ABI bindings for `mpv-2.dll` loaded at runtime
//! via `libloading`. No `clang`, `bindgen`, or `mpv.lib` required to compile!

#![allow(non_camel_case_types, dead_code)]

use libloading::{Library, Symbol};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::path::PathBuf;

pub enum MpvHandle {}
pub enum MpvRenderContext {}

// mpv_format enum values (from <mpv/client.h>)
pub const MPV_FORMAT_NONE: c_int = 0;
pub const MPV_FORMAT_STRING: c_int = 1;
pub const MPV_FORMAT_FLAG: c_int = 3;
pub const MPV_FORMAT_INT64: c_int = 4;
pub const MPV_FORMAT_DOUBLE: c_int = 5;

// mpv_render_param_type enum values (from <mpv/render.h>)
pub const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
pub const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
pub const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
pub const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;

// mpv_render_update_flag
pub const MPV_RENDER_UPDATE_FRAME: u64 = 1 << 0;

pub const MPV_RENDER_API_TYPE_OPENGL: &[u8] = b"opengl\0";

#[repr(C)]
pub struct MpvRenderParam {
    pub param_type: c_int,
    pub data: *mut c_void,
}

pub type GetProcAddressFn =
    Option<unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void>;

#[repr(C)]
pub struct MpvOpenGlInitParams {
    pub get_proc_address: GetProcAddressFn,
    pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub struct MpvOpenGlFbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

pub type MpvRenderUpdateFn = Option<unsafe extern "C" fn(cb_ctx: *mut c_void)>;

type FnMpvCreate = unsafe extern "C" fn() -> *mut MpvHandle;
type FnMpvInitialize = unsafe extern "C" fn(ctx: *mut MpvHandle) -> c_int;
type FnMpvTerminateDestroy = unsafe extern "C" fn(ctx: *mut MpvHandle);
type FnMpvSetOptionString =
    unsafe extern "C" fn(ctx: *mut MpvHandle, name: *const c_char, data: *const c_char) -> c_int;
type FnMpvCommand = unsafe extern "C" fn(ctx: *mut MpvHandle, args: *const *const c_char) -> c_int;
type FnMpvGetProperty = unsafe extern "C" fn(
    ctx: *mut MpvHandle,
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int;
type FnMpvSetProperty = unsafe extern "C" fn(
    ctx: *mut MpvHandle,
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int;
type FnMpvFree = unsafe extern "C" fn(data: *mut c_void);
type FnMpvErrorString = unsafe extern "C" fn(error: c_int) -> *const c_char;

type FnMpvRenderContextCreate = unsafe extern "C" fn(
    res: *mut *mut MpvRenderContext,
    mpv: *mut MpvHandle,
    params: *mut MpvRenderParam,
) -> c_int;
type FnMpvRenderContextSetUpdateCallback =
    unsafe extern "C" fn(ctx: *mut MpvRenderContext, callback: MpvRenderUpdateFn, ctx_arg: *mut c_void);
type FnMpvRenderContextUpdate = unsafe extern "C" fn(ctx: *mut MpvRenderContext) -> u64;
type FnMpvRenderContextRender =
    unsafe extern "C" fn(ctx: *mut MpvRenderContext, params: *mut MpvRenderParam) -> c_int;
type FnMpvRenderContextFree = unsafe extern "C" fn(ctx: *mut MpvRenderContext);

/// Dynamically loaded function table for `mpv-2.dll`.
/// Keeps the `Library` handle alive for as long as the player exists.
pub struct MpvApi {
    _lib: Library,
    pub create: FnMpvCreate,
    pub initialize: FnMpvInitialize,
    pub terminate_destroy: FnMpvTerminateDestroy,
    pub set_option_string: FnMpvSetOptionString,
    pub command: FnMpvCommand,
    pub get_property: FnMpvGetProperty,
    pub set_property: FnMpvSetProperty,
    pub free: FnMpvFree,
    pub error_string: FnMpvErrorString,
    pub render_context_create: FnMpvRenderContextCreate,
    pub render_context_set_update_callback: FnMpvRenderContextSetUpdateCallback,
    pub render_context_update: FnMpvRenderContextUpdate,
    pub render_context_render: FnMpvRenderContextRender,
    pub render_context_free: FnMpvRenderContextFree,
}

impl MpvApi {
    /// Attempts to load `mpv-2.dll` from:
    /// 1. Same directory as the running executable
    /// 2. `./libs/mpv-2.dll` relative to current directory
    /// 3. System `PATH` (`mpv-2.dll` / `libmpv-2.dll`)
    pub fn load() -> Result<Self, String> {
        let mut candidates: Vec<PathBuf> = Vec::new();

        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(dir) = exe_path.parent() {
                candidates.push(dir.join("mpv-2.dll"));
                candidates.push(dir.join("libmpv-2.dll"));
            }
        }
        candidates.push(PathBuf::from("libs/mpv-2.dll"));
        candidates.push(PathBuf::from("mpv-2.dll"));
        candidates.push(PathBuf::from("libmpv-2.dll"));

        let mut last_err = String::new();
        let lib = candidates
            .iter()
            .find_map(|path| match unsafe { Library::new(path) } {
                Ok(lib) => Some(lib),
                Err(e) => {
                    last_err = format!("{}: {e}", path.display());
                    None
                }
            })
            .ok_or_else(|| {
                format!(
                    "Nie znaleziono mpv-2.dll (umieść plik w libs/mpv-2.dll lub obok pliku .exe).\nOstatni błąd: {last_err}"
                )
            })?;

        unsafe {
            let load_sym = |name: &[u8]| -> Result<*const c_void, String> {
                let sym: Symbol<*const c_void> = lib
                    .get(name)
                    .map_err(|e| format!("Brak symbolu {}: {e}", String::from_utf8_lossy(name)))?;
                Ok(*sym)
            };

            Ok(Self {
                create: std::mem::transmute(load_sym(b"mpv_create\0")?),
                initialize: std::mem::transmute(load_sym(b"mpv_initialize\0")?),
                terminate_destroy: std::mem::transmute(load_sym(b"mpv_terminate_destroy\0")?),
                set_option_string: std::mem::transmute(load_sym(b"mpv_set_option_string\0")?),
                command: std::mem::transmute(load_sym(b"mpv_command\0")?),
                get_property: std::mem::transmute(load_sym(b"mpv_get_property\0")?),
                set_property: std::mem::transmute(load_sym(b"mpv_set_property\0")?),
                free: std::mem::transmute(load_sym(b"mpv_free\0")?),
                error_string: std::mem::transmute(load_sym(b"mpv_error_string\0")?),
                render_context_create: std::mem::transmute(load_sym(b"mpv_render_context_create\0")?),
                render_context_set_update_callback: std::mem::transmute(load_sym(
                    b"mpv_render_context_set_update_callback\0",
                )?),
                render_context_update: std::mem::transmute(load_sym(b"mpv_render_context_update\0")?),
                render_context_render: std::mem::transmute(load_sym(b"mpv_render_context_render\0")?),
                render_context_free: std::mem::transmute(load_sym(b"mpv_render_context_free\0")?),
                _lib: lib,
            })
        }
    }

    pub fn err_str(&self, code: c_int) -> String {
        unsafe {
            let ptr = (self.error_string)(code);
            if ptr.is_null() {
                format!("mpv error {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }
}
