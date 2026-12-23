use super::ffi::*;
use super::player::MpvPlayer;
use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use eframe::glow;
use glow::HasContext;

/// Manages `mpv_render_context` attached to the active `eframe`/`egui_glow` OpenGL context.
/// Renders decoded video frames directly onto the GPU framebuffer with zero CPU copies.
pub struct MpvGlRenderer {
    api: Arc<MpvApi>,
    render_ctx: *mut MpvRenderContext,
    needs_redraw: Arc<AtomicBool>,
    scrubbing: AtomicBool,
    // Boxed callback state kept alive for the lifetime of `render_ctx`.
    _cb_state: Box<CallbackState>,
    surface: Mutex<Option<Surface>>,
    // Keep the mpv handle alive even while an egui paint callback owns the renderer.
    _player: Arc<MpvPlayer>,
}

struct Surface {
    gl: Arc<glow::Context>,
    fbo: glow::NativeFramebuffer,
    texture: glow::NativeTexture,
    size: (i32, i32),
    has_frame: bool,
}

struct CallbackState {
    needs_redraw: Arc<AtomicBool>,
    egui_ctx: egui::Context,
}

unsafe impl Send for MpvGlRenderer {}
unsafe impl Sync for MpvGlRenderer {}

unsafe extern "C" fn mpv_update_cb(cb_ctx: *mut c_void) {
    let state = &*(cb_ctx as *const CallbackState);
    state.needs_redraw.store(true, Ordering::Release);
    state.egui_ctx.request_repaint();
}

#[cfg(windows)]
unsafe extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    use windows::core::PCSTR;
    use windows::Win32::Graphics::OpenGL::wglGetProcAddress;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

    let proc = wglGetProcAddress(PCSTR(name as *const u8));
    if let Some(p) = proc {
        return p as *mut c_void;
    }

    // Fallback to opengl32.dll for OpenGL 1.1 core functions
    if let Ok(module) = GetModuleHandleA(PCSTR(b"opengl32.dll\0".as_ptr())) {
        if let Some(p) = GetProcAddress(module, PCSTR(name as *const u8)) {
            return p as *mut c_void;
        }
    }
    std::ptr::null_mut()
}

#[cfg(not(windows))]
unsafe extern "C" fn get_proc_address(_ctx: *mut c_void, _name: *const c_char) -> *mut c_void {
    std::ptr::null_mut()
}

impl MpvGlRenderer {
    /// Creates an OpenGL `mpv_render_context` inside an active GL context (e.g. `CreationContext::gl`).
    pub fn new(player: &Arc<MpvPlayer>, egui_ctx: egui::Context) -> Result<Self, String> {
        let mut init_params = MpvOpenGlInitParams {
            get_proc_address: Some(get_proc_address),
            get_proc_address_ctx: std::ptr::null_mut(),
        };

        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_API_TYPE,
                data: MPV_RENDER_API_TYPE_OPENGL.as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: &mut init_params as *mut _ as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];

        let mut render_ctx: *mut MpvRenderContext = std::ptr::null_mut();
        let rc = unsafe {
            (player.api.render_context_create)(&mut render_ctx, player.handle, params.as_mut_ptr())
        };
        if rc < 0 || render_ctx.is_null() {
            return Err(format!(
                "mpv_render_context_create failed: {}",
                player.api.err_str(rc)
            ));
        }

        let needs_redraw = Arc::new(AtomicBool::new(false));
        let cb_state = Box::new(CallbackState {
            needs_redraw: needs_redraw.clone(),
            egui_ctx,
        });

        unsafe {
            let state_ptr = &*cb_state as *const CallbackState as *mut c_void;
            (player.api.render_context_set_update_callback)(
                render_ctx,
                Some(mpv_update_cb),
                state_ptr,
            );
        }

        Ok(Self {
            api: player.api.clone(),
            render_ctx,
            needs_redraw,
            scrubbing: AtomicBool::new(false),
            _cb_state: cb_state,
            surface: Mutex::new(None),
            _player: player.clone(),
        })
    }

    pub fn set_scrubbing(&self, active: bool) {
        self.scrubbing.store(active, Ordering::Release);
    }

    /// Renders the current mpv frame strictly inside `vp` (`left_px, from_bottom_px, width_px, height_px`),
    /// using `glViewport` + `glScissor` so video never overlaps side panels or the bottom timeline.
    pub fn render_in_callback(
        &self,
        info: &egui::PaintCallbackInfo,
        painter: &egui_glow::Painter,
    ) {
        let vp = info.viewport_in_pixels();
        let clip = info.clip_rect_in_pixels();
        if vp.width_px <= 0 || vp.height_px <= 0 || clip.width_px <= 0 || clip.height_px <= 0 {
            return;
        }

        let gl = painter.gl();
        let Ok(mut surface) = self.surface.lock() else { return };
        unsafe {
            let mut prev_vp = [0i32; 4];
            let mut prev_sc = [0i32; 4];
            gl.get_parameter_i32_slice(eframe::glow::VIEWPORT, &mut prev_vp);
            gl.get_parameter_i32_slice(eframe::glow::SCISSOR_BOX, &mut prev_sc);
            let prev_scissor_enabled = gl.is_enabled(eframe::glow::SCISSOR_TEST);
            let mut draw_fb = [0];
            let mut read_fb = [0];
            let mut tex = [0];
            gl.get_parameter_i32_slice(glow::DRAW_FRAMEBUFFER_BINDING, &mut draw_fb);
            gl.get_parameter_i32_slice(glow::READ_FRAMEBUFFER_BINDING, &mut read_fb);
            gl.get_parameter_i32_slice(glow::TEXTURE_BINDING_2D, &mut tex);
            let restore_fb = |v: i32| std::num::NonZeroU32::new(v as u32).map(glow::NativeFramebuffer);
            let redraw_previous = surface.as_ref().map(|s| s.has_frame).unwrap_or(false)
                && surface.as_ref().map(|s| s.size) != Some((vp.width_px, vp.height_px));
            if surface.as_ref().map(|s| s.size) != Some((vp.width_px, vp.height_px)) {
                if let Some(old) = surface.take() {
                    gl.delete_framebuffer(old.fbo);
                    gl.delete_texture(old.texture);
                }
                let Ok(fbo) = gl.create_framebuffer() else { return };
                let Ok(texture) = gl.create_texture() else { gl.delete_framebuffer(fbo); return };
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, vp.width_px, vp.height_px, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
                if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                    gl.delete_framebuffer(fbo);
                    gl.delete_texture(texture);
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, restore_fb(draw_fb[0]));
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, restore_fb(read_fb[0]));
                    gl.bind_texture(glow::TEXTURE_2D, std::num::NonZeroU32::new(tex[0] as u32).map(glow::NativeTexture));
                    return;
                }
                *surface = Some(Surface { gl: gl.clone(), fbo, texture, size: (vp.width_px, vp.height_px), has_frame: false });
            }
            if let Some(s) = surface.as_mut() {
                gl.disable(glow::SCISSOR_TEST);
                s.has_frame |= self.render_to_fbo(s.fbo.0.get() as i32, vp.width_px, vp.height_px, redraw_previous);
                if s.has_frame {
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(s.fbo));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, restore_fb(draw_fb[0]));
                gl.enable(glow::SCISSOR_TEST);
                gl.scissor(clip.left_px, clip.from_bottom_px, clip.width_px, clip.height_px);
                gl.blit_framebuffer(0, 0, vp.width_px, vp.height_px, vp.left_px, vp.from_bottom_px, vp.left_px + vp.width_px, vp.from_bottom_px + vp.height_px, glow::COLOR_BUFFER_BIT, glow::NEAREST);
                }
            }
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, restore_fb(read_fb[0]));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, restore_fb(draw_fb[0]));
            gl.bind_texture(glow::TEXTURE_2D, std::num::NonZeroU32::new(tex[0] as u32).map(glow::NativeTexture));

            gl.viewport(prev_vp[0], prev_vp[1], prev_vp[2], prev_vp[3]);
            gl.scissor(prev_sc[0], prev_sc[1], prev_sc[2], prev_sc[3]);
            if !prev_scissor_enabled {
                gl.disable(eframe::glow::SCISSOR_TEST);
            }
        }
    }

    /// Renders the current mpv frame directly into the OpenGL viewport (`width x height` physical pixels).
    fn render_to_fbo(&self, fbo: i32, width: i32, height: i32, force: bool) -> bool {
        if width <= 0 || height <= 0 {
            return false;
        }

        let _ = self.needs_redraw.swap(false, Ordering::AcqRel);
        let flags = unsafe { (self.api.render_context_update)(self.render_ctx) };
        if flags & MPV_RENDER_UPDATE_FRAME == 0 && !force { return false; }

        let mut gl_fbo = MpvOpenGlFbo {
            fbo,
            w: width,
            h: height,
            internal_format: 0,
        };
        let mut flip_y: c_int = 1;
        let mut block: c_int = if self.scrubbing.load(Ordering::Acquire) { 0 } else { 1 };

        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_OPENGL_FBO,
                data: &mut gl_fbo as *mut _ as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_FLIP_Y,
                data: &mut flip_y as *mut c_int as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                data: &mut block as *mut c_int as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];

        unsafe { (self.api.render_context_render)(self.render_ctx, params.as_mut_ptr()) >= 0 }
    }
}

impl Drop for MpvGlRenderer {
    fn drop(&mut self) {
        if let Ok(surface) = self.surface.get_mut() {
            if let Some(s) = surface.take() {
                unsafe { s.gl.delete_framebuffer(s.fbo); s.gl.delete_texture(s.texture); }
            }
        }
        if !self.render_ctx.is_null() {
            unsafe {
                (self.api.render_context_free)(self.render_ctx);
            }
            self.render_ctx = std::ptr::null_mut();
        }
    }
}
