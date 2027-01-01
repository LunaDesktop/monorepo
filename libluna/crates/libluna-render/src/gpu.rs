//! GPU backend for [`Renderer`](crate::Renderer): EGL (surfaceless) + GLES2.
//!
//! The contract is the same as for CPU — `draw(&Scene, scale, background)` and
//! `data() -> &[u8]` — so widgets and the platform do not know what rasterizes the scene.
//!
//! Strategy (stage 1 from `docs/gpu.md`):
//! - **GPU**: background, images (window buffers), rectangles, rounding, borders,
//!   circles and clip (rectangular and rounded, via SDF in the shader).
//! - **CPU (layers)**: text, polylines and polygons (icons, cursor, SSD titles).
//!   Subsequent such commands go to a small transparent layer that is
//!   rasterized by [`SoftwareRenderer`] and inserted in the same
//!   `z` order as the rest of the scene. Thanks to this, icons and text look identical
//!   to CPU, while the GPU does the fullscreen pixel blending.
//! - **Output**: `glReadPixels` to an RGBA buffer (on NVIDIA proprietary there is no
//!   `EGL_PLATFORM_GBM`; zero-copy is left for later — see `docs/gpu.md`).
//!
//! Fallback: no `libEGL`/context = [`GpuRenderer::new`] returns `Err`, and the caller
//! uses CPU. The GPU must never crash the session.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::ptr;
use std::sync::{Arc, Weak};

use libluna_core::{Color, Point, Rect};
use tiny_skia::Pixmap;

use crate::renderer::Renderer;
use crate::scene::{DmabufImage, DrawCommand, ImageData, Scene, TextRun};
use crate::software::SoftwareRenderer;
use crate::text::TextEngine;

// ── Stałe EGL ───────────────────────────────────────────────────────────────
const EGL_PLATFORM_SURFACELESS_MESA: u32 = 0x31DD;
const EGL_PLATFORM_WAYLAND_KHR: u32 = 0x31D8;
const EGL_OPENGL_ES_API: u32 = 0x30A0;
const EGL_SURFACE_TYPE: u32 = 0x3033;
const EGL_WINDOW_BIT: u32 = 0x0004;
const EGL_PBUFFER_BIT: u32 = 0x0001;
const EGL_RENDERABLE_TYPE: u32 = 0x3040;
const EGL_OPENGL_ES2_BIT: u32 = 0x0004;
const EGL_RED_SIZE: u32 = 0x3024;
const EGL_GREEN_SIZE: u32 = 0x3023;
const EGL_BLUE_SIZE: u32 = 0x3022;
const EGL_ALPHA_SIZE: u32 = 0x3021;
const EGL_NONE: u32 = 0x3038;
const EGL_CONTEXT_CLIENT_VERSION: u32 = 0x3098;
const EGL_EXTENSIONS: u32 = 0x3055;
const EGL_VENDOR: u32 = 0x3053;
const EGL_VERSION: u32 = 0x3054;
const EGL_WIDTH: u32 = 0x3057;
const EGL_HEIGHT: u32 = 0x3056;
const EGL_LINUX_DMA_BUF_EXT: u32 = 0x3270;
const EGL_LINUX_DRM_FOURCC_EXT: u32 = 0x3271;
const EGL_DMA_BUF_PLANE0_FD_EXT: u32 = 0x3272;
const EGL_DMA_BUF_PLANE0_OFFSET_EXT: u32 = 0x3273;
const EGL_DMA_BUF_PLANE0_PITCH_EXT: u32 = 0x3274;
const EGL_DMA_BUF_PLANE1_FD_EXT: u32 = 0x3275;
const EGL_DMA_BUF_PLANE1_OFFSET_EXT: u32 = 0x3276;
const EGL_DMA_BUF_PLANE1_PITCH_EXT: u32 = 0x3277;
const EGL_DMA_BUF_PLANE2_FD_EXT: u32 = 0x3278;
const EGL_DMA_BUF_PLANE2_OFFSET_EXT: u32 = 0x3279;
const EGL_DMA_BUF_PLANE2_PITCH_EXT: u32 = 0x327A;
const EGL_DMA_BUF_PLANE3_FD_EXT: u32 = 0x3440;
const EGL_DMA_BUF_PLANE3_OFFSET_EXT: u32 = 0x3441;
const EGL_DMA_BUF_PLANE3_PITCH_EXT: u32 = 0x3442;
const EGL_NO_CONTEXT: *mut c_void = ptr::null_mut();

// ── Stałe GLES2 ─────────────────────────────────────────────────────────────
const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_RGBA: u32 = 0x1908;
const GL_RED: u32 = 0x1903;
const GL_ALPHA: u32 = 0x1906;
const GL_R8: u32 = 0x8229;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_LINEAR: u32 = 0x2601;
const GL_NEAREST: u32 = 0x2600;
const GL_TEXTURE_WRAP_S: u32 = 0x2802;
const GL_TEXTURE_WRAP_T: u32 = 0x2803;
const GL_CLAMP_TO_EDGE: u32 = 0x812F;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_BLEND: u32 = 0x0BE2;
const GL_ONE: u32 = 1;
const GL_ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
const GL_ARRAY_BUFFER: u32 = 0x8892;
const GL_STATIC_DRAW: u32 = 0x88E4;
const GL_FLOAT: u32 = 0x1406;
const GL_VERTEX_SHADER: u32 = 0x8B31;
const GL_FRAGMENT_SHADER: u32 = 0x8B30;
const GL_COMPILE_STATUS: u32 = 0x8B81;
const GL_LINK_STATUS: u32 = 0x8B82;
const GL_TEXTURE0: u32 = 0x84C0;
const GL_TRIANGLE_STRIP: u32 = 0x0005;
const GL_TRIANGLES: u32 = 0x0004;
const GL_STREAM_DRAW: u32 = 0x88E0;
const GL_UNPACK_ALIGNMENT: u32 = 0x0CF5;
const GL_RENDERER: u32 = 0x1F01;
const GL_VERSION: u32 = 0x1F02;
const GL_VENDOR: u32 = 0x1F00;
const GL_EXTENSIONS: u32 = 0x1F03;

type Gluint = u32;
type Glint = i32;
type Glsizei = i32;
type Glboolean = u8;
type Glchar = c_char;

#[link(name = "dl")]
extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}
const RTLD_NOW: c_int = 2;

type EglGetProcAddress = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type EglGetPlatformDisplay = unsafe extern "C" fn(u32, *mut c_void, *const i32) -> *mut c_void;
type EglGetDisplay = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type EglInitialize = unsafe extern "C" fn(*mut c_void, *mut i32, *mut i32) -> u32;
type EglQueryString = unsafe extern "C" fn(*mut c_void, u32) -> *const c_char;
type EglBindApi = unsafe extern "C" fn(u32) -> u32;
type EglGetCurrentContext = unsafe extern "C" fn() -> *mut c_void;
type EglDestroyContext = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;
type EglChooseConfig =
    unsafe extern "C" fn(*mut c_void, *const i32, *mut *mut c_void, i32, *mut i32) -> u32;
type EglCreateContext =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *const i32) -> *mut c_void;
type EglMakeCurrent =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> u32;
type EglGetError = unsafe extern "C" fn() -> i32;
type EglSwapInterval = unsafe extern "C" fn(*mut c_void, i32) -> u32;
type EglCreatePlatformWindowSurface =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *const i32) -> *mut c_void;
type EglCreateWindowSurface =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *const i32) -> *mut c_void;
type EglDestroySurface = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;
type EglSwapBuffers = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;
type EglSwapBuffersWithDamage =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *const i32, i32) -> u32;
type WlEglWindowCreate = unsafe extern "C" fn(*mut c_void, i32, i32) -> *mut c_void;
type WlEglWindowResize = unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32);
type WlEglWindowDestroy = unsafe extern "C" fn(*mut c_void);
// `eglCreateImageKHR` ma atrybuty 32-bitowe (w odróżnieniu od 1.5 `eglCreateImage`
// z `EGLAttrib` 64-bit); używamy wariantu KHR dla importu dmabuf i testów.
type EglCreateImage =
    unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void, *const i32) -> *mut c_void;
type EglDestroyImage = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;
type EglQueryDmaBufFormats = unsafe extern "C" fn(*mut c_void, i32, *mut i32, *mut i32) -> u32;
type EglQueryDmaBufModifiers =
    unsafe extern "C" fn(*mut c_void, i32, i32, *mut u64, *mut u32, *mut i32) -> u32;
type EglExportDmaBuf =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut i32, *mut i32, *mut i32) -> u32;
type EglExportDmaBufQuery =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut i32, *mut i32, *mut u64) -> u32;
type GlEglImageTargetTexture2D = unsafe extern "C" fn(u32, *mut c_void);

type GlGetString = unsafe extern "C" fn(u32) -> *const u8;
type GlGenTextures = unsafe extern "C" fn(i32, *mut Gluint);
type GlDeleteTextures = unsafe extern "C" fn(i32, *const Gluint);
type GlBindTexture = unsafe extern "C" fn(u32, Gluint);
type GlTexImage2D = unsafe extern "C" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
type GlTexSubImage2D = unsafe extern "C" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
type GlTexParameteri = unsafe extern "C" fn(u32, u32, i32);
type GlActiveTexture = unsafe extern "C" fn(u32);
type GlPixelStorei = unsafe extern "C" fn(u32, i32);
type GlGenFramebuffers = unsafe extern "C" fn(i32, *mut Gluint);
type GlDeleteFramebuffers = unsafe extern "C" fn(i32, *const Gluint);
type GlBindFramebuffer = unsafe extern "C" fn(u32, Gluint);
type GlFramebufferTexture2D = unsafe extern "C" fn(u32, u32, u32, Gluint, i32);
type GlCheckFramebufferStatus = unsafe extern "C" fn(u32) -> u32;
type GlViewport = unsafe extern "C" fn(i32, i32, i32, i32);
type GlScissor = unsafe extern "C" fn(i32, i32, i32, i32);
type GlClearColor = unsafe extern "C" fn(f32, f32, f32, f32);
type GlClear = unsafe extern "C" fn(u32);
type GlEnable = unsafe extern "C" fn(u32);
type GlDisable = unsafe extern "C" fn(u32);
type GlBlendFunc = unsafe extern "C" fn(u32, u32);
type GlGenBuffers = unsafe extern "C" fn(i32, *mut Gluint);
type GlDeleteBuffers = unsafe extern "C" fn(i32, *const Gluint);
type GlBindBuffer = unsafe extern "C" fn(u32, Gluint);
type GlBufferData = unsafe extern "C" fn(u32, isize, *const c_void, u32);
type GlCreateShader = unsafe extern "C" fn(u32) -> Gluint;
type GlShaderSource = unsafe extern "C" fn(Gluint, i32, *const *const Glchar, *const i32);
type GlCompileShader = unsafe extern "C" fn(Gluint);
type GlGetShaderiv = unsafe extern "C" fn(Gluint, u32, *mut Glint);
type GlGetShaderInfoLog = unsafe extern "C" fn(Gluint, Glsizei, *mut Glsizei, *mut Glchar);
type GlCreateProgram = unsafe extern "C" fn() -> Gluint;
type GlDeleteProgram = unsafe extern "C" fn(Gluint);
type GlDeleteShader = unsafe extern "C" fn(Gluint);
type GlAttachShader = unsafe extern "C" fn(Gluint, Gluint);
type GlLinkProgram = unsafe extern "C" fn(Gluint);
type GlGetProgramiv = unsafe extern "C" fn(Gluint, u32, *mut Glint);
type GlGetProgramInfoLog = unsafe extern "C" fn(Gluint, Glsizei, *mut Glsizei, *mut Glchar);
type GlUseProgram = unsafe extern "C" fn(Gluint);
type GlGetUniformLocation = unsafe extern "C" fn(Gluint, *const Glchar) -> Glint;
type GlGetAttribLocation = unsafe extern "C" fn(Gluint, *const Glchar) -> Glint;
type GlUniform1i = unsafe extern "C" fn(Glint, i32);
type GlUniform1f = unsafe extern "C" fn(Glint, f32);
type GlUniform2f = unsafe extern "C" fn(Glint, f32, f32);
type GlUniform4f = unsafe extern "C" fn(Glint, f32, f32, f32, f32);
type GlVertexAttribPointer = unsafe extern "C" fn(Gluint, i32, u32, Glboolean, i32, *const c_void);
type GlEnableVertexAttribArray = unsafe extern "C" fn(Gluint);
type GlDrawArrays = unsafe extern "C" fn(u32, i32, i32);
type GlReadPixels = unsafe extern "C" fn(i32, i32, i32, i32, u32, u32, *mut c_void);
type GlFinish = unsafe extern "C" fn();

/// GPU context information (diagnostics, `gpu_probe`, startup log).
#[derive(Debug, Clone)]
pub struct GpuInfo {
    pub renderer: String,
    pub vendor: String,
    pub version: String,
    pub egl_vendor: String,
    pub egl_version: String,
    /// Combined EGL + GL extension strings.
    pub extensions: String,
}

impl GpuInfo {
    /// Whether `dmabuf` buffer import is available (GPU clients).
    pub fn has_dma_buf_import(&self) -> bool {
        has_ext(&self.extensions, "EGL_EXT_image_dma_buf_import")
    }
}

fn has_ext(all: &str, name: &str) -> bool {
    all.split_whitespace().any(|e| e == name)
}

struct WaylandEgl {
    egl_window: *mut c_void,
    surface: *mut c_void,
    resize: WlEglWindowResize,
    destroy_window: WlEglWindowDestroy,
    destroy_surface: EglDestroySurface,
    swap_buffers: EglSwapBuffers,
    swap_buffers_with_damage: Option<EglSwapBuffersWithDamage>,
}

struct Gl {
    /// Kept only so the context lives for the entire lifetime of the renderer.
    dpy: *mut c_void,
    _ctx: *mut c_void,
    /// Native Wayland `wl_egl_window` + `EGLSurface` when presenting zero-copy.
    wayland: Option<WaylandEgl>,
    /// Switching the context back to this renderer.
    ///
    /// Each `GpuRenderer` creates its **own** context, and `eglMakeCurrent` acts
    /// per thread — after creating the second renderer (second monitor), the
    /// last one's context is active. Without another `eglMakeCurrent`, the first monitor
    /// would draw objects from a foreign context: garbage, flicker and content in the wrong
    /// size. With a single output (nested) the problem did not occur.
    make_current: EglMakeCurrent,
    get_current_context: Option<EglGetCurrentContext>,
    destroy_context: Option<EglDestroyContext>,
    get_error: EglGetError,
    /// `dmabuf` import (EGL 1.5 / `EGL_KHR_image_base`).
    create_image: Option<EglCreateImage>,
    destroy_image: Option<EglDestroyImage>,
    /// `glEGLImageTargetTexture2DOES` (`GL_OES_EGL_image`).
    egl_image_texture: Option<GlEglImageTargetTexture2D>,
    query_formats: Option<EglQueryDmaBufFormats>,
    query_modifiers: Option<EglQueryDmaBufModifiers>,
    /// Texture export to `dmabuf` — only for import round-trip tests.
    #[allow(dead_code)]
    export_image: Option<EglExportDmaBuf>,
    #[allow(dead_code)]
    export_query: Option<EglExportDmaBufQuery>,
    gen_textures: GlGenTextures,
    delete_textures: GlDeleteTextures,
    bind_texture: GlBindTexture,
    tex_image_2d: GlTexImage2D,
    tex_sub_image_2d: GlTexSubImage2D,
    tex_parameteri: GlTexParameteri,
    active_texture: GlActiveTexture,
    pixel_storei: GlPixelStorei,
    gen_framebuffers: GlGenFramebuffers,
    delete_framebuffers: GlDeleteFramebuffers,
    bind_framebuffer: GlBindFramebuffer,
    framebuffer_texture_2d: GlFramebufferTexture2D,
    check_framebuffer_status: GlCheckFramebufferStatus,
    viewport: GlViewport,
    scissor: GlScissor,
    clear_color: GlClearColor,
    clear: GlClear,
    enable: GlEnable,
    disable: GlDisable,
    blend_func: GlBlendFunc,
    gen_buffers: GlGenBuffers,
    delete_buffers: GlDeleteBuffers,
    bind_buffer: GlBindBuffer,
    buffer_data: GlBufferData,
    create_shader: GlCreateShader,
    shader_source: GlShaderSource,
    compile_shader: GlCompileShader,
    get_shaderiv: GlGetShaderiv,
    get_shader_info_log: GlGetShaderInfoLog,
    create_program: GlCreateProgram,
    delete_program: GlDeleteProgram,
    delete_shader: GlDeleteShader,
    attach_shader: GlAttachShader,
    link_program: GlLinkProgram,
    get_programiv: GlGetProgramiv,
    get_program_info_log: GlGetProgramInfoLog,
    use_program: GlUseProgram,
    get_uniform_location: GlGetUniformLocation,
    get_attrib_location: GlGetAttribLocation,
    uniform_1i: GlUniform1i,
    uniform_1f: GlUniform1f,
    uniform_2f: GlUniform2f,
    uniform_4f: GlUniform4f,
    vertex_attrib_pointer: GlVertexAttribPointer,
    enable_vertex_attrib_array: GlEnableVertexAttribArray,
    draw_arrays: GlDrawArrays,
    read_pixels: GlReadPixels,
    /// Waits for GPU work to finish — required before exporting `dmabuf` to scanout.
    finish: GlFinish,
    /// `GL_EXT_texture_rg`: single-channel R8/RED textures for the grayscale glyph atlas.
    texture_rg: bool,
}

impl Gl {
    fn open() -> Result<(Self, GpuInfo), String> {
        Self::open_internal(None)
    }

    /// Opens an EGL/GLES2 context bound directly to a Wayland `wl_surface` via
    /// `libwayland-egl.so.1` for zero-copy `eglSwapBuffers` presentation.
    unsafe fn open_wayland(
        wl_display: *mut c_void,
        wl_surface: *mut c_void,
        width: u32,
        height: u32,
    ) -> Result<(Self, GpuInfo), String> {
        if wl_display.is_null() || wl_surface.is_null() {
            return Err("null Wayland display/surface".to_owned());
        }
        Self::open_internal(Some((wl_display, wl_surface, width.max(1), height.max(1))))
    }

    fn open_internal(
        wayland_target: Option<(*mut c_void, *mut c_void, u32, u32)>,
    ) -> Result<(Self, GpuInfo), String> {
        let egl_lib = dlopen_cstr("libEGL.so.1")
            .or_else(|| dlopen_cstr("libEGL.so"))
            .ok_or("brak libEGL")?;
        let gles_lib = dlopen_cstr("libGLESv2.so.2")
            .or_else(|| dlopen_cstr("libGLESv2.so"))
            .ok_or("brak libGLESv2")?;

        unsafe {
            let get_proc: EglGetProcAddress =
                std::mem::transmute(sym(egl_lib, "eglGetProcAddress")?);
            let get_platform_display: Option<EglGetPlatformDisplay> =
                load_proc(get_proc, "eglGetPlatformDisplayEXT");
            let get_display: Option<EglGetDisplay> = load_proc(get_proc, "eglGetDisplay");

            let (dpy, wayland_libs) = if let Some((wl_dpy, wl_surf, w, h)) = wayland_target {
                let wl_egl_lib = dlopen_cstr("libwayland-egl.so.1")
                    .or_else(|| dlopen_cstr("libwayland-egl.so"))
                    .ok_or("brak libwayland-egl")?;
                let wl_create: WlEglWindowCreate =
                    std::mem::transmute(sym(wl_egl_lib, "wl_egl_window_create")?);
                let wl_resize: WlEglWindowResize =
                    std::mem::transmute(sym(wl_egl_lib, "wl_egl_window_resize")?);
                let wl_destroy: WlEglWindowDestroy =
                    std::mem::transmute(sym(wl_egl_lib, "wl_egl_window_destroy")?);
                let mut dpy = ptr::null_mut();
                if let Some(f) = get_platform_display {
                    dpy = f(EGL_PLATFORM_WAYLAND_KHR, wl_dpy, ptr::null());
                }
                if dpy.is_null() {
                    if let Some(f) = get_display {
                        dpy = f(wl_dpy);
                    }
                }
                (dpy, Some((wl_surf, w, h, wl_create, wl_resize, wl_destroy)))
            } else {
                let mut dpy = ptr::null_mut();
                if let Some(f) = get_platform_display {
                    dpy = f(EGL_PLATFORM_SURFACELESS_MESA, ptr::null_mut(), ptr::null());
                }
                if dpy.is_null() {
                    if let Some(f) = get_display {
                        dpy = f(ptr::null_mut());
                    }
                }
                (dpy, None)
            };
            if dpy.is_null() {
                return Err("nie udało się uzyskać EGLDisplay".to_owned());
            }

            let initialize: EglInitialize = std::mem::transmute(sym(egl_lib, "eglInitialize")?);
            let (mut maj, mut min) = (0, 0);
            if initialize(dpy, &mut maj, &mut min) == 0 {
                return Err("eglInitialize nie powiodło się".to_owned());
            }
            let query: EglQueryString = std::mem::transmute(sym(egl_lib, "eglQueryString")?);
            let bind_api: EglBindApi = std::mem::transmute(sym(egl_lib, "eglBindAPI")?);
            let choose: EglChooseConfig = std::mem::transmute(sym(egl_lib, "eglChooseConfig")?);
            let create_context: EglCreateContext =
                std::mem::transmute(sym(egl_lib, "eglCreateContext")?);
            let make_current: EglMakeCurrent = std::mem::transmute(sym(egl_lib, "eglMakeCurrent")?);
            let get_error: EglGetError = std::mem::transmute(sym(egl_lib, "eglGetError")?);
            let destroy_context: Option<EglDestroyContext> =
                load_proc(get_proc, "eglDestroyContext")
                    .or_else(|| dlsym_fn(egl_lib, "eglDestroyContext"));

            if bind_api(EGL_OPENGL_ES_API) == 0 {
                return Err(format!("eglBindAPI: 0x{:x}", get_error()));
            }
            let surface_candidates: &[u32] = if wayland_libs.is_some() {
                &[EGL_WINDOW_BIT]
            } else {
                &[EGL_WINDOW_BIT, EGL_PBUFFER_BIT, 0]
            };
            let mut config = ptr::null_mut();
            let mut n = 0;
            for &bits in surface_candidates {
                let attribs: [i32; 13] = [
                    EGL_SURFACE_TYPE as i32,
                    bits as i32,
                    EGL_RENDERABLE_TYPE as i32,
                    EGL_OPENGL_ES2_BIT as i32,
                    EGL_RED_SIZE as i32,
                    8,
                    EGL_GREEN_SIZE as i32,
                    8,
                    EGL_BLUE_SIZE as i32,
                    8,
                    EGL_ALPHA_SIZE as i32,
                    8,
                    EGL_NONE as i32,
                ];
                if choose(dpy, attribs.as_ptr(), &mut config, 1, &mut n) != 0 && n >= 1 {
                    break;
                }
            }
            if n < 1 || config.is_null() {
                return Err(format!("eglChooseConfig: 0x{:x}", get_error()));
            }
            let ctx_attribs: [i32; 3] = [EGL_CONTEXT_CLIENT_VERSION as i32, 2, EGL_NONE as i32];
            let ctx = create_context(dpy, config, ptr::null_mut(), ctx_attribs.as_ptr());
            if ctx.is_null() {
                return Err(format!("eglCreateContext: 0x{:x}", get_error()));
            }

            let wayland = if let Some((wl_surf, w, h, wl_create, wl_resize, wl_destroy)) =
                wayland_libs
            {
                let create_platform_surface: Option<EglCreatePlatformWindowSurface> =
                    load_proc(get_proc, "eglCreatePlatformWindowSurfaceEXT");
                let create_window_surface: EglCreateWindowSurface =
                    std::mem::transmute(sym(egl_lib, "eglCreateWindowSurface")?);
                let destroy_surface: EglDestroySurface =
                    std::mem::transmute(sym(egl_lib, "eglDestroySurface")?);
                let swap_buffers: EglSwapBuffers =
                    std::mem::transmute(sym(egl_lib, "eglSwapBuffers")?);
                let swap_buffers_with_damage: Option<EglSwapBuffersWithDamage> =
                    load_proc(get_proc, "eglSwapBuffersWithDamageKHR")
                        .or_else(|| load_proc(get_proc, "eglSwapBuffersWithDamageEXT"));

                let egl_window = wl_create(wl_surf, w as i32, h as i32);
                if egl_window.is_null() {
                    if let Some(dc) = destroy_context {
                        dc(dpy, ctx);
                    }
                    return Err("wl_egl_window_create nie powiodło się".to_owned());
                }
                let mut egl_surface = ptr::null_mut();
                if let Some(f) = create_platform_surface {
                    egl_surface = f(dpy, config, egl_window, ptr::null());
                }
                if egl_surface.is_null() {
                    egl_surface = create_window_surface(dpy, config, egl_window, ptr::null());
                }
                if egl_surface.is_null() {
                    wl_destroy(egl_window);
                    if let Some(dc) = destroy_context {
                        dc(dpy, ctx);
                    }
                    return Err(format!("eglCreateWindowSurface: 0x{:x}", get_error()));
                }
                if make_current(dpy, egl_surface, egl_surface, ctx) == 0 {
                    destroy_surface(dpy, egl_surface);
                    wl_destroy(egl_window);
                    if let Some(dc) = destroy_context {
                        dc(dpy, ctx);
                    }
                    return Err(format!("eglMakeCurrent (wayland): 0x{:x}", get_error()));
                }
                // Non-blocking swap: our own `wl_surface.frame` callback drives VSync in
                // `libluna-platform`, so `eglSwapBuffers` must never block inside EGL.
                if let Some(p) = load_proc::<EglSwapInterval>(get_proc, "eglSwapInterval") {
                    p(dpy, 0);
                }
                Some(WaylandEgl {
                    egl_window,
                    surface: egl_surface,
                    resize: wl_resize,
                    destroy_window: wl_destroy,
                    destroy_surface,
                    swap_buffers,
                    swap_buffers_with_damage,
                })
            } else {
                if let Some(p) = load_proc::<EglSwapInterval>(get_proc, "eglSwapInterval") {
                    p(dpy, 0);
                }
                if make_current(dpy, ptr::null_mut(), ptr::null_mut(), ctx) == 0 {
                    if let Some(dc) = destroy_context {
                        dc(dpy, ctx);
                    }
                    return Err(format!("eglMakeCurrent: 0x{:x}", get_error()));
                }
                None
            };

            macro_rules! glfn {
                ($name:literal) => {
                    load_proc(get_proc, $name)
                        .or_else(|| dlsym_fn(gles_lib, $name))
                        .ok_or_else(|| format!("brak funkcji {}", $name))?
                };
            }
            let get_string: GlGetString = glfn!("glGetString");
            let info = GpuInfo {
                renderer: cstr_u8(get_string(GL_RENDERER)),
                vendor: cstr_u8(get_string(GL_VENDOR)),
                version: cstr_u8(get_string(GL_VERSION)),
                egl_vendor: cstr(query(dpy, EGL_VENDOR)),
                egl_version: cstr(query(dpy, EGL_VERSION)),
                extensions: format!(
                    "{} {}",
                    cstr_u8(get_string(GL_EXTENSIONS)),
                    cstr(query(dpy, EGL_EXTENSIONS))
                ),
            };
            let texture_rg = has_ext(&info.extensions, "GL_EXT_texture_rg");

            Ok((
                Self {
                    dpy,
                    _ctx: ctx,
                    wayland,
                    make_current,
                    get_current_context: load_proc(get_proc, "eglGetCurrentContext")
                        .or_else(|| dlsym_fn(egl_lib, "eglGetCurrentContext")),
                    destroy_context,
                    get_error,
                    create_image: load_proc(get_proc, "eglCreateImageKHR"),
                    destroy_image: load_proc(get_proc, "eglDestroyImage")
                        .or_else(|| dlsym_fn(egl_lib, "eglDestroyImage")),
                    egl_image_texture: load_proc(get_proc, "glEGLImageTargetTexture2DOES"),
                    query_formats: load_proc(get_proc, "eglQueryDmaBufFormatsEXT"),
                    query_modifiers: load_proc(get_proc, "eglQueryDmaBufModifiersEXT"),
                    export_image: load_proc(get_proc, "eglExportDMABUFImageMESA"),
                    export_query: load_proc(get_proc, "eglExportDMABUFImageQueryMESA"),
                    gen_textures: glfn!("glGenTextures"),
                    delete_textures: glfn!("glDeleteTextures"),
                    bind_texture: glfn!("glBindTexture"),
                    tex_image_2d: glfn!("glTexImage2D"),
                    tex_sub_image_2d: glfn!("glTexSubImage2D"),
                    tex_parameteri: glfn!("glTexParameteri"),
                    active_texture: glfn!("glActiveTexture"),
                    pixel_storei: glfn!("glPixelStorei"),
                    gen_framebuffers: glfn!("glGenFramebuffers"),
                    delete_framebuffers: glfn!("glDeleteFramebuffers"),
                    bind_framebuffer: glfn!("glBindFramebuffer"),
                    framebuffer_texture_2d: glfn!("glFramebufferTexture2D"),
                    check_framebuffer_status: glfn!("glCheckFramebufferStatus"),
                    viewport: glfn!("glViewport"),
                    scissor: glfn!("glScissor"),
                    clear_color: glfn!("glClearColor"),
                    clear: glfn!("glClear"),
                    enable: glfn!("glEnable"),
                    disable: glfn!("glDisable"),
                    blend_func: glfn!("glBlendFunc"),
                    gen_buffers: glfn!("glGenBuffers"),
                    delete_buffers: glfn!("glDeleteBuffers"),
                    bind_buffer: glfn!("glBindBuffer"),
                    buffer_data: glfn!("glBufferData"),
                    create_shader: glfn!("glCreateShader"),
                    shader_source: glfn!("glShaderSource"),
                    compile_shader: glfn!("glCompileShader"),
                    get_shaderiv: glfn!("glGetShaderiv"),
                    get_shader_info_log: glfn!("glGetShaderInfoLog"),
                    create_program: glfn!("glCreateProgram"),
                    delete_program: glfn!("glDeleteProgram"),
                    delete_shader: glfn!("glDeleteShader"),
                    attach_shader: glfn!("glAttachShader"),
                    link_program: glfn!("glLinkProgram"),
                    get_programiv: glfn!("glGetProgramiv"),
                    get_program_info_log: glfn!("glGetProgramInfoLog"),
                    use_program: glfn!("glUseProgram"),
                    get_uniform_location: glfn!("glGetUniformLocation"),
                    get_attrib_location: glfn!("glGetAttribLocation"),
                    uniform_1i: glfn!("glUniform1i"),
                    uniform_1f: glfn!("glUniform1f"),
                    uniform_2f: glfn!("glUniform2f"),
                    uniform_4f: glfn!("glUniform4f"),
                    vertex_attrib_pointer: glfn!("glVertexAttribPointer"),
                    enable_vertex_attrib_array: glfn!("glEnableVertexAttribArray"),
                    draw_arrays: glfn!("glDrawArrays"),
                    read_pixels: glfn!("glReadPixels"),
                    finish: glfn!("glFinish"),
                    texture_rg,
                },
                info,
            ))
        }
    }

    fn error(&self) -> i32 {
        unsafe { (self.get_error)() }
    }
}

/// Whether the GPU is available (without creating a renderer). The result is cached.
pub fn available() -> bool {
    info().is_some()
}

/// GPU context information (cached for the whole process).
pub fn info() -> Option<GpuInfo> {
    static INFO: std::sync::OnceLock<Option<GpuInfo>> = std::sync::OnceLock::new();
    INFO.get_or_init(|| Gl::open().ok().map(|(_, info)| info))
        .clone()
}

/// Whether `dmabuf` import is available (EGL + `GL_OES_EGL_image` + formats).
pub fn dmabuf_supported() -> bool {
    !dmabuf_formats().is_empty()
}

/// DRM formats and their modifiers supported by EGL (cached per process).
///
/// The list is empty when `dmabuf` import is unavailable — then Selene does not advertise
/// `zwp_linux_dmabuf_v1` and clients stay on `wl_shm`.
pub fn dmabuf_formats() -> Vec<(u32, Vec<u64>)> {
    static CACHE: std::sync::OnceLock<Vec<(u32, Vec<u64>)>> = std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| {
            let Ok((gl, info)) = Gl::open() else {
                return Vec::new();
            };
            if !info.has_dma_buf_import() {
                return Vec::new();
            }
            let (Some(query_formats), Some(query_modifiers)) =
                (gl.query_formats, gl.query_modifiers)
            else {
                return Vec::new();
            };
            let dpy = gl.dpy;
            let mut count = 0i32;
            if unsafe { query_formats(dpy, 0, ptr::null_mut(), &mut count) } == 0 || count <= 0 {
                return Vec::new();
            }
            let mut formats = vec![0i32; count as usize];
            if unsafe { query_formats(dpy, count, formats.as_mut_ptr(), &mut count) } == 0 {
                return Vec::new();
            }
            formats.truncate(count.max(0) as usize);
            let mut out = Vec::with_capacity(formats.len());
            for format in formats {
                let format = format as u32;
                let mut n = 0i32;
                let mut mods = Vec::new();
                if unsafe {
                    query_modifiers(
                        dpy,
                        format as i32,
                        0,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        &mut n,
                    )
                } != 0
                    && n > 0
                {
                    let mut values = vec![0u64; n as usize];
                    let mut external = vec![0u32; n as usize];
                    if unsafe {
                        query_modifiers(
                            dpy,
                            format as i32,
                            n,
                            values.as_mut_ptr(),
                            external.as_mut_ptr(),
                            &mut n,
                        )
                    } != 0
                    {
                        values.truncate(n.max(0) as usize);
                        external.truncate(n.max(0) as usize);
                        mods = values
                            .into_iter()
                            .zip(external)
                            .filter_map(|(m, ext)| (ext == 0).then_some(m))
                            .collect();
                    }
                }
                // Brak modyfikatorów = format obsługiwany tylko z niejawnym układem.
                if mods.is_empty() {
                    mods.push(u64::MAX);
                }
                out.push((format, mods));
            }
            out
        })
        .clone()
}

fn dlopen_cstr(name: &str) -> Option<*mut c_void> {
    let c = std::ffi::CString::new(name).ok()?;
    let h = unsafe { dlopen(c.as_ptr(), RTLD_NOW) };
    (!h.is_null()).then_some(h)
}

unsafe fn sym(handle: *mut c_void, name: &str) -> Result<*mut c_void, String> {
    let c = std::ffi::CString::new(name).map_err(|_| "zła nazwa symbolu".to_owned())?;
    let p = dlsym(handle, c.as_ptr());
    if p.is_null() {
        Err(format!("brak symbolu {name}"))
    } else {
        Ok(p)
    }
}

unsafe fn load_proc<T: Copy>(get_proc: EglGetProcAddress, name: &str) -> Option<T> {
    let c = std::ffi::CString::new(name).ok()?;
    let p = get_proc(c.as_ptr());
    if p.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy::<*mut c_void, T>(&p))
    }
}

unsafe fn dlsym_fn<T: Copy>(handle: *mut c_void, name: &str) -> Option<T> {
    let c = std::ffi::CString::new(name).ok()?;
    let p = dlsym(handle, c.as_ptr());
    if p.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy::<*mut c_void, T>(&p))
    }
}

fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

fn cstr_u8(p: *const u8) -> String {
    cstr(p as *const c_char)
}

/// Textured shader (images + CPU layers) with rectangular/rounded clipping.
struct TexProgram {
    id: Gluint,
    pos: Gluint,
    screen: Glint,
    rect: Glint,
    clip: Glint,
    round: Glint,
    round_r: Glint,
    tex: Glint,
}

/// Batched shape shader (rectangles, rounding, borders, circles, segments) via SDF.
///
/// All per-shape state travels as vertex attributes, so consecutive shapes share
/// one draw call instead of one uniform update + `glDrawArrays` each.
struct ShapeProgram {
    id: Gluint,
    pos: Gluint,
    rect: Gluint,
    color: Gluint,
    params: Gluint,
    line: Gluint,
    clip: Gluint,
    round: Gluint,
    screen: Glint,
}

const VS: &str = "\
attribute vec2 pos;
uniform vec2 screen;
uniform vec4 rect;
varying vec2 local;
void main() {
    vec2 p = rect.xy + pos * rect.zw;
    local = p;
    // screen.y > 0: offscreen FBO (row 0 = top for readback without flip).
    // screen.y < 0: native Wayland EGL window (standard OpenGL NDC y=+1 at top).
    float ny = screen.y > 0.0 ? (p.y / screen.y * 2.0 - 1.0) : (1.0 - p.y / (-screen.y) * 2.0);
    gl_Position = vec4(p.x / screen.x * 2.0 - 1.0, ny, 0.0, 1.0);
}";

const FS_TEX: &str = "\
precision highp float;
varying vec2 local;
uniform sampler2D tex;
uniform vec4 rect;
uniform vec4 clip;
// Clip zaokrąglony: xy = początek, zw = rozmiar, round_r = promień.
uniform vec4 round;
uniform float round_r;
float sd_round(vec2 p, vec2 size, float r) {
    r = min(r, min(size.x, size.y) * 0.5);
    vec2 q = abs(p - size * 0.5) - (size * 0.5 - vec2(r));
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
void main() {
    if (local.x < clip.x || local.y < clip.y ||
        local.x > clip.x + clip.z || local.y > clip.y + clip.w) discard;
    vec2 uv = (local - rect.xy) / rect.zw;
    float a = 1.0;
    if (round.z > 0.0 && round.w > 0.0 && round_r > 0.0) {
        float d = sd_round(local - round.xy, round.zw, round_r);
        a = clamp(0.5 - d, 0.0, 1.0);
        if (a <= 0.0) discard;
    }
    gl_FragColor = texture2D(tex, uv) * a;
}";

const VS_SHAPE: &str = "\
attribute vec2 pos;
attribute vec4 rect;
attribute vec4 color;
attribute vec4 params;
attribute vec4 line;
attribute vec4 clip;
attribute vec4 round;
uniform vec2 screen;
varying vec2 local;
varying vec4 vrect;
varying vec4 vcolor;
varying vec4 vparams;
varying vec4 vline;
varying vec4 vclip;
varying vec4 vround;
void main() {
    local = pos;
    vrect = rect;
    vcolor = color;
    vparams = params;
    vline = line;
    vclip = clip;
    vround = round;
    float ny = screen.y > 0.0 ? (pos.y / screen.y * 2.0 - 1.0) : (1.0 - pos.y / (-screen.y) * 2.0);
    gl_Position = vec4(pos.x / screen.x * 2.0 - 1.0, ny, 0.0, 1.0);
}";

const FS_SHAPE: &str = "\
precision highp float;
varying vec2 local;
varying vec4 vrect;
varying vec4 vcolor;
varying vec4 vparams;
varying vec4 vline;
varying vec4 vclip;
varying vec4 vround;
float sd_round(vec2 p, vec2 size, float r) {
    r = min(r, min(size.x, size.y) * 0.5);
    vec2 q = abs(p - size * 0.5) - (size * 0.5 - vec2(r));
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
float sd_segment(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a, ba = b - a;
    float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h);
}
void main() {
    if (local.x < vclip.x || local.y < vclip.y ||
        local.x > vclip.x + vclip.z || local.y > vclip.y + vclip.w) discard;
    float mode = vparams.x;
    float radius = vparams.y;
    float border = vparams.z;
    float round_r = vparams.w;
    float d;
    if (mode < 0.5) {
        // Zwykły prostokąt: pełne krycie w całym quadzie (bez SDF).
        d = -1.0;
    } else if (mode < 1.5) {
        d = sd_round(local - vrect.xy, vrect.zw, radius);
    } else if (mode < 2.5) {
        d = abs(sd_round(local - vrect.xy, vrect.zw, radius) + border * 0.5) - border * 0.5;
    } else if (mode < 4.5) {
        // Okrąg: środek quada to środek okręgu (mode 3/4).
        vec2 cc = vrect.xy + vrect.zw * 0.5;
        float dd = length(local - cc) - radius;
        if (mode < 3.5) {
            d = dd;
        } else {
            d = abs(dd + border * 0.5) - border * 0.5;
        }
    } else {
        // Odcinek z zaokrąglonymi końcami: radius = połowa grubości.
        d = sd_segment(local, vline.xy, vline.zw) - radius;
    }
    float a = clamp(0.5 - d, 0.0, 1.0);
    if (vround.z > 0.0 && vround.w > 0.0 && round_r > 0.0) {
        float rd = sd_round(local - vround.xy, vround.zw, round_r);
        a *= clamp(0.5 - rd, 0.0, 1.0);
    }
    gl_FragColor = vcolor * a;
}";

/// Batched glyph shader: samples coverage/colour from the atlas and applies text colour.
///
/// Every glyph carries its quad, UV, colour and clip in vertex attributes — one draw
/// call renders a whole run (or several consecutive runs) from the same atlas page.
const VS_GLYPH: &str = "\
attribute vec2 pos;
attribute vec2 uv;
attribute vec4 color;
attribute vec4 clip;
attribute vec4 round;
attribute float round_r;
uniform vec2 screen;
varying vec2 local;
varying vec2 vuv;
varying vec4 vcolor;
varying vec4 vclip;
varying vec4 vround;
varying float vround_r;
void main() {
    local = pos;
    vuv = uv;
    vcolor = color;
    vclip = clip;
    vround = round;
    vround_r = round_r;
    float ny = screen.y > 0.0 ? (pos.y / screen.y * 2.0 - 1.0) : (1.0 - pos.y / (-screen.y) * 2.0);
    gl_Position = vec4(pos.x / screen.x * 2.0 - 1.0, ny, 0.0, 1.0);
}";

const FS_GLYPH: &str = "\
precision highp float;
varying vec2 local;
varying vec2 vuv;
varying vec4 vcolor;
varying vec4 vclip;
varying vec4 vround;
varying float vround_r;
uniform sampler2D tex;
uniform float color_glyph;
uniform float single_channel;
float sd_round(vec2 p, vec2 size, float r) {
    r = min(r, min(size.x, size.y) * 0.5);
    vec2 q = abs(p - size * 0.5) - (size * 0.5 - vec2(r));
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
void main() {
    if (local.x < vclip.x || local.y < vclip.y ||
        local.x > vclip.x + vclip.z || local.y > vclip.y + vclip.w) discard;
    vec4 texel = texture2D(tex, vuv);
    float a = mix(texel.a, texel.r, single_channel);
    float cov = 1.0;
    if (vround.z > 0.0 && vround.w > 0.0 && vround_r > 0.0) {
        float d = sd_round(local - vround.xy, vround.zw, vround_r);
        cov = clamp(0.5 - d, 0.0, 1.0);
    }
    if (color_glyph > 0.5) {
        // Kolorowa bitmapa jest premnożona — skalujemy ją tylko kryciem tekstu.
        gl_FragColor = texel * (vcolor.a * cov);
    } else {
        gl_FragColor = vcolor * (a * cov);
    }
}";

/// Filled polygon shader: absolute positions + up to three planes
/// of the contour edges (`xy` = normal, `z` = offset). Internal triangulation
/// edges get an "infinitely far" plane, so they do not create seams.
const VS_TRI: &str = "\
attribute vec2 pos;
attribute vec3 e1;
attribute vec3 e2;
attribute vec3 e3;
uniform vec2 screen;
varying vec2 local;
varying vec3 edge1;
varying vec3 edge2;
varying vec3 edge3;
void main() {
    local = pos;
    edge1 = e1;
    edge2 = e2;
    edge3 = e3;
    float ny = screen.y > 0.0 ? (pos.y / screen.y * 2.0 - 1.0) : (1.0 - pos.y / (-screen.y) * 2.0);
    gl_Position = vec4(pos.x / screen.x * 2.0 - 1.0, ny, 0.0, 1.0);
}";

const FS_TRI: &str = "\
precision highp float;
varying vec2 local;
varying vec3 edge1;
varying vec3 edge2;
varying vec3 edge3;
uniform vec4 color;
uniform vec4 clip;
uniform vec4 round;
uniform float round_r;
float sd_round(vec2 p, vec2 size, float r) {
    r = min(r, min(size.x, size.y) * 0.5);
    vec2 q = abs(p - size * 0.5) - (size * 0.5 - vec2(r));
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
void main() {
    if (local.x < clip.x || local.y < clip.y ||
        local.x > clip.x + clip.z || local.y > clip.y + clip.w) discard;
    // Odległość do najbliższej krawędzi OBRYSU (wewnątrz < 0) — 1 px AA
    // tylko na brzegu wielokąta, bez szwów na wewnętrznych przekątnych.
    float d = max(max(dot(edge1.xy, local) + edge1.z,
                      dot(edge2.xy, local) + edge2.z),
                      dot(edge3.xy, local) + edge3.z);
    float a = clamp(0.5 - d, 0.0, 1.0);
    if (round.z > 0.0 && round.w > 0.0 && round_r > 0.0) {
        float rd = sd_round(local - round.xy, round.zw, round_r);
        a *= clamp(0.5 - rd, 0.0, 1.0);
    }
    gl_FragColor = color * a;
}";

enum TexOwner {
    Image(Weak<ImageData>),
    Dmabuf(Weak<DmabufImage>),
}

impl TexOwner {
    #[inline]
    fn alive(&self) -> bool {
        match self {
            Self::Image(w) => w.strong_count() > 0,
            Self::Dmabuf(w) => w.strong_count() > 0,
        }
    }

    #[inline]
    fn matches_image(&self, data: &Arc<ImageData>) -> bool {
        matches!(self, Self::Image(w) if w.strong_count() > 0 && ptr::eq(w.as_ptr(), Arc::as_ptr(data)))
    }

    #[inline]
    fn matches_dmabuf(&self, data: &Arc<DmabufImage>) -> bool {
        matches!(self, Self::Dmabuf(w) if w.strong_count() > 0 && ptr::eq(w.as_ptr(), Arc::as_ptr(data)))
    }
}

struct Tex {
    id: Gluint,
    w: u32,
    h: u32,
    /// Last frame in which the texture was used (eviction).
    used: u64,
    /// `EGLImage` to destroy together with the texture (`null` for CPU textures).
    egl_image: *mut c_void,
    /// Weak reference pinning the `ArcInner` allocation (prevents raw-pointer ABA
    /// collisions and enables immediate VRAM eviction as soon as the `Arc` drops).
    owner: TexOwner,
}

#[inline]
fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.width() > 0.0
        && a.height() > 0.0
        && b.width() > 0.0
        && b.height() > 0.0
        && a.x() < b.right()
        && a.right() > b.x()
        && a.y() < b.bottom()
        && a.bottom() > b.y()
}

#[inline]
fn rect_union(a: Rect, b: Rect) -> Rect {
    let x0 = a.x().min(b.x());
    let y0 = a.y().min(b.y());
    let x1 = a.right().max(b.right());
    let y1 = a.bottom().max(b.bottom());
    Rect::from_xywh(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

#[inline]
fn rect_intersect(a: Rect, b: Rect) -> Rect {
    let x0 = a.x().max(b.x());
    let y0 = a.y().max(b.y());
    let x1 = a.right().min(b.right());
    let y1 = a.bottom().min(b.bottom());
    Rect::from_xywh(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

/// Batched glyph shader from the atlas (text without CPU layers).
struct GlyphProgram {
    id: Gluint,
    pos: Gluint,
    uv: Gluint,
    color: Gluint,
    clip: Gluint,
    round: Gluint,
    round_r: Gluint,
    screen: Glint,
    color_glyph: Glint,
    single_channel: Glint,
    tex: Glint,
}

/// Filled polygon triangle program (dynamic vertices).
struct TriProgram {
    id: Gluint,
    pos: Gluint,
    e1: Gluint,
    e2: Gluint,
    e3: Gluint,
    screen: Glint,
    color: Glint,
    clip: Glint,
    round: Glint,
    round_r: Glint,
}

impl Gl {
    #[inline]
    fn is_window(&self) -> bool {
        self.wayland.is_some()
    }

    /// Sets this context as current in the given thread.
    ///
    /// Called before every GL operation of the renderer: multiple monitors cannot be
    /// handled with one context (each `GpuRenderer` has its own), and a thread has
    /// only one active context — without this the second monitor drew into objects
    /// of the first one (flicker, wrong content/resolution).
    fn bind(&self) {
        let surface = self
            .wayland
            .as_ref()
            .map_or(ptr::null_mut(), |wl| wl.surface);
        // SAFETY: `dpy`, `surface` and `_ctx` live as long as `Gl`.
        unsafe {
            (self.make_current)(self.dpy, surface, surface, self._ctx);
        }
    }
}

impl Drop for Gl {
    fn drop(&mut self) {
        // SAFETY: `_ctx` and `wayland` belong to this `Gl`; unbind only when it is
        // the current context of this thread, and destroy `EGLSurface` before `wl_egl_window`.
        unsafe {
            if self
                .get_current_context
                .is_some_and(|current| current() == self._ctx)
            {
                (self.make_current)(self.dpy, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            }
            if let Some(wl) = self.wayland.take() {
                (wl.destroy_surface)(self.dpy, wl.surface);
                if let Some(destroy) = self.destroy_context {
                    destroy(self.dpy, self._ctx);
                }
                (wl.destroy_window)(wl.egl_window);
            } else if let Some(destroy) = self.destroy_context {
                destroy(self.dpy, self._ctx);
            }
        }
    }
}

/// Frame exported from the GPU as `dmabuf` — input for zero-copy scanout.
///
/// The `fd`s belong to the caller: they must live as long as the framebuffer used
/// by `AddFB2WithModifiers` for scanning.
pub struct ExportedFrame {
    pub width: u32,
    pub height: u32,
    /// `DRM_FORMAT_*` code returned by EGL (e.g. `ABGR8888`).
    pub fourcc: u32,
    pub modifier: u64,
    /// `(fd, offset, stride)` of consecutive planes.
    pub planes: Vec<(OwnedFd, u32, u32)>,
}

/// GPU backend profiling counters (per frame or cumulative).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GpuStats {
    pub frames: u64,
    pub commands: u64,
    /// All `glDrawArrays` calls issued in the frame.
    pub draw_calls: u64,
    /// Batched geometry/glyph batches submitted (`<= draw_calls`).
    pub batches: u64,
    pub glyphs: u64,
    pub glyph_cache_hits: u64,
    pub glyph_cache_misses: u64,
    pub texture_uploads: u64,
    pub atlas_pages: u32,
    /// CPU scene processing + geometry/glyph batch building (ms).
    pub cpu_commands_ms: f32,
    /// Time spent in the finish/readback path (best GPU frame-time proxy).
    pub finish_ms: f32,
    pub readback_ms: f32,
}

/// GPU backend: EGL surfaceless + GLES2, output via readback.
pub struct GpuRenderer {
    gl: Gl,
    width: u32,
    height: u32,
    fbo: Gluint,
    out_tex: Gluint,
    /// Second set (FBO + texture) — ping-pong for zero-copy scanout.
    fbo2: Gluint,
    out_tex2: Gluint,
    vbo: Gluint,
    /// Dynamic polygon triangle buffer (11 f32 per vertex).
    tri_vbo: Gluint,
    /// Scratch buffer: prepared vertices for `TriProgram`.
    tri_verts: Vec<f32>,
    /// Dynamic vertex buffer for batched SDF shapes (26 f32 per vertex).
    shape_vbo: Gluint,
    shape_verts: Vec<f32>,
    /// Dynamic vertex buffer for batched glyph quads (17 f32 per vertex).
    glyph_vbo: Gluint,
    glyph_verts: Vec<f32>,
    /// Texture/kind currently accumulated in `glyph_verts`.
    glyph_batch: Option<(Gluint, bool, bool)>,
    /// Bounding boxes of glyph runs queued in `glyph_verts` (used to allow
    /// non-overlapping shapes to batch into `shape_verts` without breaking batches).
    glyph_run_bounds: Vec<Rect>,
    /// Union of `glyph_run_bounds` for O(1) non-overlap rejection.
    glyph_union: Option<Rect>,
    tex_prog: TexProgram,
    shape_prog: ShapeProgram,
    glyph_prog: GlyphProgram,
    tri_prog: TriProgram,
    /// Paths (`StrokeLine`/`StrokePolyline`/`FillPolygon`) natively on the GPU.
    /// `LUNA_GPU_CPU_PATHS=1` forces the old CPU layer (diagnostics/fallback).
    native_paths: bool,
    text: TextEngine,
    /// Whether the text engine uses the monospace face (terminal/editor).
    ///
    /// Whether the text engine uses a fixed-width font (terminal/editor).
    mono: bool,
    /// Single-channel (R8/ALPHA) grayscale glyph atlas pages.
    gray_atlas: AtlasSet,
    /// RGBA8 colour glyph (emoji) atlas pages.
    color_atlas: AtlasSet,
    glyphs: HashMap<GlyphKey, Glyph>,
    /// Buffer for rasterizing CPU layers (vectors), allocated lazily only when a
    /// command actually falls back to CPU rasterization.
    layer: Option<SoftwareRenderer>,
    textures: HashMap<usize, Tex>,
    frame: u64,
    pixels: Vec<u8>,
    /// Scratch buffer for reading a frame fragment (without row padding).
    scratch: Vec<u8>,
    /// Whether the active FBO passed completeness validation in `create_targets`.
    target_ready: bool,
    /// Whether the FBO holds a previous frame (so partial-damage `GL_SCISSOR_TEST` is valid).
    has_frame: bool,
    /// Cached `LUNA_GPU_STATS` environment flag (avoids per-frame env lookups).
    gpu_stats_enabled: bool,
    /// When `true`, `draw` does **not** do a readback — the frame stays in the texture and goes
    /// to scanout as `dmabuf` (zero-copy). `data()` is then stale;
    /// screenshots call `readback_full()`.
    scanout_only: bool,
    /// Damage given by `draw_damage` (logical pixels), waiting for `finish`.
    next_damage: Option<Rect>,
    /// Region actually read back from the GPU in the last frame (physical pixels).
    last_readback: Option<Rect>,
    /// `glReadPixels` time from the last frame (diagnostics).
    readback_ms: f32,
    /// Last frame counters and cumulative counters.
    last_stats: GpuStats,
    total_stats: GpuStats,
}

impl GpuRenderer {
    /// Creates a renderer (error = no EGL/context — caller should use CPU).
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        Self::with_text(width, height, TextEngine::system(), false)
    }

    /// Like [`GpuRenderer::new`], but with a fixed-width font.
    pub fn new_mono(width: u32, height: u32) -> Result<Self, String> {
        Self::with_text(width, height, TextEngine::mono(), true)
    }

    /// Creates a GPU renderer bound directly to a native Wayland `wl_surface` via
    /// `wl_egl_window` + `eglSwapBuffers` (zero-copy: no `glReadPixels`, no `wl_shm`).
    ///
    /// # Safety
    /// `wl_display` and `wl_surface` must be valid libwayland client pointers that
    /// remain alive until this `GpuRenderer` is dropped.
    pub unsafe fn new_wayland(
        wl_display: *mut c_void,
        wl_surface: *mut c_void,
        width: u32,
        height: u32,
        mono: bool,
    ) -> Result<Self, String> {
        let (gl, _info) = Gl::open_wayland(wl_display, wl_surface, width, height)?;
        let text = if mono {
            TextEngine::mono()
        } else {
            TextEngine::system()
        };
        Self::with_gl(gl, width, height, text, mono)
    }

    fn with_text(width: u32, height: u32, text: TextEngine, mono: bool) -> Result<Self, String> {
        let (gl, _info) = Gl::open()?;
        Self::with_gl(gl, width, height, text, mono)
    }

    fn with_gl(
        gl: Gl,
        width: u32,
        height: u32,
        text: TextEngine,
        mono: bool,
    ) -> Result<Self, String> {
        unsafe {
            (gl.pixel_storei)(GL_UNPACK_ALIGNMENT, 1);
            (gl.disable)(0x0B44); // GL_CULL_FACE
        }
        let tex_prog = TexProgram::new(&gl)?;
        let shape_prog = ShapeProgram::new(&gl)?;
        let glyph_prog = GlyphProgram::new(&gl)?;
        let tri_prog = TriProgram::new(&gl)?;
        let vbo = unsafe {
            let mut vbo = 0;
            (gl.gen_buffers)(1, &mut vbo);
            (gl.bind_buffer)(GL_ARRAY_BUFFER, vbo);
            let verts: [f32; 8] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            (gl.buffer_data)(
                GL_ARRAY_BUFFER,
                std::mem::size_of_val(&verts) as isize,
                verts.as_ptr() as *const c_void,
                GL_STATIC_DRAW,
            );
            vbo
        };
        let tri_vbo = unsafe {
            let mut b = 0;
            (gl.gen_buffers)(1, &mut b);
            b
        };
        let shape_vbo = unsafe {
            let mut b = 0;
            (gl.gen_buffers)(1, &mut b);
            b
        };
        let glyph_vbo = unsafe {
            let mut b = 0;
            (gl.gen_buffers)(1, &mut b);
            b
        };
        let mut renderer = Self {
            gl,
            width: width.max(1),
            height: height.max(1),
            fbo: 0,
            out_tex: 0,
            fbo2: 0,
            out_tex2: 0,
            vbo,
            tri_vbo,
            tri_verts: Vec::new(),
            shape_vbo,
            shape_verts: Vec::new(),
            glyph_vbo,
            glyph_verts: Vec::new(),
            glyph_batch: None,
            glyph_run_bounds: Vec::new(),
            glyph_union: None,
            tex_prog,
            shape_prog,
            glyph_prog,
            tri_prog,
            native_paths: std::env::var("LUNA_GPU_CPU_PATHS")
                .map(|v| v.is_empty() || v == "0")
                .unwrap_or(true),
            text,
            mono,
            layer: None,
            textures: HashMap::new(),
            gray_atlas: AtlasSet::new(),
            color_atlas: AtlasSet::new(),
            glyphs: HashMap::new(),
            frame: 0,
            pixels: Vec::new(),
            scratch: Vec::new(),
            target_ready: false,
            has_frame: false,
            gpu_stats_enabled: std::env::var("LUNA_GPU_STATS").is_ok(),
            scanout_only: false,
            next_damage: None,
            last_readback: None,
            readback_ms: 0.0,
            last_stats: GpuStats::default(),
            total_stats: GpuStats::default(),
        };
        if renderer.gl.is_window() {
            // Wayland `wl_egl_window`: renders straight into default FBO 0 (no offscreen
            // FBO texture, no CPU `pixels` readback buffer).
            renderer.target_ready = true;
        } else {
            renderer.create_targets();
        }
        Ok(renderer)
    }

    #[inline]
    fn screen_uniform(&self) -> (f32, f32) {
        let h = self.height as f32;
        (self.width as f32, if self.gl.is_window() { -h } else { h })
    }

    /// Enables scanout mode without readback (the frame stays in the GPU buffer).
    ///
    /// When disabling, we read the last frame into `data()` — otherwise a fallback
    /// after zero-copy rejection would present a buffer we did not draw into.
    pub fn set_scanout_only(&mut self, on: bool) {
        if self.scanout_only && !on {
            self.readback_full();
        }
        self.scanout_only = on;
        if on && self.fbo2 == 0 {
            self.gl.bind();
            let (tex2, fbo2) = Self::alloc_fbo(&self.gl, self.width, self.height);
            self.out_tex2 = tex2;
            self.fbo2 = fbo2;
            self.target_ready = self.target_ready && self.target_ok();
        }
    }

    /// Reads the entire frame from the GPU into `data()` — needed e.g. for screenshots
    /// when the renderer runs in scanout mode (without readback in `draw`).
    pub fn readback_full(&mut self) {
        self.gl.bind();
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 {
            return;
        }
        self.gl.bind();
        // `self.fbo` to bufor, do którego **naprawdę** rysowaliśmy: zamiana celów
        // (ping-pong) dzieje się na początku `draw`, nie na końcu, więc odczyt
        // trafia w bieżącą klatkę, a nie w pustą sprzed dwóch prezentacji.
        unsafe {
            (self.gl.bind_framebuffer)(GL_FRAMEBUFFER, self.fbo);
            (self.gl.read_pixels)(
                0,
                0,
                w as i32,
                h as i32,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                self.pixels.as_mut_ptr() as *mut c_void,
            );
            (self.gl.finish)();
        }
        self.last_readback = Some(Rect::from_xywh(0.0, 0.0, f64::from(w), f64::from(h)));
    }

    /// Exports the **last drawn** frame as `dmabuf` (zero-copy scanout).
    ///
    /// Path: target texture → `EGLImage` (`EGL_KHR_gl_texture_2D_image`) →
    /// `EGL_MESA_image_dma_buf_export`. `glFinish` before export guarantees that
    /// the kernel will not start scanning the buffer before the GPU finishes writing it.
    ///
    /// `None` = the driver cannot do this (then the caller stays on readback).
    /// Returned `fd`s belong to the caller.
    pub fn export_dmabuf(&mut self) -> Option<ExportedFrame> {
        let (Some(create), Some(query), Some(export), Some(destroy)) = (
            self.gl.create_image,
            self.gl.export_query,
            self.gl.export_image,
            self.gl.destroy_image,
        ) else {
            return None;
        };
        let (w, h, tex) = (self.width, self.height, self.out_tex);
        if w == 0 || h == 0 || tex == 0 {
            return None;
        }
        self.gl.bind();
        const EGL_GL_TEXTURE_2D_KHR: u32 = 0x30B1;
        const EGL_GL_TEXTURE_LEVEL_KHR: u32 = 0x30BC;
        unsafe {
            (self.gl.finish)();
            let attrs: [i32; 3] = [EGL_GL_TEXTURE_LEVEL_KHR as i32, 0, EGL_NONE as i32];
            let egl_image = create(
                self.gl.dpy,
                self.gl._ctx,
                EGL_GL_TEXTURE_2D_KHR,
                tex as *mut c_void,
                attrs.as_ptr(),
            );
            if egl_image.is_null() {
                return None;
            }
            let (mut fourcc, mut planes, mut modifier) = (0i32, 1i32, 0u64);
            let ok = query(
                self.gl.dpy,
                egl_image,
                &mut fourcc,
                &mut planes,
                &mut modifier,
            );
            if ok == 0 || !(1..=4).contains(&planes) {
                destroy(self.gl.dpy, egl_image);
                return None;
            }
            let mut out = Vec::with_capacity(planes as usize);
            for _ in 0..planes {
                let (mut fd, mut stride, mut offset) = (0i32, 0i32, 0i32);
                if export(self.gl.dpy, egl_image, &mut fd, &mut stride, &mut offset) == 0 || fd < 0
                {
                    destroy(self.gl.dpy, egl_image);
                    return None;
                }
                out.push((
                    OwnedFd::from_raw_fd(fd),
                    offset.max(0) as u32,
                    stride.max(0) as u32,
                ));
            }
            destroy(self.gl.dpy, egl_image);
            Some(ExportedFrame {
                width: w,
                height: h,
                fourcc: fourcc.max(0) as u32,
                modifier,
                planes: out,
            })
        }
    }

    fn alloc_fbo(gl: &Gl, w: u32, h: u32) -> (Gluint, Gluint) {
        unsafe {
            let mut tex = 0;
            (gl.gen_textures)(1, &mut tex);
            (gl.bind_texture)(GL_TEXTURE_2D, tex);
            (gl.tex_image_2d)(
                GL_TEXTURE_2D,
                0,
                GL_RGBA as i32,
                w as i32,
                h as i32,
                0,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                ptr::null(),
            );
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR as i32);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as i32);
            let mut fbo = 0;
            (gl.gen_framebuffers)(1, &mut fbo);
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, fbo);
            (gl.framebuffer_texture_2d)(
                GL_FRAMEBUFFER,
                GL_COLOR_ATTACHMENT0,
                GL_TEXTURE_2D,
                tex,
                0,
            );
            (tex, fbo)
        }
    }

    fn create_targets(&mut self) {
        self.gl.bind();
        let (w, h) = (self.width, self.height);
        unsafe {
            if self.out_tex != 0 {
                (self.gl.delete_textures)(1, &self.out_tex);
            }
            if self.fbo != 0 {
                (self.gl.delete_framebuffers)(1, &self.fbo);
            }
            if self.out_tex2 != 0 {
                (self.gl.delete_textures)(1, &self.out_tex2);
            }
            if self.fbo2 != 0 {
                (self.gl.delete_framebuffers)(1, &self.fbo2);
            }
        }
        let (tex, fbo) = Self::alloc_fbo(&self.gl, w, h);
        self.out_tex = tex;
        self.fbo = fbo;
        let mut ready = self.target_ok();
        if self.scanout_only {
            let (tex2, fbo2) = Self::alloc_fbo(&self.gl, w, h);
            self.out_tex2 = tex2;
            self.fbo2 = fbo2;
            ready = ready && self.target_ok();
        } else {
            self.out_tex2 = 0;
            self.fbo2 = 0;
        }
        self.target_ready = ready;
        self.has_frame = false;
        self.pixels = vec![0; (w * h * 4) as usize];
    }

    fn target_ok(&self) -> bool {
        unsafe { (self.gl.check_framebuffer_status)(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE }
    }

    fn begin(&mut self, background: Color, scissor: Option<(i32, i32, i32, i32)>) {
        unsafe {
            (self.gl.bind_framebuffer)(GL_FRAMEBUFFER, self.fbo);
            (self.gl.viewport)(0, 0, self.width as i32, self.height as i32);
            if let Some((x, y, w, h)) = scissor {
                (self.gl.enable)(0x0C11); // GL_SCISSOR_TEST
                (self.gl.scissor)(x, y, w, h);
            } else {
                (self.gl.disable)(0x0C11); // GL_SCISSOR_TEST
            }
            let [r, g, b, a] = background.to_rgba8();
            let a = f32::from(a) / 255.0;
            (self.gl.clear_color)(
                f32::from(r) / 255.0 * a,
                f32::from(g) / 255.0 * a,
                f32::from(b) / 255.0 * a,
                a,
            );
            (self.gl.clear)(GL_COLOR_BUFFER_BIT);
            (self.gl.enable)(GL_BLEND);
            (self.gl.blend_func)(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
        }
    }

    /// Draws a texture in a rectangle (physical coordinates).
    #[allow(clippy::too_many_arguments)]
    fn draw_texture(&mut self, tex: Gluint, rect: Rect, clip: Rect, round: Option<(Rect, f64)>) {
        let p = &self.tex_prog;
        unsafe {
            (self.gl.use_program)(p.id);
            (self.gl.bind_buffer)(GL_ARRAY_BUFFER, self.vbo);
            (self.gl.enable_vertex_attrib_array)(p.pos);
            (self.gl.vertex_attrib_pointer)(p.pos, 2, GL_FLOAT, 0, 0, ptr::null());
            (self.gl.active_texture)(GL_TEXTURE0);
            (self.gl.bind_texture)(GL_TEXTURE_2D, tex);
            (self.gl.uniform_1i)(p.tex, 0);
            let (sw, sh) = self.screen_uniform();
            (self.gl.uniform_2f)(p.screen, sw, sh);
            (self.gl.uniform_4f)(
                p.rect,
                rect.x() as f32,
                rect.y() as f32,
                rect.width() as f32,
                rect.height() as f32,
            );
            (self.gl.uniform_4f)(
                p.clip,
                clip.x() as f32,
                clip.y() as f32,
                clip.width() as f32,
                clip.height() as f32,
            );
            match round {
                Some((r, radius)) => {
                    (self.gl.uniform_4f)(
                        p.round,
                        r.x() as f32,
                        r.y() as f32,
                        r.width() as f32,
                        r.height() as f32,
                    );
                    (self.gl.uniform_1f)(p.round_r, radius as f32);
                }
                None => {
                    (self.gl.uniform_4f)(p.round, 0.0, 0.0, 0.0, 0.0);
                    (self.gl.uniform_1f)(p.round_r, 0.0);
                }
            }
            (self.gl.draw_arrays)(GL_TRIANGLE_STRIP, 0, 4);
            self.note_draw_call();
        }
    }

    /// Queues one SDF shape quad into the current shape batch.
    #[allow(clippy::too_many_arguments)]
    fn draw_shape(
        &mut self,
        rect: Rect,
        color: Color,
        mode: i32,
        radius: f64,
        border: f64,
        clip: Rect,
        round: Option<(Rect, f64)>,
    ) {
        self.draw_shape_ext(rect, color, mode, radius, border, clip, round, [0.0; 4]);
    }

    #[inline]
    fn glyph_overlaps(&self, rect: Rect) -> bool {
        let Some(union) = self.glyph_union else {
            return false;
        };
        if !rects_overlap(rect, union) {
            return false;
        }
        // When many text runs accumulate, fall back to the union check to stay O(1).
        if self.glyph_run_bounds.len() > 256 {
            return true;
        }
        self.glyph_run_bounds
            .iter()
            .any(|&b| rects_overlap(rect, b))
    }

    fn record_glyph_bounds(&mut self, bounds: Rect) {
        if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return;
        }
        self.glyph_union = Some(match self.glyph_union {
            Some(prev) => rect_union(prev, bounds),
            None => bounds,
        });
        if self.glyph_run_bounds.len() <= 256 {
            self.glyph_run_bounds.push(bounds);
        }
    }

    /// Appends a shape quad (6 vertices, constant attributes) to the batch.
    #[allow(clippy::too_many_arguments)]
    fn draw_shape_ext(
        &mut self,
        rect: Rect,
        color: Color,
        mode: i32,
        radius: f64,
        border: f64,
        clip: Rect,
        round: Option<(Rect, f64)>,
        line: [f32; 4],
    ) {
        // Non-overlapping shapes batch into `shape_verts` (flushed before `glyph_verts`),
        // avoiding a GL program switch + draw call on every interleaved list row / card.
        // Only when a shape overlaps previously queued glyphs do we flush to keep exact z-order.
        if !self.glyph_verts.is_empty() {
            let visible = rect_intersect(rect, clip);
            if self.glyph_overlaps(visible) {
                self.flush_shapes();
                self.flush_glyphs();
            }
        }
        const STRIDE: usize = 26;
        let [r, g, b, a] = color.to_rgba8();
        let af = f32::from(a) / 255.0;
        let cr = f32::from(r) / 255.0 * af;
        let cg = f32::from(g) / 255.0 * af;
        let cb = f32::from(b) / 255.0 * af;
        let (rx, ry, rw, rh) = (
            rect.x() as f32,
            rect.y() as f32,
            rect.width() as f32,
            rect.height() as f32,
        );
        let (cx, cy, cw, ch) = (
            clip.x() as f32,
            clip.y() as f32,
            clip.width() as f32,
            clip.height() as f32,
        );
        let (rx2, ry2, rw2, rh2, rr) = match round {
            Some((rr, radius)) => (
                rr.x() as f32,
                rr.y() as f32,
                rr.width() as f32,
                rr.height() as f32,
                radius as f32,
            ),
            None => (0.0, 0.0, 0.0, 0.0, 0.0),
        };
        let x0 = rx;
        let y0 = ry;
        let x1 = rx + rw;
        let y1 = ry + rh;
        let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y0), (x1, y1), (x0, y1)];
        let v = &mut self.shape_verts;
        v.reserve(6 * STRIDE);
        for (x, y) in corners {
            v.extend_from_slice(&[
                x,
                y,
                rx,
                ry,
                rw,
                rh,
                cr,
                cg,
                cb,
                af,
                mode as f32,
                radius as f32,
                border as f32,
                rr,
                line[0],
                line[1],
                line[2],
                line[3],
                cx,
                cy,
                cw,
                ch,
                rx2,
                ry2,
                rw2,
                rh2,
            ]);
        }
    }

    /// Uploads and draws all queued SDF shape quads in one call.
    fn flush_shapes(&mut self) {
        const STRIDE: usize = 26;
        if self.shape_verts.is_empty() {
            return;
        }
        let verts = std::mem::take(&mut self.shape_verts);
        let p = &self.shape_prog;
        let stride = (STRIDE * std::mem::size_of::<f32>()) as i32;
        let f = std::mem::size_of::<f32>();
        unsafe {
            (self.gl.use_program)(p.id);
            (self.gl.bind_buffer)(GL_ARRAY_BUFFER, self.shape_vbo);
            (self.gl.buffer_data)(
                GL_ARRAY_BUFFER,
                (verts.len() * f) as isize,
                verts.as_ptr() as *const c_void,
                GL_STREAM_DRAW,
            );
            let attrs: [(Gluint, i32, usize); 7] = [
                (p.pos, 2, 0),
                (p.rect, 4, 2),
                (p.color, 4, 6),
                (p.params, 4, 10),
                (p.line, 4, 14),
                (p.clip, 4, 18),
                (p.round, 4, 22),
            ];
            for (loc, size, offset) in attrs {
                (self.gl.enable_vertex_attrib_array)(loc);
                (self.gl.vertex_attrib_pointer)(
                    loc,
                    size,
                    GL_FLOAT,
                    0,
                    stride,
                    (offset * f) as *const c_void,
                );
            }
            let (sw, sh) = self.screen_uniform();
            (self.gl.uniform_2f)(p.screen, sw, sh);
            (self.gl.draw_arrays)(GL_TRIANGLES, 0, (verts.len() / STRIDE) as i32);
        }
        self.shape_verts = verts;
        self.shape_verts.clear();
        self.note_draw_call();
        self.last_stats.batches += 1;
    }

    /// Draws a line segment with rounded caps (a capsule) natively on the GPU.
    ///
    /// `from`/`to`/`width` are in logical coordinates, `k` is the output scale.
    /// The shape is computed via SDF in the fragment shader, so edges are smoothed without
    /// a CPU layer (previously the entire `StrokeLine` went to `tiny-skia`).
    #[allow(clippy::too_many_arguments)]
    fn draw_capsule(
        &mut self,
        from: Point,
        to: Point,
        width: f64,
        color: Color,
        k: f64,
        clip: Rect,
        round: Option<(Rect, f64)>,
    ) {
        let half = width * k * 0.5;
        if half <= 0.0 || color.a <= 0.0 {
            return;
        }
        let (ax, ay) = (from.x * k, from.y * k);
        let (bx, by) = (to.x * k, to.y * k);
        let pad = half + 1.0;
        let x0 = ax.min(bx) - pad;
        let y0 = ay.min(by) - pad;
        let x1 = ax.max(bx) + pad;
        let y1 = ay.max(by) + pad;
        self.draw_shape_ext(
            Rect::from_xywh(x0, y0, x1 - x0, y1 - y0),
            color,
            5,
            half,
            0.0,
            clip,
            round,
            [ax as f32, ay as f32, bx as f32, by as f32],
        );
    }

    /// Triangulates the polygon into `self.tri_verts`; `false` = hand the command to CPU.
    fn build_triangles(&mut self, points: &[Point], k: f64) -> bool {
        let mut out = std::mem::take(&mut self.tri_verts);
        out.clear();
        let ok = tessellate_polygon(points, k, &mut out);
        self.tri_verts = out;
        ok
    }

    /// Draws triangles prepared in `build_triangles` (11 f32 per vertex:
    /// `x, y`, then three edge planes `nx, ny, c`).
    fn draw_triangles(&mut self, color: Color, clip: Rect, round: Option<(Rect, f64)>) {
        const STRIDE: usize = 11;
        let verts = &self.tri_verts;
        if verts.is_empty() || verts.len() % (STRIDE * 3) != 0 {
            return;
        }
        let p = &self.tri_prog;
        let [r, g, b, a] = color.to_rgba8();
        let af = f32::from(a) / 255.0;
        let stride = (STRIDE * std::mem::size_of::<f32>()) as i32;
        let f = std::mem::size_of::<f32>();
        unsafe {
            (self.gl.use_program)(p.id);
            (self.gl.bind_buffer)(GL_ARRAY_BUFFER, self.tri_vbo);
            (self.gl.buffer_data)(
                GL_ARRAY_BUFFER,
                (verts.len() * f) as isize,
                verts.as_ptr() as *const c_void,
                GL_STREAM_DRAW,
            );
            (self.gl.enable_vertex_attrib_array)(p.pos);
            (self.gl.vertex_attrib_pointer)(p.pos, 2, GL_FLOAT, 0, stride, ptr::null());
            (self.gl.enable_vertex_attrib_array)(p.e1);
            (self.gl.vertex_attrib_pointer)(p.e1, 3, GL_FLOAT, 0, stride, (2 * f) as *const c_void);
            (self.gl.enable_vertex_attrib_array)(p.e2);
            (self.gl.vertex_attrib_pointer)(p.e2, 3, GL_FLOAT, 0, stride, (5 * f) as *const c_void);
            (self.gl.enable_vertex_attrib_array)(p.e3);
            (self.gl.vertex_attrib_pointer)(p.e3, 3, GL_FLOAT, 0, stride, (8 * f) as *const c_void);
            let (sw, sh) = self.screen_uniform();
            (self.gl.uniform_2f)(p.screen, sw, sh);
            (self.gl.uniform_4f)(
                p.color,
                f32::from(r) / 255.0 * af,
                f32::from(g) / 255.0 * af,
                f32::from(b) / 255.0 * af,
                af,
            );
            (self.gl.uniform_4f)(
                p.clip,
                clip.x() as f32,
                clip.y() as f32,
                clip.width() as f32,
                clip.height() as f32,
            );
            match round {
                Some((rr, radius)) => {
                    (self.gl.uniform_4f)(
                        p.round,
                        rr.x() as f32,
                        rr.y() as f32,
                        rr.width() as f32,
                        rr.height() as f32,
                    );
                    (self.gl.uniform_1f)(p.round_r, radius as f32);
                }
                None => {
                    (self.gl.uniform_4f)(p.round, 0.0, 0.0, 0.0, 0.0);
                    (self.gl.uniform_1f)(p.round_r, 0.0);
                }
            }
            (self.gl.draw_arrays)(GL_TRIANGLES, 0, (verts.len() / STRIDE) as i32);
            self.note_draw_call();
        }
    }

    fn destroy_tex_entry(&self, tex: Tex) {
        unsafe {
            (self.gl.delete_textures)(1, &tex.id);
            if !tex.egl_image.is_null() {
                if let Some(destroy) = self.gl.destroy_image {
                    destroy(self.gl.dpy, tex.egl_image);
                }
            }
        }
    }

    fn image_texture(&mut self, data: &Arc<ImageData>) -> Gluint {
        let key = Arc::as_ptr(data) as usize;
        let frame = self.frame;
        if let Some(t) = self.textures.get_mut(&key) {
            if t.owner.matches_image(data)
                && t.w == data.width
                && t.h == data.height
                && data.rgba.len() >= (t.w * t.h * 4) as usize
            {
                t.used = frame;
                return t.id;
            }
        }
        if let Some(old) = self.textures.remove(&key) {
            self.destroy_tex_entry(old);
        }
        if data.width == 0
            || data.height == 0
            || data.rgba.len() < (data.width * data.height * 4) as usize
        {
            return 0;
        }
        let id = upload_texture(&self.gl, data.width, data.height, &data.rgba);
        self.last_stats.texture_uploads += 1;
        self.textures.insert(
            key,
            Tex {
                id,
                w: data.width,
                h: data.height,
                used: frame,
                egl_image: ptr::null_mut(),
                owner: TexOwner::Image(Arc::downgrade(data)),
            },
        );
        id
    }

    /// Imports a client `dmabuf` as a texture (lazily, cached per `Arc`).
    fn dmabuf_texture(&mut self, data: &Arc<DmabufImage>) -> Gluint {
        let key = Arc::as_ptr(data) as usize;
        let frame = self.frame;
        if let Some(t) = self.textures.get_mut(&key) {
            if t.owner.matches_dmabuf(data) {
                t.used = frame;
                return t.id;
            }
        }
        if let Some(old) = self.textures.remove(&key) {
            self.destroy_tex_entry(old);
        }
        let (Some(create), Some(target)) = (self.gl.create_image, self.gl.egl_image_texture) else {
            return 0;
        };
        let mut attribs: Vec<i32> = vec![
            EGL_WIDTH as i32,
            data.width as i32,
            EGL_HEIGHT as i32,
            data.height as i32,
            EGL_LINUX_DRM_FOURCC_EXT as i32,
            data.format as i32,
        ];
        // Kolejne plany mają stałe offsety w enumie EGL (0x3272, 0x3275, ...).
        const FD: [u32; 4] = [
            EGL_DMA_BUF_PLANE0_FD_EXT,
            EGL_DMA_BUF_PLANE1_FD_EXT,
            EGL_DMA_BUF_PLANE2_FD_EXT,
            EGL_DMA_BUF_PLANE3_FD_EXT,
        ];
        const OFF: [u32; 4] = [
            EGL_DMA_BUF_PLANE0_OFFSET_EXT,
            EGL_DMA_BUF_PLANE1_OFFSET_EXT,
            EGL_DMA_BUF_PLANE2_OFFSET_EXT,
            EGL_DMA_BUF_PLANE3_OFFSET_EXT,
        ];
        const PITCH: [u32; 4] = [
            EGL_DMA_BUF_PLANE0_PITCH_EXT,
            EGL_DMA_BUF_PLANE1_PITCH_EXT,
            EGL_DMA_BUF_PLANE2_PITCH_EXT,
            EGL_DMA_BUF_PLANE3_PITCH_EXT,
        ];
        for (i, plane) in data.planes.iter().take(4).enumerate() {
            attribs.extend_from_slice(&[
                FD[i] as i32,
                plane.fd.as_raw_fd(),
                OFF[i] as i32,
                plane.offset as i32,
                PITCH[i] as i32,
                plane.stride as i32,
            ]);
        }
        // Modyfikator dla każdego planu (protokół wymaga wspólnego modyfikatora).
        // EGL wymaga pary lo/hi także dla planów 1–3, inaczej przyjmuje modyfikator
        // tylko dla płaszczyzny Y — obrazy YUV z tilingiem były importowane błędnie.
        const MOD_LO: [u32; 4] = [0x3443, 0x3445, 0x3447, 0x3449];
        const MOD_HI: [u32; 4] = [0x3444, 0x3446, 0x3448, 0x344A];
        if data.modifier != u64::MAX {
            for i in 0..data.planes.len().min(4) {
                attribs.extend_from_slice(&[
                    MOD_LO[i] as i32,
                    (data.modifier & 0xffff_ffff) as i32,
                    MOD_HI[i] as i32,
                    (data.modifier >> 32) as i32,
                ]);
            }
        }
        attribs.push(EGL_NONE as i32);
        let egl_image = unsafe {
            create(
                self.gl.dpy,
                EGL_NO_CONTEXT,
                EGL_LINUX_DMA_BUF_EXT,
                ptr::null_mut(),
                attribs.as_ptr(),
            )
        };
        if egl_image.is_null() {
            if std::env::var("LUNA_GPU_STATS").is_ok() {
                eprintln!(
                    "libluna-render: import dmabuf nieudany (format 0x{:08x}, modifier 0x{:016x})",
                    data.format, data.modifier
                );
            }
            return 0;
        }
        let id = unsafe {
            let mut tex = 0;
            (self.gl.gen_textures)(1, &mut tex);
            (self.gl.bind_texture)(GL_TEXTURE_2D, tex);
            target(GL_TEXTURE_2D, egl_image);
            (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR as i32);
            (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as i32);
            (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as i32);
            (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as i32);
            tex
        };
        self.textures.insert(
            key,
            Tex {
                id,
                w: data.width,
                h: data.height,
                used: frame,
                egl_image,
                owner: TexOwner::Dmabuf(Arc::downgrade(data)),
            },
        );
        if std::env::var("LUNA_GPU_STATS").is_ok() {
            eprintln!(
                "libluna-render: dmabuf {}x{} format=0x{:08x} → tekstura {id}",
                data.width, data.height, data.format
            );
        }
        id
    }

    /// Imports `dmabuf` and reads it back as premultiplied RGBA.
    ///
    /// Used for the client cursor: GPUI/Zed and some toolkits set the cursor
    /// with a GPU buffer rather than `wl_shm`. The cursor must have pixels on the CPU (DRM
    /// hardware plane and drawing in the scene), so we render it through the GPU to an FBO
    /// and do a readback. No EGL → `None` (the previous cursor image remains).
    /// Reads a `dmabuf` buffer (e.g. GPU cursor) into RGBA.
    ///
    /// The EGL context is **cached per thread**: previously each call
    /// created a new `GpuRenderer` (a new surfaceless context), and this happens
    /// synchronously in the protocol thread on every cursor shape change.
    /// A click changes the cursor (arrow ↔ I-beam), so creating a context
    /// on every click could freeze the whole session for tens of ms.
    /// The renderer grows only when a larger image arrives.
    pub fn dmabuf_to_rgba(data: &Arc<DmabufImage>) -> Option<Vec<u8>> {
        use std::cell::RefCell;
        thread_local! {
            static CURSOR_GPU: RefCell<Option<Box<GpuRenderer>>> = const { RefCell::new(None) };
        }
        let (w, h) = (data.width.max(1), data.height.max(1));
        CURSOR_GPU.with(|cell| {
            let mut slot = cell.borrow_mut();
            let need_new = slot
                .as_ref()
                .map(|r| r.width < w || r.height < h)
                .unwrap_or(true);
            if need_new {
                *slot = Some(Box::new(GpuRenderer::new(w, h).ok()?));
            }
            let renderer = slot.as_mut()?;
            let mut scene = Scene::new();
            scene.image_dmabuf(
                Rect::from_xywh(0.0, 0.0, f64::from(w), f64::from(h)),
                Arc::clone(data),
            );
            renderer.draw(&scene, 1.0, Color::rgba(0.0, 0.0, 0.0, 0.0));
            let (rw, rh) = (renderer.width, renderer.height);
            if rw == w && rh == h {
                return Some(renderer.data().to_vec());
            }
            // Cache bywa większy od kursora — wycinamy lewy-górny prostokąt
            // (wiersze mają `rw * 4` bajtów, a kursor tylko `w * 4`).
            let src = renderer.data();
            let mut out = Vec::with_capacity((w as usize) * (h as usize) * 4);
            for y in 0..h {
                let start = (y as usize) * (rw as usize) * 4;
                let end = start + (w as usize) * 4;
                out.extend_from_slice(&src[start..end]);
            }
            Some(out)
        })
    }

    fn evict_textures(&mut self) {
        let frame = self.frame;
        let dead_keys: Vec<usize> = self
            .textures
            .iter()
            .filter_map(|(&key, t)| {
                // Evict immediately once the `Arc<ImageData>`/`Arc<DmabufImage>` is dropped,
                // or after 120 unused frames for long-lived offscreen images.
                (!t.owner.alive() || frame.saturating_sub(t.used) > 120).then_some(key)
            })
            .collect();
        for key in dead_keys {
            if let Some(tex) = self.textures.remove(&key) {
                self.destroy_tex_entry(tex);
            }
        }
    }

    /// Draws text with glyphs from the atlas (positions in physical pixels).
    fn draw_text(&mut self, run: &TextRun, k: f64, clip_stack: &[(Rect, f64)]) {
        if run.text.is_empty() {
            return;
        }
        // Spójnie z rendererem CPU: rasteryzujemy glify w pełnych pikselach
        // fizycznych, zamiast obcinać ułamkowy rozmiar przy 125%.
        let px = (run.size * k).round();
        if px < 1.0 {
            return;
        }
        let screen = Rect::from_xywh(0.0, 0.0, self.width as f64, self.height as f64);
        let (clip, round) = clip_for(clip_stack, screen, k);
        let [cr, cg, cb, ca] = run.color.to_rgba8();
        let af = f32::from(ca) / 255.0;
        let color = (
            f32::from(cr) / 255.0 * af,
            f32::from(cg) / 255.0 * af,
            f32::from(cb) / 255.0 * af,
            af,
        );
        let mut pen = run.origin.x * k;
        let baseline = run.origin.y * k;
        // Shaping (bidi, ligatury, GPOS-kerning) daje te same pozycje co
        // `measure` — atlas tylko rasteryzuje gotowe glify.
        //
        // Shaping yields the same positions as `measure`; the atlas only
        // rasterises the resulting glyphs.
        let Some(shaped) = self
            .text
            .shape_shared_style(&run.text, px as f32, run.weight, run.italic)
        else {
            return;
        };
        let mut run_bbox: Option<Rect> = None;
        for glyph in shaped.iter() {
            let Some(g) =
                self.glyph_indexed_style(glyph.face, glyph.id, px as f32, run.weight, run.italic)
            else {
                continue;
            };
            if g.tw > 0 && g.th > 0 {
                // Glify muszą trafić na całkowite piksele: pozycja ułamkowa
                // próbkuje atlas między tekselami i rozmywa napisy. `pen` dalej
                // akumuluje dokładne `advance`, więc odstępy pozostają wierne,
                // a bitmapa ląduje 1:1 (atlas jest filtrowany `GL_NEAREST`).
                //
                // Glyphs must land on whole pixels: a fractional position would
                // sample between atlas texels and blur the text. `pen` still
                // accumulates the exact `advance`, keeping the spacing faithful
                // while the bitmap maps 1:1 (the atlas uses `GL_NEAREST`).
                let x = (pen + f64::from(glyph.dx) + f64::from(g.xmin)).round();
                let y = (baseline - f64::from(glyph.dy) - f64::from(g.th as i32 + g.ymin)).round();
                let rect = Rect::from_xywh(x, y, f64::from(g.tw), f64::from(g.th));
                let page = if g.color {
                    self.color_atlas.pages.get(g.page as usize)
                } else {
                    self.gray_atlas.pages.get(g.page as usize)
                };
                let Some(page) = page else {
                    continue;
                };
                let page_tex = page.tex;
                let single_channel = !g.color && self.gl.texture_rg;
                if self.push_glyph(g, rect, color, clip, round, page_tex, single_channel) {
                    run_bbox = None;
                }
                let visible = rect_intersect(rect, clip);
                if visible.width() > 0.0 && visible.height() > 0.0 {
                    run_bbox = Some(match run_bbox {
                        Some(prev) => rect_union(prev, visible),
                        None => visible,
                    });
                }
            }
            pen += f64::from(glyph.advance);
        }
        if let Some(bbox) = run_bbox {
            self.record_glyph_bounds(bbox);
        }
    }

    /// Returns a glyph from the cache, rasterizing it into the atlas if needed.
    /// `face` and `glyph` come from `TextEngine::shape`.
    ///
    /// `None` = no font (`TextEngine::none` mode).
    fn glyph_indexed_style(
        &mut self,
        face: usize,
        glyph: u32,
        px: f32,
        weight: u16,
        italic: bool,
    ) -> Option<Glyph> {
        let bold = weight >= libluna_core::style::weight::BOLD;
        let size_key = (px.max(1.0) * 2.0).round() as u32;
        let font_id = self.text.face_identity(face, weight, italic);
        let face_color = self.text.face_is_color(face, weight, italic);
        let mut flags = 0u16;
        if bold {
            flags |= GLYPH_FLAG_BOLD;
        }
        if italic {
            flags |= GLYPH_FLAG_ITALIC;
        }
        if face_color {
            flags |= GLYPH_FLAG_COLOR;
        }
        if self.text.hinted() {
            flags |= GLYPH_FLAG_HINTED;
        }
        let key: GlyphKey = (font_id, glyph, size_key, flags);
        if let Some(g) = self.glyphs.get(&key) {
            self.last_stats.glyph_cache_hits += 1;
            return Some(*g);
        }
        self.last_stats.glyph_cache_misses += 1;
        let raster = self
            .text
            .glyph_indexed_style(face, glyph, px, weight, italic)?;
        let (tw, th) = (raster.width as u32, raster.height as u32);
        let color = raster.rgba.is_some();
        let mut glyph = Glyph {
            page: 0,
            u: 0.0,
            v: 0.0,
            du: 0.0,
            dv: 0.0,
            tw: 0,
            th: 0,
            xmin: raster.xmin,
            ymin: raster.ymin,
            color,
        };
        // Glif bez bitmapy (spacja) zapamiętujemy od razu — tylko `advance`.
        if tw == 0 || th == 0 {
            self.glyphs.insert(key, glyph);
            return Some(glyph);
        }
        let slot = match self.alloc_atlas_slot(tw, th, color) {
            Some(slot) => slot,
            None => {
                // Wszystkie strony pełne — najpierw domykamy bieżący batch glifów
                // (korzysta jeszcze ze starych tekstur), potem czyścimy atlas.
                self.flush_glyphs();
                self.reset_atlas();
                self.alloc_atlas_slot(tw, th, color)?
            }
        };
        let (page, ax, ay, page_size) = slot;
        let format = if color {
            GL_RGBA
        } else if self.gl.texture_rg {
            GL_RED
        } else {
            GL_ALPHA
        };
        let data: &[u8] = match &raster.rgba {
            Some(rgba) => rgba.as_slice(),
            None => raster.coverage.as_slice(),
        };
        let page_tex = if color {
            self.color_atlas.pages[page as usize].tex
        } else {
            self.gray_atlas.pages[page as usize].tex
        };
        unsafe {
            (self.gl.bind_texture)(GL_TEXTURE_2D, page_tex);
            (self.gl.tex_sub_image_2d)(
                GL_TEXTURE_2D,
                0,
                ax as i32,
                ay as i32,
                tw as i32,
                th as i32,
                format,
                GL_UNSIGNED_BYTE,
                data.as_ptr() as *const c_void,
            );
        }
        self.last_stats.texture_uploads += 1;
        glyph.page = page;
        glyph.u = ax as f32 / page_size as f32;
        glyph.v = ay as f32 / page_size as f32;
        glyph.du = tw as f32 / page_size as f32;
        glyph.dv = th as f32 / page_size as f32;
        glyph.tw = tw;
        glyph.th = th;
        self.glyphs.insert(key, glyph);
        Some(glyph)
    }

    /// Finds space for a glyph in the appropriate atlas (single-channel or RGBA8),
    /// creating a new page when the current pages are full.
    fn alloc_atlas_slot(&mut self, tw: u32, th: u32, color: bool) -> Option<(u32, u32, u32, u32)> {
        let pad = ATLAS_PAD;
        if tw + pad * 2 > ATLAS_MAX_SIZE || th + pad * 2 > ATLAS_MAX_SIZE {
            return None;
        }
        let page_count = if color {
            self.color_atlas.pages.len()
        } else {
            self.gray_atlas.pages.len()
        };
        for idx in 0..page_count {
            let (size, mut x, mut y, mut row_h) = {
                let page = if color {
                    &self.color_atlas.pages[idx]
                } else {
                    &self.gray_atlas.pages[idx]
                };
                (page.size, page.x, page.y, page.row_h)
            };
            if x + tw + pad > size {
                x = pad;
                y += row_h + pad;
                row_h = 0;
            }
            if y + th + pad <= size {
                let page = if color {
                    &mut self.color_atlas.pages[idx]
                } else {
                    &mut self.gray_atlas.pages[idx]
                };
                page.x = x + tw + pad;
                page.y = y;
                page.row_h = row_h.max(th);
                return Some((idx as u32, x, y, size));
            }
        }
        if page_count >= ATLAS_MAX_PAGES {
            return None;
        }
        let need = (tw.max(th) + pad * 2)
            .next_power_of_two()
            .max(ATLAS_PAGE_SIZE)
            .min(ATLAS_MAX_SIZE);
        let tex = self.create_atlas_texture(need, color)?;
        let page = AtlasPage {
            tex,
            size: need,
            x: pad + tw + pad,
            y: pad,
            row_h: th,
        };
        let idx = page_count as u32;
        if color {
            self.color_atlas.pages.push(page);
        } else {
            self.gray_atlas.pages.push(page);
        }
        Some((idx, pad, pad, need))
    }

    /// Allocates a zeroed, NEAREST-filtered atlas page.
    fn create_atlas_texture(&mut self, size: u32, color: bool) -> Option<Gluint> {
        let bpp = if color { 4 } else { 1 };
        let (internal, format) = if color {
            (GL_RGBA as i32, GL_RGBA)
        } else if self.gl.texture_rg {
            (GL_R8 as i32, GL_RED)
        } else {
            (GL_ALPHA as i32, GL_ALPHA)
        };
        let zeros = vec![0u8; (size * size * bpp) as usize];
        let mut tex = 0;
        unsafe {
            (self.gl.gen_textures)(1, &mut tex);
            (self.gl.bind_texture)(GL_TEXTURE_2D, tex);
            (self.gl.tex_image_2d)(
                GL_TEXTURE_2D,
                0,
                internal,
                size as i32,
                size as i32,
                0,
                format,
                GL_UNSIGNED_BYTE,
                zeros.as_ptr() as *const c_void,
            );
            (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST as i32);
            (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST as i32);
            (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as i32);
            (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as i32);
        }
        self.last_stats.texture_uploads += 1;
        (tex != 0).then_some(tex)
    }

    /// Drops all atlas pages and cached glyph entries (e.g. font reload or full atlas).
    fn reset_atlas(&mut self) {
        self.gray_atlas.release(&self.gl);
        self.color_atlas.release(&self.gl);
        self.glyphs.clear();
    }

    /// Appends one glyph quad to the batch, flushing when atlas page or mode changes.
    #[allow(clippy::too_many_arguments)]
    fn push_glyph(
        &mut self,
        g: Glyph,
        rect: Rect,
        color: (f32, f32, f32, f32),
        clip: Rect,
        round: Option<(Rect, f64)>,
        page_tex: Gluint,
        single_channel: bool,
    ) -> bool {
        const STRIDE: usize = 17;
        let key = (page_tex, g.color, single_channel);
        let mut flushed = false;
        if self.glyph_batch != Some(key) {
            if !self.glyph_verts.is_empty() {
                self.flush_shapes();
                self.flush_glyphs();
                flushed = true;
            }
            self.glyph_batch = Some(key);
        }
        let x0 = rect.x() as f32;
        let y0 = rect.y() as f32;
        let x1 = (rect.x() + rect.width()) as f32;
        let y1 = (rect.y() + rect.height()) as f32;
        let (u0, v0) = (g.u, g.v);
        let (u1, v1) = (g.u + g.du, g.v + g.dv);
        let corners = [
            (x0, y0, u0, v0),
            (x1, y0, u1, v0),
            (x0, y1, u0, v1),
            (x1, y0, u1, v0),
            (x1, y1, u1, v1),
            (x0, y1, u0, v1),
        ];
        let (cx, cy, cw, ch) = (
            clip.x() as f32,
            clip.y() as f32,
            clip.width() as f32,
            clip.height() as f32,
        );
        let (rx, ry, rw, rh, rr) = match round {
            Some((r, radius)) => (
                r.x() as f32,
                r.y() as f32,
                r.width() as f32,
                r.height() as f32,
                radius as f32,
            ),
            None => (0.0, 0.0, 0.0, 0.0, 0.0),
        };
        let v = &mut self.glyph_verts;
        v.reserve(6 * STRIDE);
        for (x, y, u, uv_v) in corners {
            v.extend_from_slice(&[
                x, y, u, uv_v, color.0, color.1, color.2, color.3, cx, cy, cw, ch, rx, ry, rw, rh,
                rr,
            ]);
        }
        self.last_stats.glyphs += 1;
        flushed
    }

    /// Uploads and draws all queued glyph quads sharing one atlas texture in one call.
    fn flush_glyphs(&mut self) {
        const STRIDE: usize = 17;
        self.glyph_run_bounds.clear();
        self.glyph_union = None;
        if self.glyph_verts.is_empty() {
            self.glyph_batch = None;
            return;
        }
        let (tex, color, single_channel) = self.glyph_batch.take().unwrap_or((0, false, false));
        let verts = std::mem::take(&mut self.glyph_verts);
        let p = &self.glyph_prog;
        let stride = (STRIDE * std::mem::size_of::<f32>()) as i32;
        let f = std::mem::size_of::<f32>();
        unsafe {
            (self.gl.use_program)(p.id);
            (self.gl.bind_buffer)(GL_ARRAY_BUFFER, self.glyph_vbo);
            (self.gl.buffer_data)(
                GL_ARRAY_BUFFER,
                (verts.len() * f) as isize,
                verts.as_ptr() as *const c_void,
                GL_STREAM_DRAW,
            );
            let attrs: [(Gluint, i32, usize); 6] = [
                (p.pos, 2, 0),
                (p.uv, 2, 2),
                (p.color, 4, 4),
                (p.clip, 4, 8),
                (p.round, 4, 12),
                (p.round_r, 1, 16),
            ];
            for (loc, size, offset) in attrs {
                (self.gl.enable_vertex_attrib_array)(loc);
                (self.gl.vertex_attrib_pointer)(
                    loc,
                    size,
                    GL_FLOAT,
                    0,
                    stride,
                    (offset * f) as *const c_void,
                );
            }
            (self.gl.active_texture)(GL_TEXTURE0);
            (self.gl.bind_texture)(GL_TEXTURE_2D, tex);
            (self.gl.uniform_1i)(p.tex, 0);
            let (sw, sh) = self.screen_uniform();
            (self.gl.uniform_2f)(p.screen, sw, sh);
            (self.gl.uniform_1f)(p.color_glyph, if color { 1.0 } else { 0.0 });
            (self.gl.uniform_1f)(p.single_channel, if single_channel { 1.0 } else { 0.0 });
            (self.gl.draw_arrays)(GL_TRIANGLES, 0, (verts.len() / STRIDE) as i32);
        }
        self.glyph_verts = verts;
        self.glyph_verts.clear();
        self.note_draw_call();
        self.last_stats.batches += 1;
    }

    /// Flushes all pending batched geometry in painter order (shapes underneath glyphs).
    fn flush_pending(&mut self) {
        self.flush_shapes();
        self.flush_glyphs();
    }

    fn note_draw_call(&mut self) {
        self.last_stats.draw_calls += 1;
    }

    fn flush_cpu_layer(
        &mut self,
        commands: &[DrawCommand],
        bounds: Rect,
        scale: f64,
        clip: Rect,
        round: Option<(Rect, f64)>,
    ) {
        if commands.is_empty() || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return;
        }
        let k = scale.max(0.01);
        let px0 = (bounds.x() * k).floor();
        let py0 = (bounds.y() * k).floor();
        let px1 = ((bounds.x() + bounds.width()) * k).ceil();
        let py1 = ((bounds.y() + bounds.height()) * k).ceil();
        // Ogranicz warstwę do ekranu — reszta i tak zostałaby obcięta.
        let px0 = px0.max(0.0);
        let py0 = py0.max(0.0);
        let px1 = px1.min(self.width as f64);
        let py1 = py1.min(self.height as f64);
        let bw = (px1 - px0).round() as u32;
        let bh = (py1 - py0).round() as u32;
        if bw == 0 || bh == 0 {
            return;
        }
        let dx = px0 / k;
        let dy = py0 / k;
        let mut layer = Scene::new();
        for cmd in commands {
            layer.push(translate(cmd, dx, dy));
        }
        let mono = self.mono;
        let cpu = self.layer.get_or_insert_with(|| {
            if mono {
                SoftwareRenderer::new_mono(bw, bh)
            } else {
                SoftwareRenderer::new(bw, bh)
            }
        });
        cpu.resize(bw, bh);
        cpu.draw(&layer, k, Color::rgba(0.0, 0.0, 0.0, 0.0));
        let tex = upload_texture(&self.gl, bw, bh, cpu.data());
        self.last_stats.texture_uploads += 1;
        let rect = Rect::from_xywh(px0, py0, f64::from(bw), f64::from(bh));
        self.draw_texture(tex, rect, clip, round);
        unsafe { (self.gl.delete_textures)(1, &tex) };
    }

    /// Finishes the frame: read back from GPU into `data()`. When damage is known, it reads only
    /// its rectangle — the rest of `pixels` stays from the previous frame.
    fn finish(&mut self, damage: Option<Rect>, k: f64) {
        let t = std::time::Instant::now();
        let full = Rect::from_xywh(0.0, 0.0, self.width as f64, self.height as f64);
        // `None` = brak wiedzy o zmianach → cała klatka.
        let region = match damage {
            None => Some(full),
            Some(d) => phys_rect(&d, k).intersection(&full),
        };
        let Some(region) = region else {
            // Zmiana poza powierzchnią — nic nie trzeba odczytywać.
            self.last_readback = Some(Rect::ZERO);
            self.readback_ms = 0.0;
            self.last_stats.readback_ms = 0.0;
            return;
        };
        let x0 = region.x().floor().max(0.0) as i32;
        let y0 = region.y().floor().max(0.0) as i32;
        let x1 = region.right().ceil().min(self.width as f64) as i32;
        let y1 = region.bottom().ceil().min(self.height as f64) as i32;
        let (w, h) = ((x1 - x0).max(0), (y1 - y0).max(0));
        if w == 0 || h == 0 {
            self.last_readback = Some(Rect::ZERO);
            self.readback_ms = 0.0;
            self.last_stats.readback_ms = 0.0;
            return;
        }
        if w == self.width as i32 && h == self.height as i32 {
            unsafe {
                (self.gl.bind_framebuffer)(GL_FRAMEBUFFER, self.fbo);
                (self.gl.read_pixels)(
                    0,
                    0,
                    w,
                    h,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    self.pixels.as_mut_ptr() as *mut c_void,
                );
            }
            self.last_readback = Some(full);
        } else {
            let (wu, hu) = (w as usize, h as usize);
            self.scratch.clear();
            self.scratch.resize(wu * hu * 4, 0);
            unsafe {
                (self.gl.bind_framebuffer)(GL_FRAMEBUFFER, self.fbo);
                (self.gl.read_pixels)(
                    x0,
                    y0,
                    w,
                    h,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    self.scratch.as_mut_ptr() as *mut c_void,
                );
            }
            let stride = self.width as usize * 4;
            for row in 0..hu {
                let dst = (y0 as usize + row) * stride + x0 as usize * 4;
                let src = row * wu * 4;
                self.pixels[dst..dst + wu * 4].copy_from_slice(&self.scratch[src..src + wu * 4]);
            }
            self.last_readback = Some(Rect::from_xywh(
                f64::from(x0),
                f64::from(y0),
                f64::from(w),
                f64::from(h),
            ));
        }
        self.readback_ms = t.elapsed().as_secs_f32() * 1000.0;
        self.last_stats.readback_ms = self.readback_ms;
    }

    /// `glReadPixels` time from the last frame (ms).
    pub fn readback_ms(&self) -> f32 {
        self.readback_ms
    }

    /// Profiling counters from the last drawn frame.
    pub fn stats(&self) -> GpuStats {
        self.last_stats
    }

    /// Cumulative profiling counters since renderer creation.
    pub fn total_stats(&self) -> GpuStats {
        self.total_stats
    }

    fn accumulate_stats(&mut self) {
        let s = self.last_stats;
        let t = &mut self.total_stats;
        t.frames += s.frames;
        t.commands += s.commands;
        t.draw_calls += s.draw_calls;
        t.batches += s.batches;
        t.glyphs += s.glyphs;
        t.glyph_cache_hits += s.glyph_cache_hits;
        t.glyph_cache_misses += s.glyph_cache_misses;
        t.texture_uploads += s.texture_uploads;
        t.atlas_pages = s.atlas_pages;
        t.cpu_commands_ms += s.cpu_commands_ms;
        t.finish_ms += s.finish_ms;
        t.readback_ms += s.readback_ms;
    }
}

impl GpuRenderer {
    /// Reloads the font and clears the glyph atlas/cache (without restarting the application).
    ///
    /// Reloads the font and clears the glyph atlas/cache (no app restart).
    pub fn reload_fonts(&mut self) {
        self.text = if self.mono {
            TextEngine::mono()
        } else {
            TextEngine::system()
        };
        self.reset_atlas();
        self.glyph_verts.clear();
        self.shape_verts.clear();
        self.glyph_batch = None;
        if let Some(layer) = &mut self.layer {
            layer.reload_fonts();
        }
    }
}

impl GpuRenderer {
    /// Text layout contract used by widgets and platform frames.
    pub fn text_layout(&self) -> &dyn crate::TextLayout {
        &self.text
    }
}

impl Drop for GpuRenderer {
    fn drop(&mut self) {
        // `create_targets`/`evict_textures` reuse resources, so the final release must
        // happen here; without it every closed window/monitor leaked its textures,
        // buffers, shader programs and EGL context.
        self.gl.bind();
        unsafe {
            for (_, tex) in self.textures.drain() {
                let id = tex.id;
                (self.gl.delete_textures)(1, &id);
                if !tex.egl_image.is_null() {
                    if let Some(destroy) = self.gl.destroy_image {
                        destroy(self.gl.dpy, tex.egl_image);
                    }
                }
            }
            self.gray_atlas.release(&self.gl);
            self.color_atlas.release(&self.gl);
            for tex in [self.out_tex, self.out_tex2] {
                if tex != 0 {
                    (self.gl.delete_textures)(1, &tex);
                }
            }
            for fbo in [self.fbo, self.fbo2] {
                if fbo != 0 {
                    (self.gl.delete_framebuffers)(1, &fbo);
                }
            }
            for vbo in [self.vbo, self.tri_vbo, self.shape_vbo, self.glyph_vbo] {
                if vbo != 0 {
                    (self.gl.delete_buffers)(1, &vbo);
                }
            }
            for program in [
                self.tex_prog.id,
                self.shape_prog.id,
                self.glyph_prog.id,
                self.tri_prog.id,
            ] {
                if program != 0 {
                    (self.gl.delete_program)(program);
                }
            }
        }
        // The EGL context is destroyed in `Gl::drop` (after GL objects are released).
    }
}

impl Renderer for GpuRenderer {
    fn name(&self) -> &'static str {
        "gpu"
    }

    fn draw_damage(&mut self, scene: &Scene, scale: f64, background: Color, damage: Option<Rect>) {
        self.next_damage = damage;
        self.draw(scene, scale, background);
    }

    fn last_readback(&self) -> Option<Rect> {
        self.last_readback
    }

    fn is_direct_present(&self) -> bool {
        self.gl.is_window()
    }

    fn present_surface(&mut self, damage: Option<crate::DamageRect>) -> bool {
        let Some(wl) = &self.gl.wayland else {
            return false;
        };
        let (dpy, surface, swap, swap_dmg) = (
            self.gl.dpy,
            wl.surface,
            wl.swap_buffers,
            wl.swap_buffers_with_damage,
        );
        self.gl.bind();
        unsafe {
            if let (Some(d), Some(swap_dmg)) = (damage, swap_dmg) {
                if d.width > 0 && d.height > 0 {
                    // EGL damage rects use bottom-left origin; convert from top-left physical coords.
                    let x = d.x as i32;
                    let w = d.width as i32;
                    let h = d.height as i32;
                    let y = (self.height as i32 - (d.y as i32 + h)).max(0);
                    let rect = [x, y, w, h];
                    swap_dmg(dpy, surface, rect.as_ptr(), 1);
                    return true;
                }
            }
            swap(dpy, surface);
        }
        true
    }

    fn resize(&mut self, width: u32, height: u32) {
        let (w, h) = (width.max(1), height.max(1));
        if (w, h) != (self.width, self.height) {
            self.width = w;
            self.height = h;
            if let Some(wl) = &self.gl.wayland {
                unsafe { (wl.resize)(wl.egl_window, w as i32, h as i32, 0, 0) };
                self.has_frame = false;
            } else {
                self.create_targets();
            }
        }
    }

    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }

    fn data(&self) -> &[u8] {
        &self.pixels
    }

    fn draw(&mut self, scene: &Scene, scale: f64, background: Color) {
        // Kontekst EGL jest per wątek: przy kilku monitorach trzeba go przełączyć
        // na własny, inaczej rysujemy w obiekty innego renderera.
        self.gl.bind();
        self.last_stats = GpuStats {
            commands: scene.commands().len() as u64,
            ..GpuStats::default()
        };
        let mut damage = self.next_damage.take();
        self.last_readback = None;
        if self.scanout_only {
            // Zero-copy: cele idą na przemian (bufor prezentowany nie może być
            // nadpisywany). Drugi cel ma treść sprzed dwóch klatek, więc render
            // cząstkowy zgubiłby zmiany z poprzedniej — zawsze cała klatka.
            damage = None;
            std::mem::swap(&mut self.fbo, &mut self.fbo2);
            std::mem::swap(&mut self.out_tex, &mut self.out_tex2);
        }
        if !self.target_ready {
            return;
        }
        let k = scale.max(0.01);
        let is_window = self.gl.is_window();
        let scissor = if !is_window && !self.scanout_only && self.has_frame {
            match damage {
                Some(d) if d.width() <= 0.0 || d.height() <= 0.0 => {
                    self.last_readback = Some(Rect::ZERO);
                    self.readback_ms = 0.0;
                    return;
                }
                Some(d) => {
                    let full = Rect::from_xywh(0.0, 0.0, self.width as f64, self.height as f64);
                    let Some(region) = phys_rect(&d, k).intersection(&full) else {
                        self.last_readback = Some(Rect::ZERO);
                        self.readback_ms = 0.0;
                        return;
                    };
                    let x0 = (region.x().floor() as i32 - 1).clamp(0, self.width as i32);
                    let y0 = (region.y().floor() as i32 - 1).clamp(0, self.height as i32);
                    let x1 = (region.right().ceil() as i32 + 1).clamp(0, self.width as i32);
                    let y1 = (region.bottom().ceil() as i32 + 1).clamp(0, self.height as i32);
                    let (sw, sh) = (x1 - x0, y1 - y0);
                    if sw <= 0 || sh <= 0 {
                        self.last_readback = Some(Rect::ZERO);
                        self.readback_ms = 0.0;
                        return;
                    }
                    if sw < self.width as i32 || sh < self.height as i32 {
                        Some((x0, y0, sw, sh))
                    } else {
                        None
                    }
                }
                None => None,
            }
        } else {
            None
        };
        self.frame = self.frame.wrapping_add(1);
        self.begin(background, scissor);
        let cpu_started = std::time::Instant::now();
        let screen = Rect::from_xywh(0.0, 0.0, self.width as f64, self.height as f64);
        let mut clip_stack: Vec<(Rect, f64)> = Vec::new();
        let mut run: Vec<DrawCommand> = Vec::new();
        let mut run_bounds: Option<Rect> = None;

        for cmd in scene.commands() {
            match cmd {
                DrawCommand::PushClip { rect } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    let (effective, radius) = match clip_stack.last() {
                        Some((c, cr)) => {
                            let effective = c.intersection(rect).unwrap_or(Rect::ZERO);
                            // Prostokąt, który niczego nie przycina, nie może zgubić
                            // zaokrąglenia wcześniejszego maskowania.
                            let radius = if effective == *c { *cr } else { 0.0 };
                            (effective, radius)
                        }
                        None => (*rect, 0.0),
                    };
                    clip_stack.push((effective, radius));
                }
                DrawCommand::PushClipRounded { rect, radius } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    let (effective, r) = match clip_stack.last() {
                        Some((c, cr)) => {
                            let effective = c.intersection(rect).unwrap_or(Rect::ZERO);
                            let r = if effective == *c {
                                *cr
                            } else if effective == *rect {
                                *radius
                            } else {
                                0.0
                            };
                            (effective, r)
                        }
                        None => (*rect, *radius),
                    };
                    clip_stack.push((effective, r));
                }
                DrawCommand::PopClip => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    clip_stack.pop();
                }
                DrawCommand::Text(text_run) => {
                    // Tekst idzie glifami z atlasu — bez rasteryzacji warstwy CPU.
                    // Kształty w `shape_verts` rysują się zawsze przed `glyph_verts`,
                    // więc nie trzeba przerywać batcha kształtów.
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    self.draw_text(text_run, k, &clip_stack);
                }
                DrawCommand::StrokeLine {
                    from,
                    to,
                    width,
                    color,
                } => {
                    if self.native_paths {
                        self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                        let (clip, round) = clip_for(&clip_stack, screen, k);
                        self.draw_capsule(*from, *to, *width, *color, k, clip, round);
                    } else {
                        self.flush_pending();
                        extend(&mut run_bounds, crate::scene::command_area(cmd, &self.text));
                        run.push(cmd.clone());
                    }
                }
                DrawCommand::StrokePolyline {
                    points,
                    width,
                    color,
                } => {
                    if self.native_paths && points.len() >= 2 {
                        self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                        let (clip, round) = clip_for(&clip_stack, screen, k);
                        // Każdy segment jako kapsułka: zaokrąglone końce dają
                        // dokładnie round-join, tak jak `tiny-skia`.
                        for seg in points.windows(2) {
                            self.draw_capsule(seg[0], seg[1], *width, *color, k, clip, round);
                        }
                    } else {
                        self.flush_pending();
                        extend(&mut run_bounds, crate::scene::command_area(cmd, &self.text));
                        run.push(cmd.clone());
                    }
                }
                DrawCommand::FillPolygon { points, color } => {
                    if self.native_paths && self.build_triangles(points, k) {
                        self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                        self.flush_pending();
                        let (clip, round) = clip_for(&clip_stack, screen, k);
                        self.draw_triangles(*color, clip, round);
                    } else {
                        // Niejednoznaczny wielokąt → dotychczasowa warstwa CPU.
                        self.flush_pending();
                        extend(&mut run_bounds, crate::scene::command_area(cmd, &self.text));
                        run.push(cmd.clone());
                    }
                }
                // Reszta idzie na GPU; bieżący bieg CPU musi być najpierw wstawiony.
                DrawCommand::Background { data } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    self.flush_pending();
                    let tex = self.image_texture(data);
                    if tex != 0 {
                        self.draw_texture(tex, screen, screen, None);
                    }
                }
                DrawCommand::Image { rect, data } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    self.flush_pending();
                    if rect.width() <= 0.0 || rect.height() <= 0.0 {
                        continue;
                    }
                    let tex = self.image_texture(data);
                    if tex != 0 {
                        let (clip, round) = clip_for(&clip_stack, screen, k);
                        let phys = image_rect(rect, k, data.width, data.height, data.nearest);
                        self.draw_texture(tex, phys, clip, round);
                    }
                }
                DrawCommand::ImageDmabuf { rect, data } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    self.flush_pending();
                    if rect.width() <= 0.0 || rect.height() <= 0.0 {
                        continue;
                    }
                    let tex = self.dmabuf_texture(data);
                    if tex != 0 {
                        let (clip, round) = clip_for(&clip_stack, screen, k);
                        let phys = image_rect(rect, k, data.width, data.height, false);
                        self.draw_texture(tex, phys, clip, round);
                    }
                }
                DrawCommand::FillRect { rect, color } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    let (clip, round) = clip_for(&clip_stack, screen, k);
                    self.draw_shape(phys_rect_snapped(rect, k), *color, 0, 0.0, 0.0, clip, round);
                }
                DrawCommand::FillRoundedRect {
                    rect,
                    radius,
                    color,
                } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    let (clip, round) = clip_for(&clip_stack, screen, k);
                    let mode = if *radius <= 0.0 { 0 } else { 1 };
                    self.draw_shape(
                        phys_rect(rect, k),
                        *color,
                        mode,
                        radius * k,
                        0.0,
                        clip,
                        round,
                    );
                }
                DrawCommand::StrokeRoundedRect {
                    rect,
                    radius,
                    width,
                    color,
                } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    let (clip, round) = clip_for(&clip_stack, screen, k);
                    // SDF rysuje obwódkę wokół ścieżki — poszerzamy prostokąt o pół
                    // grubości, żeby zewnętrzna krawędź wypadła jak w tiny-skia.
                    let half = width * k * 0.5;
                    let outer = Rect::from_xywh(
                        rect.x() * k - half,
                        rect.y() * k - half,
                        rect.width() * k + 2.0 * half,
                        rect.height() * k + 2.0 * half,
                    );
                    self.draw_shape(
                        outer,
                        *color,
                        2,
                        (radius + *width * 0.5) * k,
                        width * k,
                        clip,
                        round,
                    );
                }
                DrawCommand::FillCircle {
                    center,
                    radius,
                    color,
                } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    let (clip, round) = clip_for(&clip_stack, screen, k);
                    let r = radius * k;
                    let c = Point::new(center.x * k, center.y * k);
                    self.draw_shape(
                        Rect::from_xywh(c.x - r, c.y - r, 2.0 * r, 2.0 * r),
                        *color,
                        3,
                        r,
                        0.0,
                        clip,
                        round,
                    );
                }
                DrawCommand::StrokeCircle {
                    center,
                    radius,
                    width,
                    color,
                } => {
                    self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
                    let (clip, round) = clip_for(&clip_stack, screen, k);
                    // SDF rysuje obwódkę wewnątrz podanego promienia, więc quad
                    // obejmuje promień ścieżki powiększony o pół grubości (jak
                    // `StrokeRoundedRect`).
                    //
                    // The SDF draws the band inside the given radius, so the quad
                    // spans the path radius plus half the stroke, like
                    // `StrokeRoundedRect`.
                    let half = width * k * 0.5;
                    let outer = radius * k + half;
                    let c = Point::new(center.x * k, center.y * k);
                    self.draw_shape(
                        Rect::from_xywh(c.x - outer, c.y - outer, 2.0 * outer, 2.0 * outer),
                        *color,
                        4,
                        outer,
                        width * k,
                        clip,
                        round,
                    );
                }
            }
        }
        self.flush_run(&mut run, &mut run_bounds, k, &clip_stack);
        self.flush_pending();
        self.last_stats.cpu_commands_ms = cpu_started.elapsed().as_secs_f32() * 1000.0;
        if !self.scanout_only && !is_window {
            let finish_started = std::time::Instant::now();
            self.finish(damage, k);
            self.last_stats.finish_ms = finish_started.elapsed().as_secs_f32() * 1000.0;
        }
        self.last_stats.atlas_pages =
            (self.gray_atlas.pages.len() + self.color_atlas.pages.len()) as u32;
        self.last_stats.frames = 1;
        self.accumulate_stats();
        self.has_frame = true;
        if self.gpu_stats_enabled && self.total_stats.frames % 60 == 0 {
            let s = self.last_stats;
            eprintln!(
                "libluna-render: gpu frame={} cmd={} draws={} batches={} glyphs={} hits={} misses={} uploads={} atlas_pages={} cpu={:.2}ms finish={:.2}ms readback={:.2}ms",
                self.total_stats.frames,
                s.commands,
                s.draw_calls,
                s.batches,
                s.glyphs,
                s.glyph_cache_hits,
                s.glyph_cache_misses,
                s.texture_uploads,
                s.atlas_pages,
                s.cpu_commands_ms,
                s.finish_ms,
                s.readback_ms,
            );
        }
        self.evict_textures();
        if self.gpu_stats_enabled {
            let err = self.gl.error();
            if err != 0 {
                // Błąd GL nie może zatrzymać sesji — raportujemy raz na klatkę w `LUNA_GPU_STATS`.
                eprintln!("libluna-render: GL error 0x{:x}", err);
            }
        }
        // Zamiana celów (ping-pong) dzieje się **na początku** `draw`, nie tutaj.
        // Po zamianie na końcu `export_dmabuf`/`readback_full` czytały już następny
        // bufor, czyli klatkę sprzed dwóch prezentacji (pierwszą pustą).
    }

    fn encode_png(&self) -> Option<Vec<u8>> {
        let mut pixmap = Pixmap::new(self.width, self.height)?;
        if pixmap.data_mut().len() != self.pixels.len() {
            return None;
        }
        pixmap.data_mut().copy_from_slice(&self.pixels);
        pixmap.encode_png().ok()
    }

    fn text_layout(&self) -> &dyn crate::TextLayout {
        GpuRenderer::text_layout(self)
    }

    fn reload_fonts(&mut self) {
        GpuRenderer::reload_fonts(self);
    }
}

impl GpuRenderer {
    fn flush_run(
        &mut self,
        run: &mut Vec<DrawCommand>,
        bounds: &mut Option<Rect>,
        scale: f64,
        clip_stack: &[(Rect, f64)],
    ) {
        let Some(b) = bounds.take() else {
            run.clear();
            return;
        };
        self.flush_pending();
        let screen = Rect::from_xywh(0.0, 0.0, self.width as f64, self.height as f64);
        let (clip, round) = clip_for(clip_stack, screen, scale);
        let cmds = std::mem::take(run);
        self.flush_cpu_layer(&cmds, b, scale, clip, round);
    }
}

/// Padding around every glyph in an atlas page (texels).
const ATLAS_PAD: u32 = 1;
/// Initial and default glyph atlas page size (texels).
const ATLAS_PAGE_SIZE: u32 = 512;
/// Maximum number of pages per atlas kind before the atlas is rebuilt.
const ATLAS_MAX_PAGES: usize = 4;
/// Largest page we will create for unusually large glyphs.
const ATLAS_MAX_SIZE: u32 = 2048;

const GLYPH_FLAG_BOLD: u16 = 1;
const GLYPH_FLAG_ITALIC: u16 = 2;
const GLYPH_FLAG_COLOR: u16 = 4;
const GLYPH_FLAG_HINTED: u16 = 8;

/// Glyph cache key: font identity, glyph id, physical size (px×2) and raster flags.
type GlyphKey = (u64, u32, u32, u16);

/// Atlas entry: page index, UV rectangle, bitmap size and placement metrics.
#[derive(Clone, Copy)]
struct Glyph {
    page: u32,
    u: f32,
    v: f32,
    du: f32,
    dv: f32,
    tw: u32,
    th: u32,
    xmin: i32,
    ymin: i32,
    /// Whether the atlas bitmap is coloured (emoji/COLR) — the shader then uses its RGB.
    color: bool,
}

/// One atlas page with shelf packing (glyphs are appended left-to-right, rows top-to-bottom).
struct AtlasPage {
    tex: Gluint,
    size: u32,
    x: u32,
    y: u32,
    row_h: u32,
}

/// Collection of atlas pages for one pixel format (single-channel or RGBA8).
struct AtlasSet {
    pages: Vec<AtlasPage>,
}

impl AtlasSet {
    fn new() -> Self {
        Self { pages: Vec::new() }
    }

    fn release(&mut self, gl: &Gl) {
        for page in self.pages.drain(..) {
            let tex = page.tex;
            unsafe {
                (gl.delete_textures)(1, &tex);
            }
        }
    }
}

fn upload_texture(gl: &Gl, w: u32, h: u32, rgba: &[u8]) -> Gluint {
    unsafe {
        let mut tex = 0;
        (gl.gen_textures)(1, &mut tex);
        (gl.bind_texture)(GL_TEXTURE_2D, tex);
        (gl.tex_image_2d)(
            GL_TEXTURE_2D,
            0,
            GL_RGBA as i32,
            w as i32,
            h as i32,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            rgba.as_ptr() as *const c_void,
        );
        (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR as i32);
        (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as i32);
        (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as i32);
        (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as i32);
        tex
    }
}

/// Twice the signed area (positive = CCW rotation in screen space).
fn signed_area2(pts: &[(f64, f64)]) -> f64 {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        a += x0 * y1 - x1 * y0;
    }
    a
}

fn cross3(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)
}

/// Whether the point lies **strictly** inside the triangle (edges do not block an ear).
fn point_in_tri(p: (f64, f64), a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    let eps = 1e-9;
    let d1 = (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let d2 = (c.0 - b.0) * (p.1 - b.1) - (c.1 - b.1) * (p.0 - b.0);
    let d3 = (a.0 - c.0) * (p.1 - c.1) - (a.1 - c.1) * (p.0 - c.0);
    d1 > eps && d2 > eps && d3 > eps
}

/// Triangulates a simple polygon (ear clipping) and returns shader vertices:
/// 11 `f32` per vertex — `x, y` and three contour edge planes.
///
/// The planes apply only to **contour** edges (triangulation diagonals get
/// `(0, 0, -1e6)`), so the fragment shader does 1-px AA only on the polygon
/// boundary — without bright seams on internal subdivisions.
/// `false` = degenerate/ambiguous shape; the caller leaves it to CPU.
fn tessellate_polygon(points: &[Point], k: f64, out: &mut Vec<f32>) -> bool {
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(points.len());
    for p in points {
        let q = (p.x * k, p.y * k);
        if !q.0.is_finite() || !q.1.is_finite() {
            return false;
        }
        match pts.last() {
            Some(l) if (l.0 - q.0).abs() <= 1e-6 && (l.1 - q.1).abs() <= 1e-6 => {}
            _ => pts.push(q),
        }
    }
    while pts.len() > 1 {
        let (f, l) = (pts[0], *pts.last().unwrap());
        if (f.0 - l.0).abs() <= 1e-6 && (f.1 - l.1).abs() <= 1e-6 {
            pts.pop();
        } else {
            break;
        }
    }
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let area = signed_area2(&pts);
    if area.abs() < 1e-9 {
        return false;
    }
    if area < 0.0 {
        pts.reverse();
    }

    // Krawędzie obrysu (po ewentualnym odwróceniu kolejności).
    let mut boundary: Vec<(usize, usize)> = (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            (i.min(j), i.max(j))
        })
        .collect();
    boundary.sort_unstable();
    let is_boundary = |a: usize, b: usize| {
        let key = (a.min(b), a.max(b));
        boundary.binary_search(&key).is_ok()
    };

    let mut idx: Vec<usize> = (0..n).collect();
    let mut tris: Vec<[usize; 3]> = Vec::with_capacity(n - 2);
    let mut guard = 0usize;
    while idx.len() > 3 {
        guard += 1;
        if guard > n * n {
            return false;
        }
        let m = idx.len();
        let mut ear = None;
        for i in 0..m {
            let ia = idx[(i + m - 1) % m];
            let ib = idx[i];
            let ic = idx[(i + 1) % m];
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            if cross3(a, b, c) <= 1e-9 {
                continue;
            }
            let mut blocks = false;
            for &j in &idx {
                if j == ia || j == ib || j == ic {
                    continue;
                }
                if point_in_tri(pts[j], a, b, c) {
                    blocks = true;
                    break;
                }
            }
            if blocks {
                continue;
            }
            ear = Some((i, [ia, ib, ic]));
            break;
        }
        let Some((i, tri)) = ear else {
            return false;
        };
        tris.push(tri);
        idx.remove(i);
    }
    tris.push([idx[0], idx[1], idx[2]]);

    // `-1e6` = krawędź wewnętrzna: `max` w shaderze ją zignoruje (dodatnia
    // odległość znaczyłaby „na zewnątrz” i wyzerowała krycie).
    let far = -1.0e6f64;
    out.reserve(tris.len() * 3 * 11);
    for tri in &tris {
        let mut planes = [(0.0f64, 0.0f64, far); 3];
        for e in 0..3 {
            let i = tri[e];
            let j = tri[(e + 1) % 3];
            if !is_boundary(i, j) {
                continue;
            }
            let a = pts[i];
            let b = pts[j];
            let (mut nx, mut ny) = (b.1 - a.1, -(b.0 - a.0));
            let len = (nx * nx + ny * ny).sqrt();
            if len < 1e-9 {
                continue;
            }
            nx /= len;
            ny /= len;
            let mut c = -(nx * a.0 + ny * a.1);
            // Normalna ma wskazywać na zewnątrz: wierzchołek naprzeciwko
            // (wewnątrz trójkąta) musi wypaść po stronie ujemnej.
            let opp = pts[tri[(e + 2) % 3]];
            if nx * opp.0 + ny * opp.1 + c > 0.0 {
                nx = -nx;
                ny = -ny;
                c = -c;
            }
            planes[e] = (nx, ny, c);
        }
        for &vi in tri {
            let (x, y) = pts[vi];
            out.push(x as f32);
            out.push(y as f32);
            for &(nx, ny, c) in &planes {
                out.push(nx as f32);
                out.push(ny as f32);
                out.push(c as f32);
            }
        }
    }
    true
}

fn clip_for(stack: &[(Rect, f64)], screen: Rect, k: f64) -> (Rect, Option<(Rect, f64)>) {
    let Some((rect, radius)) = stack.last().copied() else {
        return (screen, None);
    };
    // Stos clipów jest w pikselach **logicznych** (tak budują go polecenia sceny),
    // a geometria GPU jest fizyczna. Bez tego przeliczenia przy skali 1.25/1.5
    // clip trafiał w złe miejsce i obcinał tekst (np. w kafelkach Quick Panelu).
    let rect = phys_rect_snapped(&rect, k)
        .intersection(&screen)
        .unwrap_or(Rect::ZERO);
    if radius > 0.0 {
        (rect, Some((rect, radius * k)))
    } else {
        (rect, None)
    }
}

fn phys_rect(r: &Rect, k: f64) -> Rect {
    Rect::from_xywh(r.x() * k, r.y() * k, r.width() * k, r.height() * k)
}

/// Texture rectangle: pixel icons and 1:1 mapping land on whole pixels.
fn image_rect(r: &Rect, k: f64, tex_w: u32, tex_h: u32, nearest: bool) -> Rect {
    let phys = phys_rect(r, k);
    let exact = phys.width().round().max(0.0) as u32 == tex_w
        && phys.height().round().max(0.0) as u32 == tex_h;
    if nearest || exact {
        phys_rect_snapped(r, k)
    } else {
        phys
    }
}

/// Physical rectangle with edges snapped to whole pixels.
fn phys_rect_snapped(r: &Rect, k: f64) -> Rect {
    let x0 = (r.x() * k).round();
    let y0 = (r.y() * k).round();
    let x1 = ((r.x() + r.width()) * k).round();
    let y1 = ((r.y() + r.height()) * k).round();
    Rect::from_xywh(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

/// Translates a command by `(dx, dy)` — for CPU layer rasterization.
fn translate(cmd: &DrawCommand, dx: f64, dy: f64) -> DrawCommand {
    match cmd {
        DrawCommand::FillRect { rect, color } => DrawCommand::FillRect {
            rect: rect.offset(-dx, -dy),
            color: *color,
        },
        DrawCommand::FillRoundedRect {
            rect,
            radius,
            color,
        } => DrawCommand::FillRoundedRect {
            rect: rect.offset(-dx, -dy),
            radius: *radius,
            color: *color,
        },
        DrawCommand::StrokeRoundedRect {
            rect,
            radius,
            width,
            color,
        } => DrawCommand::StrokeRoundedRect {
            rect: rect.offset(-dx, -dy),
            radius: *radius,
            width: *width,
            color: *color,
        },
        DrawCommand::StrokeLine {
            from,
            to,
            width,
            color,
        } => DrawCommand::StrokeLine {
            from: Point::new(from.x - dx, from.y - dy),
            to: Point::new(to.x - dx, to.y - dy),
            width: *width,
            color: *color,
        },
        DrawCommand::FillCircle {
            center,
            radius,
            color,
        } => DrawCommand::FillCircle {
            center: Point::new(center.x - dx, center.y - dy),
            radius: *radius,
            color: *color,
        },
        DrawCommand::StrokeCircle {
            center,
            radius,
            width,
            color,
        } => DrawCommand::StrokeCircle {
            center: Point::new(center.x - dx, center.y - dy),
            radius: *radius,
            width: *width,
            color: *color,
        },
        DrawCommand::StrokePolyline {
            points,
            width,
            color,
        } => DrawCommand::StrokePolyline {
            points: points
                .iter()
                .map(|p| Point::new(p.x - dx, p.y - dy))
                .collect(),
            width: *width,
            color: *color,
        },
        DrawCommand::FillPolygon { points, color } => DrawCommand::FillPolygon {
            points: points
                .iter()
                .map(|p| Point::new(p.x - dx, p.y - dy))
                .collect(),
            color: *color,
        },
        DrawCommand::Text(run) => DrawCommand::Text(TextRun {
            origin: Point::new(run.origin.x - dx, run.origin.y - dy),
            text: run.text.clone(),
            size: run.size,
            weight: run.weight,
            italic: run.italic,
            color: run.color,
        }),
        DrawCommand::Image { rect, data } => DrawCommand::Image {
            rect: rect.offset(-dx, -dy),
            data: Arc::clone(data),
        },
        DrawCommand::ImageDmabuf { rect, data } => DrawCommand::ImageDmabuf {
            rect: rect.offset(-dx, -dy),
            data: Arc::clone(data),
        },
        DrawCommand::Background { data } => DrawCommand::Background {
            data: Arc::clone(data),
        },
        other => other.clone(),
    }
}

/// Approximate command bounds (logical pixels) — for CPU layer size.
fn extend(acc: &mut Option<Rect>, r: Option<Rect>) {
    let Some(r) = r else { return };
    *acc = match *acc {
        Some(a) => Some(a.union(&r)),
        None => Some(r),
    };
}

impl TexProgram {
    fn new(gl: &Gl) -> Result<Self, String> {
        let id = link(gl, VS, FS_TEX)?;
        unsafe {
            (gl.use_program)(id);
            Ok(Self {
                id,
                pos: (gl.get_attrib_location)(id, b"pos\0".as_ptr() as *const Glchar) as Gluint,
                screen: (gl.get_uniform_location)(id, b"screen\0".as_ptr() as *const Glchar),
                rect: (gl.get_uniform_location)(id, b"rect\0".as_ptr() as *const Glchar),
                clip: (gl.get_uniform_location)(id, b"clip\0".as_ptr() as *const Glchar),
                round: (gl.get_uniform_location)(id, b"round\0".as_ptr() as *const Glchar),
                round_r: (gl.get_uniform_location)(id, b"round_r\0".as_ptr() as *const Glchar),
                tex: (gl.get_uniform_location)(id, b"tex\0".as_ptr() as *const Glchar),
            })
        }
    }
}

impl ShapeProgram {
    fn new(gl: &Gl) -> Result<Self, String> {
        let id = link(gl, VS_SHAPE, FS_SHAPE)?;
        let attr = |name: &[u8]| -> Gluint {
            unsafe { (gl.get_attrib_location)(id, name.as_ptr() as *const Glchar) as Gluint }
        };
        unsafe {
            (gl.use_program)(id);
            Ok(Self {
                id,
                pos: attr(b"pos\0"),
                rect: attr(b"rect\0"),
                color: attr(b"color\0"),
                params: attr(b"params\0"),
                line: attr(b"line\0"),
                clip: attr(b"clip\0"),
                round: attr(b"round\0"),
                screen: (gl.get_uniform_location)(id, b"screen\0".as_ptr() as *const Glchar),
            })
        }
    }
}

impl GlyphProgram {
    fn new(gl: &Gl) -> Result<Self, String> {
        let id = link(gl, VS_GLYPH, FS_GLYPH)?;
        let attr = |name: &[u8]| -> Gluint {
            unsafe { (gl.get_attrib_location)(id, name.as_ptr() as *const Glchar) as Gluint }
        };
        unsafe {
            (gl.use_program)(id);
            Ok(Self {
                id,
                pos: attr(b"pos\0"),
                uv: attr(b"uv\0"),
                color: attr(b"color\0"),
                clip: attr(b"clip\0"),
                round: attr(b"round\0"),
                round_r: attr(b"round_r\0"),
                screen: (gl.get_uniform_location)(id, b"screen\0".as_ptr() as *const Glchar),
                color_glyph: (gl.get_uniform_location)(
                    id,
                    b"color_glyph\0".as_ptr() as *const Glchar,
                ),
                single_channel: (gl.get_uniform_location)(
                    id,
                    b"single_channel\0".as_ptr() as *const Glchar,
                ),
                tex: (gl.get_uniform_location)(id, b"tex\0".as_ptr() as *const Glchar),
            })
        }
    }
}

impl TriProgram {
    fn new(gl: &Gl) -> Result<Self, String> {
        let id = link(gl, VS_TRI, FS_TRI)?;
        unsafe {
            (gl.use_program)(id);
            Ok(Self {
                id,
                pos: (gl.get_attrib_location)(id, b"pos\0".as_ptr() as *const Glchar) as Gluint,
                e1: (gl.get_attrib_location)(id, b"e1\0".as_ptr() as *const Glchar) as Gluint,
                e2: (gl.get_attrib_location)(id, b"e2\0".as_ptr() as *const Glchar) as Gluint,
                e3: (gl.get_attrib_location)(id, b"e3\0".as_ptr() as *const Glchar) as Gluint,
                screen: (gl.get_uniform_location)(id, b"screen\0".as_ptr() as *const Glchar),
                color: (gl.get_uniform_location)(id, b"color\0".as_ptr() as *const Glchar),
                clip: (gl.get_uniform_location)(id, b"clip\0".as_ptr() as *const Glchar),
                round: (gl.get_uniform_location)(id, b"round\0".as_ptr() as *const Glchar),
                round_r: (gl.get_uniform_location)(id, b"round_r\0".as_ptr() as *const Glchar),
            })
        }
    }
}

fn link(gl: &Gl, vs_src: &str, fs_src: &str) -> Result<Gluint, String> {
    let vs = shader(gl, GL_VERTEX_SHADER, vs_src)?;
    let fs = match shader(gl, GL_FRAGMENT_SHADER, fs_src) {
        Ok(fs) => fs,
        Err(err) => {
            // `highp` is optional in GLES2 fragment shaders; retry with mediump on such hardware.
            if fs_src.contains("precision highp float;") {
                let fallback =
                    fs_src.replacen("precision highp float;", "precision mediump float;", 1);
                match shader(gl, GL_FRAGMENT_SHADER, &fallback) {
                    Ok(fs) => fs,
                    Err(_) => {
                        unsafe { (gl.delete_shader)(vs) };
                        return Err(err);
                    }
                }
            } else {
                unsafe { (gl.delete_shader)(vs) };
                return Err(err);
            }
        }
    };
    let id = unsafe { (gl.create_program)() };
    unsafe {
        (gl.attach_shader)(id, vs);
        (gl.attach_shader)(id, fs);
        (gl.link_program)(id);
    }
    let mut ok = 0;
    unsafe { (gl.get_programiv)(id, GL_LINK_STATUS, &mut ok) };
    // Shaders are only needed until the program is linked.
    unsafe {
        (gl.delete_shader)(vs);
        (gl.delete_shader)(fs);
    }
    if ok == 0 {
        let mut log = [0 as Glchar; 2048];
        unsafe {
            (gl.get_program_info_log)(id, 2048, ptr::null_mut(), log.as_mut_ptr());
            (gl.delete_program)(id);
        }
        return Err(unsafe { CStr::from_ptr(log.as_ptr()) }
            .to_string_lossy()
            .into_owned());
    }
    Ok(id)
}

fn shader(gl: &Gl, kind: u32, src: &str) -> Result<Gluint, String> {
    let id = unsafe { (gl.create_shader)(kind) };
    let c = match std::ffi::CString::new(src) {
        Ok(c) => c,
        Err(_) => {
            unsafe { (gl.delete_shader)(id) };
            return Err("NUL w shaderze".to_owned());
        }
    };
    let ptrs = [c.as_ptr() as *const Glchar];
    unsafe {
        (gl.shader_source)(id, 1, ptrs.as_ptr(), ptr::null());
        (gl.compile_shader)(id);
    }
    let mut ok = 0;
    unsafe { (gl.get_shaderiv)(id, GL_COMPILE_STATUS, &mut ok) };
    if ok == 0 {
        let mut log = [0 as Glchar; 2048];
        unsafe {
            (gl.get_shader_info_log)(id, 2048, ptr::null_mut(), log.as_mut_ptr());
            (gl.delete_shader)(id);
        }
        return Err(unsafe { CStr::from_ptr(log.as_ptr()) }
            .to_string_lossy()
            .into_owned());
    }
    Ok(id)
}

impl Scene {
    /// Internal helper: building a CPU layer from translated commands.
    fn push(&mut self, cmd: DrawCommand) {
        match cmd {
            DrawCommand::FillRect { rect, color } => {
                self.fill_rect(rect, color);
            }
            DrawCommand::FillRoundedRect {
                rect,
                radius,
                color,
            } => {
                self.fill_rounded_rect(rect, radius, color);
            }
            DrawCommand::StrokeRoundedRect {
                rect,
                radius,
                width,
                color,
            } => {
                self.stroke_rounded_rect(rect, radius, width, color);
            }
            DrawCommand::StrokeLine {
                from,
                to,
                width,
                color,
            } => {
                self.stroke_line(from, to, width, color);
            }
            DrawCommand::FillCircle {
                center,
                radius,
                color,
            } => {
                self.fill_circle(center, radius, color);
            }
            DrawCommand::StrokeCircle {
                center,
                radius,
                width,
                color,
            } => {
                self.stroke_circle(center, radius, width, color);
            }
            DrawCommand::StrokePolyline {
                points,
                width,
                color,
            } => {
                self.stroke_polyline(&points, width, color);
            }
            DrawCommand::FillPolygon { points, color } => {
                self.fill_polygon(&points, color);
            }
            DrawCommand::PushClip { rect } => {
                self.push_clip(rect);
            }
            DrawCommand::PushClipRounded { rect, radius } => {
                self.push_clip_rounded(rect, radius);
            }
            DrawCommand::PopClip => {
                self.pop_clip();
            }
            DrawCommand::Text(run) => {
                self.text(run);
            }
            DrawCommand::Image { rect, data } => {
                self.image(rect, data);
            }
            DrawCommand::ImageDmabuf { rect, data } => {
                self.image_dmabuf(rect, data);
            }
            DrawCommand::Background { data } => {
                self.background(data);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::DmabufPlane;
    use libluna_core::Color;

    /// The scene clip is logical while GPU geometry is physical — it must be scaled.
    ///
    /// Regression: at 1.25/1.5× the clip hit the wrong place and cut off text
    /// (including Quick Panel tile titles and the avatar image).
    #[test]
    fn fractional_physical_rect_snaps_edges() {
        let r = Rect::from_xywh(2.0, 3.0, 5.0, 3.0);
        let snapped = phys_rect_snapped(&r, 1.25);
        assert_eq!(snapped, Rect::from_xywh(3.0, 4.0, 6.0, 4.0));
    }

    #[test]
    fn nearest_image_rect_is_pixel_aligned() {
        let r = Rect::from_xywh(1.0, 2.0, 5.0, 3.0);
        let snapped = image_rect(&r, 1.25, 64, 64, true);
        assert_eq!(snapped, phys_rect_snapped(&r, 1.25));
        let smooth = image_rect(&r, 1.25, 64, 64, false);
        assert_eq!(smooth, phys_rect(&r, 1.25));
    }

    #[test]
    fn clip_is_scaled_to_physical_pixels() {
        let screen = Rect::from_xywh(0.0, 0.0, 2000.0, 1000.0);
        let stack = [(Rect::from_xywh(10.0, 20.0, 100.0, 50.0), 4.0)];
        let (clip, round) = clip_for(&stack, screen, 1.5);
        assert_eq!(clip, Rect::from_xywh(15.0, 30.0, 150.0, 75.0));
        let (rounded, radius) = round.expect("zaokrąglony clip");
        assert_eq!(rounded, clip);
        assert_eq!(radius, 6.0);
    }

    /// Two renderers (like two monitors) must draw **their own** frames.
    ///
    /// Regression: each `GpuRenderer` creates its own EGL context, and `eglMakeCurrent`
    /// is per thread — without switching the context in `draw`, the second renderer drew
    /// into the first one's objects (flicker and wrong-sized content on the second monitor).
    #[test]
    fn two_renderers_keep_their_own_context() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let Ok(mut a) = GpuRenderer::new(64, 32) else {
            eprintln!("pominięto: brak kontekstu EGL");
            return;
        };
        let Ok(mut b) = GpuRenderer::new(32, 64) else {
            eprintln!("pominięto: brak kontekstu EGL");
            return;
        };
        let red = Color::from_rgba8(255, 0, 0, 255);
        let blue = Color::from_rgba8(0, 0, 255, 255);
        a.draw(&Scene::new(), 1.0, red);
        b.draw(&Scene::new(), 1.0, blue);
        // Ponowny rysunek na `a` nie może zmienić klatki `b` ani na odwrót.
        a.draw(&Scene::new(), 1.0, red);

        assert_eq!((a.width(), a.height()), (64, 32));
        assert_eq!((b.width(), b.height()), (32, 64));
        assert_eq!(a.data().len(), 64 * 32 * 4);
        assert_eq!(b.data().len(), 32 * 64 * 4);
        assert_eq!(&a.data()[0..4], &[255, 0, 0, 255]);
        assert_eq!(&b.data()[0..4], &[0, 0, 255, 255]);
    }

    /// The GPU renderer must produce exactly `width*height*4` bytes and draw the image
    /// in the same place as CPU (with antialiasing tolerance).
    #[test]
    fn gpu_matches_cpu_for_solid_rect() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(64, 32) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let mut scene = Scene::new();
        scene.fill_rect(
            Rect::from_xywh(8.0, 8.0, 16.0, 16.0),
            Color::from_rgba8(0xff, 0x40, 0x20, 0xff),
        );
        gpu.draw(&scene, 1.0, Color::from_rgba8(0x10, 0x20, 0x30, 0xff));
        assert_eq!(gpu.data().len(), 64 * 32 * 4);
        let px = |x: usize, y: usize| {
            let i = (y * 64 + x) * 4;
            (gpu.data()[i], gpu.data()[i + 1], gpu.data()[i + 2])
        };
        assert_eq!(px(12, 12), (0xff, 0x40, 0x20));
        assert_eq!(px(0, 0), (0x10, 0x20, 0x30));
        assert!(gpu.encode_png().is_some());
    }

    /// The scene clip is logical while GPU geometry is physical — at scale ≠ 1 it must
    /// be scaled, otherwise it clips the wrong area (text in Quick Panel).
    #[test]
    fn gpu_scaled_clip_stays_in_place() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(200, 100) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let mut scene = Scene::new();
        // Logiczny clip (10,10)-(50,30) → fizyczny (20,20)-(100,60).
        scene.push_clip(Rect::from_xywh(10.0, 10.0, 40.0, 20.0));
        scene.fill_rect(
            Rect::from_xywh(0.0, 0.0, 100.0, 50.0),
            Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
        );
        scene.pop_clip();
        gpu.draw(&scene, 2.0, Color::BLACK);
        let px = |x: usize, y: usize| {
            let i = (y * 200 + x) * 4;
            (gpu.data()[i], gpu.data()[i + 1], gpu.data()[i + 2])
        };
        assert_eq!(px(60, 25), (0xff, 0xff, 0xff), "clip za wąski");
        assert_eq!(px(10, 10), (0, 0, 0), "clip wyszedł przed obszar");
        assert_eq!(px(150, 80), (0, 0, 0), "clip wyszedł za obszar");
    }

    /// The texture from `wl_shm` (`DrawCommand::Image`) must be visible — that is the content
    /// of client windows. The test guards against the GPU losing images in a clip.
    #[test]
    fn gpu_draws_shm_image() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(64, 64) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let mut rgba = vec![0u8; 16 * 16 * 4];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[0xff, 0x00, 0x00, 0xff]);
        }
        let mut scene = Scene::new();
        scene.image(
            Rect::from_xywh(8.0, 8.0, 16.0, 16.0),
            std::sync::Arc::new(ImageData::new(16, 16, rgba.clone())),
        );
        gpu.draw(&scene, 1.0, Color::BLACK);
        let no_clip = pixel(&gpu, 16, 16);
        assert_eq!(no_clip, (0xff, 0x00, 0x00), "obraz shm bez clipu");

        let mut scene = Scene::new();
        scene.push_clip_rounded(Rect::from_xywh(8.0, 8.0, 16.0, 16.0), 4.0);
        scene.image(
            Rect::from_xywh(0.0, 0.0, 64.0, 64.0),
            std::sync::Arc::new(ImageData::new(
                64,
                64,
                vec![0xff, 0x00, 0x00, 0xff].repeat(64 * 64),
            )),
        );
        scene.pop_clip();
        gpu.draw(&scene, 1.0, Color::BLACK);
        assert_eq!(
            pixel(&gpu, 16, 16),
            (0xff, 0x00, 0x00),
            "obraz shm w clipie"
        );
        assert_eq!(pixel(&gpu, 0, 0), (0, 0, 0));
    }

    fn pixel(gpu: &GpuRenderer, x: usize, y: usize) -> (u8, u8, u8) {
        let i = (y * 64 + x) * 4;
        (gpu.data()[i], gpu.data()[i + 1], gpu.data()[i + 2])
    }

    /// Damage readback: only the indicated rectangle goes into the buffer, the rest stays
    /// from the previous frame (this is how composition works on small changes).
    #[test]
    fn partial_readback_keeps_previous_pixels() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(64, 64) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let red = Color::from_rgba8(0xff, 0x00, 0x00, 0xff);
        let blue = Color::from_rgba8(0x00, 0x00, 0xff, 0xff);
        let mut first = Scene::new();
        first.fill_rect(Rect::from_xywh(4.0, 4.0, 16.0, 16.0), red);
        gpu.draw(&first, 1.0, Color::BLACK);
        assert_eq!(pixel(&gpu, 8, 8), (0xff, 0x00, 0x00));

        // Druga klatka zmienia tylko prawy dolny róg.
        let mut second = Scene::new();
        second.fill_rect(Rect::from_xywh(4.0, 4.0, 16.0, 16.0), red);
        second.fill_rect(Rect::from_xywh(40.0, 40.0, 8.0, 8.0), blue);
        gpu.draw_damage(
            &second,
            1.0,
            Color::BLACK,
            Some(Rect::from_xywh(36.0, 36.0, 16.0, 16.0)),
        );
        assert_eq!(pixel(&gpu, 44, 44), (0x00, 0x00, 0xff), "nowy piksel");
        assert_eq!(
            pixel(&gpu, 8, 8),
            (0xff, 0x00, 0x00),
            "piksel poza damage musi zostać z poprzedniej klatki"
        );
        let region = gpu.last_readback().expect("region odczytu");
        assert!(region.width() <= 16.0 && region.height() <= 16.0);

        // Pusty damage = brak odczytu, bufor bez zmian.
        gpu.draw_damage(&second, 1.0, Color::BLACK, Some(Rect::ZERO));
        assert_eq!(pixel(&gpu, 8, 8), (0xff, 0x00, 0x00));
        assert_eq!(gpu.last_readback(), Some(Rect::ZERO));
    }

    /// The outline and circle must have the correct thickness and center. Regression: the
    /// `border` uniform was never bound (the outline had zero thickness), and the circle
    /// was computed relative to the quad's top-left corner instead of its center.
    ///
    /// Stoke width and circle centre must be correct. Regression: the `border`
    /// uniform was never bound (zero-width strokes) and the circle was placed
    /// relative to the quad's top-left corner instead of its centre.
    #[test]
    fn stroke_shapes_use_border_and_center() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(64, 64) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let red = Color::from_rgba8(0xff, 0x00, 0x00, 0xff);

        // Prostokąt 20×20 od (10,10), obrys 4 px: lewa krawędź zajmuje x ∈ [8,12].
        let mut scene = Scene::new();
        scene.stroke_rounded_rect(Rect::from_xywh(10.0, 10.0, 20.0, 20.0), 2.0, 4.0, red);
        gpu.draw(&scene, 1.0, Color::BLACK);
        assert_eq!(pixel(&gpu, 10, 20), (0xff, 0x00, 0x00), "obrys ma grubość");
        assert_eq!(pixel(&gpu, 16, 20), (0, 0, 0), "wnętrze bez wypełnienia");
        assert_eq!(pixel(&gpu, 6, 20), (0, 0, 0), "poza obrysem");

        // Okrąg o środku (32,32), r=12, obrys 4 px: pierścień w odległości 10–14.
        let mut scene = Scene::new();
        scene.stroke_circle(Point::new(32.0, 32.0), 12.0, 4.0, red);
        gpu.draw(&scene, 1.0, Color::BLACK);
        assert_eq!(
            pixel(&gpu, 20, 32),
            (0xff, 0x00, 0x00),
            "lewa strona okręgu"
        );
        assert_eq!(
            pixel(&gpu, 44, 32),
            (0xff, 0x00, 0x00),
            "prawa strona okręgu"
        );
        assert_eq!(pixel(&gpu, 32, 32), (0, 0, 0), "środek okręgu pusty");
    }

    /// Text must come from the glyph atlas (without a CPU layer) and be visible also
    /// in a rounded clip — that is text of windows and title bars.
    #[test]
    fn gpu_draws_text_from_atlas() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(160, 48) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        if !gpu.text.has_font() {
            eprintln!("pominięto: brak fontu systemowego");
            return;
        }
        let run = TextRun::new(Point::new(6.0, 30.0), "Luna", 20.0)
            .with_color(Color::from_rgba8(0xff, 0xff, 0xff, 0xff));
        let mut scene = Scene::new();
        scene.text(run.clone());
        gpu.draw(&scene, 1.0, Color::BLACK);
        let lit = |gpu: &GpuRenderer| {
            gpu.data()
                .chunks_exact(4)
                .filter(|p| p[0] > 100 && p[1] > 100 && p[2] > 100)
                .count()
        };
        assert!(lit(&gpu) > 40, "tekst bez clipu niewidoczny");

        // Ten sam tekst w zaokrąglonym clipie (jak w oknie).
        let mut scene = Scene::new();
        scene.push_clip_rounded(Rect::from_xywh(0.0, 0.0, 160.0, 48.0), 10.0);
        scene.text(run);
        scene.pop_clip();
        gpu.draw(&scene, 1.0, Color::BLACK);
        assert!(lit(&gpu) > 40, "tekst w clipie zaokrąglonym niewidoczny");
    }

    /// Reusing a renderer across frames must render glyphs identically to a fresh
    /// renderer. Stale atlas texels or low-precision UV sampling used to bleed
    /// neighbouring glyph fragments into text (visible as corrupted letters).
    #[test]
    fn gpu_glyph_atlas_reuse_matches_fresh_renderer() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let (w, h) = (1073u32, 841u32);
        let mut gpu = match GpuRenderer::new(w, h) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        if !gpu.text.has_font() {
            eprintln!("pominięto: brak fontu systemowego");
            return;
        }
        let white = Color::from_rgba8(0xff, 0xff, 0xff, 0xff);
        let mut first = Scene::new();
        for (i, size) in [11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0, 22.0, 26.0]
            .into_iter()
            .enumerate()
        {
            let y = 20.0 + i as f64 * 26.0 + size;
            first.text(
                TextRun::new(
                    Point::new(8.0, y),
                    "Luna iClock: zegar światłowy, minutnik, stoper oraz kalendarz bez chmury.",
                    size,
                )
                .with_color(white),
            );
        }
        let mut second = Scene::new();
        second.text(TextRun::new(Point::new(442.8, 154.875), "Witaj w ", 42.5).with_color(white));
        second.text(TextRun::new(Point::new(601.9, 154.875), "Lunie", 42.5).with_color(white));

        gpu.draw(&first, 1.25, Color::BLACK);
        gpu.draw(&second, 1.25, Color::BLACK);
        let mut fresh = match GpuRenderer::new(w, h) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        fresh.draw(&second, 1.25, Color::BLACK);
        assert_eq!(
            gpu.data(),
            fresh.data(),
            "atlas glifów po ponownym użyciu musi dawać ten sam tekst co świeży renderer"
        );
    }

    /// Color emoji must go through the RGBA atlas and the `color_glyph`
    /// shader branch, not by tinting gray coverage with the text color.
    ///
    /// Colour emoji must go through the RGBA atlas and the shader's `color_glyph`
    /// branch instead of tinting a grey coverage mask.
    #[test]
    fn gpu_draws_color_emoji() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(64, 64) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let glyphs = gpu
            .text
            .shape("😀", 32.0, libluna_core::style::weight::NORMAL);
        let Some(glyph) = glyphs.iter().find(|glyph| glyph.face != 0 && glyph.id != 0) else {
            eprintln!("pominięto: brak kolorowego emoji-fontu");
            return;
        };
        let Some(raster) = gpu.text.glyph_indexed(
            glyph.face,
            glyph.id,
            32.0,
            libluna_core::style::weight::NORMAL,
        ) else {
            return;
        };
        if raster.rgba.is_none() {
            return;
        }

        let run = TextRun::new(Point::new(4.0, 52.0), "😀", 32.0)
            .with_color(Color::from_rgba8(0xff, 0xff, 0xff, 0xff));
        let mut scene = Scene::new();
        scene.text(run);
        gpu.draw(&scene, 1.0, Color::BLACK);

        let coloured = gpu
            .data()
            .chunks_exact(4)
            .filter(|px| px[3] > 0 && (px[0] != px[1] || px[1] != px[2]))
            .count();
        assert!(coloured > 10, "brak kolorowych pikseli emoji na GPU");
        assert!(
            !gpu.color_atlas.pages.is_empty(),
            "kolorowe glify muszą używać osobnego atlasu RGBA8"
        );
    }

    /// Full round-trip: GL texture → MESA export to `dmabuf` → import via
    /// `dmabuf_texture` → drawing. It checks EGL attributes (fd/offset/stride/
    /// modifier) and that colors are not swapped.
    #[test]
    fn dmabuf_import_roundtrip_from_egl_export() {
        use std::os::fd::{FromRawFd, OwnedFd};

        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(4, 4) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let (Some(export), Some(query)) = (gpu.gl.export_image, gpu.gl.export_query) else {
            eprintln!("pominięto: brak EGL_MESA_image_dma_buf_export");
            return;
        };
        // Źródło: 4×4 w wyrazistych kolorach (premultiplied, alpha=255).
        let mut src = vec![0u8; 4 * 4 * 4];
        for y in 0..4u32 {
            for x in 0..4u32 {
                let i = ((y * 4 + x) * 4) as usize;
                src[i] = (x * 60) as u8;
                src[i + 1] = (y * 60) as u8;
                src[i + 2] = 200;
                src[i + 3] = 255;
            }
        }
        let tex = upload_texture(&gpu.gl, 4, 4, &src);
        // EGLImage z tekstury GL (wymaga bieżącego kontekstu).
        const EGL_GL_TEXTURE_2D_KHR: u32 = 0x30B1;
        const EGL_GL_TEXTURE_LEVEL_KHR: u32 = 0x30BC;
        let Some(create) = gpu.gl.create_image else {
            eprintln!("pominięto: brak eglCreateImage");
            return;
        };
        let attrs: [i32; 3] = [EGL_GL_TEXTURE_LEVEL_KHR as i32, 0, EGL_NONE as i32];
        let egl_image = unsafe {
            create(
                gpu.gl.dpy,
                gpu.gl._ctx,
                EGL_GL_TEXTURE_2D_KHR,
                tex as *mut c_void,
                attrs.as_ptr(),
            )
        };
        if egl_image.is_null() {
            eprintln!("pominięto: eglCreateImage(EGL_GL_TEXTURE_2D_KHR) nie powiodło się");
            return;
        }
        let (mut fourcc, mut planes, mut modifier) = (0i32, 1i32, 0u64);
        let ok = unsafe {
            query(
                gpu.gl.dpy,
                egl_image,
                &mut fourcc,
                &mut planes,
                &mut modifier,
            )
        };
        let (mut fd, mut stride, mut offset) = (0i32, 0i32, 0i32);
        if ok == 0
            || unsafe { export(gpu.gl.dpy, egl_image, &mut fd, &mut stride, &mut offset) } == 0
        {
            eprintln!("pominięto: eksport dmabuf nie powiódł się");
            return;
        }
        let image = Arc::new(DmabufImage {
            width: 4,
            height: 4,
            format: fourcc as u32,
            modifier,
            planes: vec![DmabufPlane {
                fd: unsafe { OwnedFd::from_raw_fd(fd) },
                offset: offset as u32,
                stride: stride as u32,
            }],
        });
        let mut scene = Scene::new();
        scene.image_dmabuf(Rect::from_xywh(0.0, 0.0, 4.0, 4.0), Arc::clone(&image));
        gpu.draw(&scene, 1.0, Color::from_rgba8(0, 0, 0, 255));
        // Import nie może dać czarnego/niebieskiego — porównujemy kilka pikseli.
        let px = |x: usize, y: usize| {
            let i = (y * 4 + x) * 4;
            (gpu.data()[i], gpu.data()[i + 1], gpu.data()[i + 2])
        };
        let want = |x: usize, y: usize| {
            let i = (y * 4 + x) * 4;
            (src[i], src[i + 1], src[i + 2])
        };
        for (x, y) in [(0, 0), (2, 1), (3, 3)] {
            assert_eq!(px(x, y), want(x, y), "piksel ({x},{y}) po round-tripie");
        }
        // Sprzątanie: EGLImage jest trzymany w cache tylko do eviction, więc
        // niszczymy go jawnie (tekstura źródłowa żyje do końca testu).
        if let Some(destroy) = gpu.gl.destroy_image {
            unsafe { destroy(gpu.gl.dpy, egl_image) };
        }
    }

    /// Square → 2 triangles; each vertex has 11 f32 (position + 3 planes).
    /// Contour planes are finite, the triangulation diagonal's are not.
    #[test]
    fn tessellate_square_is_two_triangles() {
        let p = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
        ];
        let mut out = Vec::new();
        assert!(tessellate_polygon(&p, 1.0, &mut out));
        assert_eq!(out.len(), 2 * 3 * 11);
        let finite = out
            .chunks_exact(11)
            .flat_map(|v| [(v[2], v[3], v[4]), (v[5], v[6], v[7]), (v[8], v[9], v[10])])
            .filter(|&(_, _, c)| c > -1e5)
            .count();
        assert_eq!(finite, 4 * 3, "4 krawędzie obrysu × 3 wierzchołki");
    }

    /// A concave polygon (letter L) must produce n-2 triangles — otherwise the shape
    /// would come out wrong (ear clipping must not lose the notch).
    #[test]
    fn tessellate_concave_polygon() {
        let p = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 4.0),
            Point::new(4.0, 4.0),
            Point::new(4.0, 10.0),
            Point::new(0.0, 10.0),
        ];
        let mut out = Vec::new();
        assert!(tessellate_polygon(&p, 1.0, &mut out));
        assert_eq!(out.len(), (p.len() - 2) * 3 * 11);
    }

    #[test]
    fn tessellate_rejects_degenerate() {
        let p = [
            Point::new(0.0, 0.0),
            Point::new(4.0, 0.0),
            Point::new(8.0, 0.0),
        ];
        let mut out = Vec::new();
        assert!(!tessellate_polygon(&p, 1.0, &mut out));
    }

    /// A filled polygon draws natively (without a CPU layer) and does not go
    /// outside its outline.
    #[test]
    fn gpu_draws_filled_polygon() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(64, 64) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let mut scene = Scene::new();
        scene.fill_polygon(
            &[
                Point::new(16.0, 8.0),
                Point::new(48.0, 16.0),
                Point::new(40.0, 56.0),
                Point::new(12.0, 40.0),
            ],
            Color::from_rgba8(0xff, 0x40, 0x20, 0xff),
        );
        gpu.draw(&scene, 1.0, Color::from_rgba8(0x10, 0x20, 0x30, 0xff));
        let px = |x: usize, y: usize| {
            let i = (y * 64 + x) * 4;
            (gpu.data()[i], gpu.data()[i + 1], gpu.data()[i + 2])
        };
        assert_eq!(px(30, 30), (0xff, 0x40, 0x20), "wnętrze wielokąta");
        assert_eq!(px(0, 0), (0x10, 0x20, 0x30), "tło poza wielokątem");
    }

    /// The segment goes through SDF (capsule): center in line color, far away — background.
    #[test]
    fn gpu_draws_stroke_line() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(64, 64) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let mut scene = Scene::new();
        scene.stroke_line(
            Point::new(8.0, 32.0),
            Point::new(56.0, 32.0),
            6.0,
            Color::from_rgba8(0xff, 0x40, 0x20, 0xff),
        );
        gpu.draw(&scene, 1.0, Color::from_rgba8(0x10, 0x20, 0x30, 0xff));
        let px = |x: usize, y: usize| {
            let i = (y * 64 + x) * 4;
            (gpu.data()[i], gpu.data()[i + 1], gpu.data()[i + 2])
        };
        assert_eq!(px(32, 32), (0xff, 0x40, 0x20), "środek linii");
        assert_eq!(px(32, 8), (0x10, 0x20, 0x30), "poza grubością linii");
    }

    /// Consecutive SDF shapes (rects, rounded rects, borders, circles, lines) are batched
    /// into one vertex buffer and one draw call.
    #[test]
    fn gpu_batches_consecutive_shapes() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(128, 64) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let mut scene = Scene::new();
        for i in 0..12 {
            scene.fill_rect(
                Rect::from_xywh(4.0 + i as f64 * 9.0, 8.0, 6.0, 16.0),
                Color::from_rgba8(0xff, 0x40, 0x20, 0xff),
            );
        }
        scene.fill_rounded_rect(
            Rect::from_xywh(8.0, 30.0, 30.0, 20.0),
            4.0,
            Color::from_rgba8(0x20, 0x80, 0xff, 0xff),
        );
        scene.stroke_rounded_rect(
            Rect::from_xywh(50.0, 30.0, 20.0, 16.0),
            3.0,
            2.0,
            Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
        );
        scene.fill_circle(Point::new(100.0, 40.0), 8.0, Color::WHITE);
        scene.stroke_line(
            Point::new(60.0, 10.0),
            Point::new(120.0, 10.0),
            3.0,
            Color::WHITE,
        );
        gpu.draw(&scene, 1.0, Color::BLACK);
        let stats = gpu.stats();
        assert_eq!(
            stats.draw_calls, 1,
            "wszystkie kolejne kształty mają iść w jednym batchu"
        );
        assert_eq!(stats.batches, 1);
        assert_eq!(stats.commands, 16);
        let px = |x: usize, y: usize| {
            let i = (y * 128 + x) * 4;
            (gpu.data()[i], gpu.data()[i + 1], gpu.data()[i + 2])
        };
        assert_eq!(px(5, 12), (0xff, 0x40, 0x20));
        assert_eq!(px(20, 40), (0x20, 0x80, 0xff));
        assert_eq!(px(100, 40), (0xff, 0xff, 0xff));
        assert_eq!(px(90, 10), (0xff, 0xff, 0xff));
    }

    /// A text run is one glyph batch (not one draw per glyph), cache hits avoid uploads,
    /// and the counters expose glyph/draw/upload counts.
    #[test]
    fn gpu_batches_glyphs_and_tracks_cache() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(420, 80) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        if !gpu.text.has_font() {
            eprintln!("pominięto: brak fontu systemowego");
            return;
        }
        let mut scene = Scene::new();
        scene.text(
            TextRun::new(
                Point::new(8.0, 34.0),
                "Luna iClock: zegar światłowy, minutnik, stoper",
                14.0,
            )
            .with_color(Color::WHITE),
        );
        gpu.draw(&scene, 1.25, Color::BLACK);
        let first = gpu.stats();
        assert!(first.glyphs > 20, "run powinien wyrenderować wiele glifów");
        assert_eq!(first.draw_calls, 1, "cały run to jeden draw call");
        assert_eq!(first.batches, 1);
        assert!(first.glyph_cache_misses > 0);
        assert!(first.glyph_cache_hits + first.glyph_cache_misses >= first.glyphs);
        assert!(first.texture_uploads >= first.glyph_cache_misses);
        let lit = gpu.data().chunks_exact(4).filter(|p| p[0] > 100).count();
        assert!(lit > 200, "tekst musi być widoczny");

        gpu.draw(&scene, 1.25, Color::BLACK);
        let second = gpu.stats();
        assert_eq!(second.draw_calls, 1);
        assert!(second.glyph_cache_hits >= second.glyphs);
        assert_eq!(second.glyph_cache_misses, 0, "drugi rysunek to cache-hit");
        assert_eq!(second.texture_uploads, 0, "brak ponownych uploadów glifów");
    }

    /// Atlas grows by pages for both grayscale (R8/ALPHA) and RGBA8 colour glyphs and is
    /// released on reset/reload.
    #[test]
    fn gpu_glyph_atlas_uses_pages_and_fits_all_kinds() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(64, 64) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        for _ in 0..30 {
            assert!(gpu.alloc_atlas_slot(96, 96, false).is_some());
        }
        assert!(
            gpu.gray_atlas.pages.len() >= 2,
            "grayscale glyph atlas powinien dostać kolejne strony"
        );
        for _ in 0..30 {
            assert!(gpu.alloc_atlas_slot(128, 128, true).is_some());
        }
        assert!(
            gpu.color_atlas.pages.len() >= 2,
            "colour glyph atlas powinien dostać kolejne strony"
        );
        assert_eq!(
            gpu.stats().atlas_pages,
            0,
            "licznik aktualizuje się przy rysowaniu klatki"
        );
        gpu.reset_atlas();
        assert!(gpu.gray_atlas.pages.is_empty() && gpu.color_atlas.pages.is_empty());
    }

    /// Text at all supported scaling factors stays visible and matches the CPU rasterizer
    /// (same FreeType glyphs, tolerant comparison for blending differences).
    #[test]
    fn gpu_scaled_text_matches_cpu() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (w, h) = ((220.0 * scale) as u32, (70.0 * scale) as u32);
            let mut gpu = match GpuRenderer::new(w, h) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("pominięto: {e}");
                    return;
                }
            };
            if !gpu.text.has_font() {
                eprintln!("pominięto: brak fontu systemowego");
                return;
            }
            let mut scene = Scene::new();
            scene.text(
                TextRun::new(Point::new(8.0, 24.0), "Luna iClock — Witaj", 14.0)
                    .with_color(Color::WHITE),
            );
            scene.text(
                TextRun::new(Point::new(8.0, 52.0), "Witaj w Lunie", 26.0).with_color(Color::WHITE),
            );
            gpu.draw(&scene, scale, Color::BLACK);
            let mut cpu = SoftwareRenderer::new(w, h);
            cpu.draw(&scene, scale, Color::BLACK);
            let (mut lit_gpu, mut lit_cpu, mut mean_diff) = (0u64, 0u64, 0u64);
            for (a, b) in gpu.data().chunks_exact(4).zip(cpu.data().chunks_exact(4)) {
                let g = u16::from(a[0]) + u16::from(a[1]) + u16::from(a[2]);
                let c = u16::from(b[0]) + u16::from(b[1]) + u16::from(b[2]);
                if g > 90 {
                    lit_gpu += 1;
                }
                if c > 90 {
                    lit_cpu += 1;
                }
                mean_diff += u64::from(g.abs_diff(c));
            }
            assert!(lit_gpu > 100, "scale {scale}: GPU text invisible");
            let ratio = lit_gpu as f64 / lit_cpu.max(1) as f64;
            assert!(
                (0.6..=1.4).contains(&ratio),
                "scale {scale}: GPU/CPU lit ratio {ratio:.2}"
            );
            let mean = mean_diff as f64 / (w * h * 3) as f64;
            assert!(
                mean < 20.0,
                "scale {scale}: średnia różnica GPU-CPU {mean:.2}"
            );
        }
    }

    /// Text and shapes from the same Scene must line up on both backends at every
    /// supported scale factor (100–200%).
    #[test]
    fn gpu_scaled_mixed_scene_matches_cpu() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (w, h) = ((180.0 * scale) as u32, (110.0 * scale) as u32);
            let mut gpu = match GpuRenderer::new(w, h) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("pominięto: {e}");
                    return;
                }
            };
            let mut scene = Scene::new();
            scene.fill_rounded_rect(
                Rect::from_xywh(8.0, 8.0, 100.0, 36.0),
                8.0,
                Color::from_rgba8(40, 120, 220, 255),
            );
            scene.stroke_rounded_rect(
                Rect::from_xywh(8.0, 8.0, 100.0, 36.0),
                8.0,
                2.0,
                Color::from_rgba8(255, 255, 255, 255),
            );
            scene.fill_rect(
                Rect::from_xywh(120.0, 10.0, 40.0, 24.0),
                Color::from_rgba8(230, 80, 40, 170),
            );
            scene.push_clip(Rect::from_xywh(10.0, 54.0, 120.0, 20.0));
            scene.fill_rect(
                Rect::from_xywh(0.0, 50.0, 180.0, 40.0),
                Color::from_rgba8(0, 200, 120, 255),
            );
            scene.pop_clip();
            if gpu.text.has_font() {
                scene.text(
                    TextRun::new(Point::new(14.0, 78.0), "Luna 100%", 16.0)
                        .with_color(Color::WHITE),
                );
            }
            gpu.draw(&scene, scale, Color::BLACK);
            let mut cpu = SoftwareRenderer::new(w, h);
            cpu.draw(&scene, scale, Color::BLACK);
            let (mut lit_gpu, mut lit_cpu, mut mean_diff) = (0u64, 0u64, 0u64);
            for (a, b) in gpu.data().chunks_exact(4).zip(cpu.data().chunks_exact(4)) {
                let g = u16::from(a[0]) + u16::from(a[1]) + u16::from(a[2]);
                let c = u16::from(b[0]) + u16::from(b[1]) + u16::from(b[2]);
                if g > 90 {
                    lit_gpu += 1;
                }
                if c > 90 {
                    lit_cpu += 1;
                }
                mean_diff += u64::from(g.abs_diff(c));
            }
            assert!(lit_gpu > 100, "scale {scale}: mixed scene invisible");
            let ratio = lit_gpu as f64 / lit_cpu.max(1) as f64;
            assert!(
                (0.6..=1.4).contains(&ratio),
                "scale {scale}: GPU/CPU lit ratio {ratio:.2}"
            );
            let mean = mean_diff as f64 / (w * h * 3) as f64;
            assert!(
                mean < 20.0,
                "scale {scale}: średnia różnica GPU-CPU {mean:.2}"
            );
        }
    }

    /// Without `GL_EXT_texture_rg` the grayscale atlas must fall back to single-channel
    /// `GL_ALPHA` and the shader must read coverage from `.a`.
    #[test]
    fn gpu_glyph_atlas_falls_back_to_alpha_texture() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(220, 60) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        if !gpu.text.has_font() {
            eprintln!("pominięto: brak fontu systemowego");
            return;
        }
        gpu.gl.texture_rg = false;
        gpu.reset_atlas();
        let mut scene = Scene::new();
        scene.text(
            TextRun::new(Point::new(8.0, 34.0), "Witaj w Lunie", 20.0).with_color(Color::WHITE),
        );
        gpu.draw(&scene, 1.0, Color::BLACK);
        let lit = gpu.data().chunks_exact(4).filter(|p| p[0] > 100).count();
        assert!(lit > 100, "tekst z atlasem ALPHA musi być widoczny");
    }

    /// Filling all atlas pages mid-frame must flush the current glyph batch before
    /// replacing textures, then continue rendering correctly.
    #[test]
    fn gpu_glyph_atlas_reset_mid_frame_is_safe() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(700, 520) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        if !gpu.text.has_font() {
            eprintln!("pominięto: brak fontu systemowego");
            return;
        }
        let mut scene = Scene::new();
        for (i, size) in [
            8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0,
        ]
        .into_iter()
        .enumerate()
        {
            scene.text(
                TextRun::new(
                    Point::new(8.0, 22.0 + i as f64 * 42.0),
                    "Luna iClock: zegar światłowy, minutnik, stoper oraz kalendarz",
                    size,
                )
                .with_color(Color::WHITE),
            );
        }
        gpu.draw(&scene, 1.25, Color::BLACK);
        let stats = gpu.stats();
        assert!(stats.glyphs > 200);
        assert!(stats.draw_calls >= 1);
        let lit = gpu.data().chunks_exact(4).filter(|p| p[0] > 100).count();
        assert!(lit > 2000, "tekst po resecie atlasu musi być widoczny");
    }

    /// Repeated resizes, font reload and redraw must keep resources and pixels consistent.
    #[test]
    fn gpu_survives_resize_and_font_reload() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(64, 48) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let mut scene = Scene::new();
        scene.fill_rounded_rect(
            Rect::from_xywh(4.0, 4.0, 40.0, 24.0),
            6.0,
            Color::from_rgba8(0x40, 0x80, 0xff, 0xff),
        );
        for step in 0..12 {
            let (w, h) = (64 + step * 8, 48 + step * 4);
            gpu.resize(w, h);
            gpu.draw(&scene, 1.0, Color::BLACK);
            assert_eq!(gpu.data().len(), (w * h * 4) as usize);
            let i = ((12 * w + 12) as usize) * 4;
            assert_eq!(gpu.data()[i], 0x40, "step {step}: kolor po resize");
        }
        if gpu.text.has_font() {
            let mut text_scene = Scene::new();
            text_scene
                .text(TextRun::new(Point::new(4.0, 24.0), "Luna", 14.0).with_color(Color::WHITE));
            gpu.draw(&text_scene, 1.0, Color::BLACK);
            assert!(gpu.stats().glyphs > 0);
            gpu.reload_fonts();
            gpu.draw(&text_scene, 1.0, Color::BLACK);
            assert!(gpu.stats().glyphs > 0, "tekst po reload_fonts");
            assert!(gpu.stats().glyph_cache_misses > 0, "reload czyści cache");
        }
    }

    /// Creating and dropping renderers (closed windows/monitors) must release their
    /// GL objects and EGL contexts; otherwise repeated open/close leaks GPU memory.
    #[test]
    fn gpu_renderer_releases_resources_on_drop() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let image = Arc::new(ImageData::new(4, 4, vec![255; 64]));
        let mut scene = Scene::new();
        scene.fill_rounded_rect(
            Rect::from_xywh(2.0, 2.0, 20.0, 12.0),
            4.0,
            Color::from_rgba8(0x20, 0x40, 0x80, 0xff),
        );
        scene.image(Rect::from_xywh(0.0, 0.0, 4.0, 4.0), image);
        for _ in 0..8 {
            let mut gpu = match GpuRenderer::new(32, 32) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("pominięto: {e}");
                    return;
                }
            };
            gpu.draw(&scene, 1.0, Color::BLACK);
            assert_eq!(gpu.data().len(), 32 * 32 * 4);
            // `gpu` drops here; its textures, buffers, programs and EGL context must be freed.
        }
        // A new renderer still works after the previous contexts were destroyed.
        let mut last = GpuRenderer::new(16, 16).expect("kolejny kontekst EGL");
        last.draw(&scene, 1.0, Color::BLACK);
        assert_eq!(last.data().len(), 16 * 16 * 4);
    }

    /// Overlapping translucent shapes blend in the same order as the CPU renderer.
    #[test]
    fn gpu_translucent_overlap_matches_cpu() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(32, 32) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let mut scene = Scene::new();
        scene.fill_rect(
            Rect::from_xywh(4.0, 4.0, 16.0, 16.0),
            Color::from_rgba8(255, 0, 0, 160),
        );
        scene.fill_rect(
            Rect::from_xywh(12.0, 12.0, 16.0, 16.0),
            Color::from_rgba8(0, 0, 255, 128),
        );
        gpu.draw(&scene, 1.0, Color::BLACK);
        let mut cpu = SoftwareRenderer::new(32, 32);
        cpu.draw(&scene, 1.0, Color::BLACK);
        let i = (14 * 32 + 14) * 4;
        for c in 0..3 {
            let diff = (i16::from(gpu.data()[i + c]) - i16::from(cpu.data()[i + c])).abs();
            assert!(diff <= 8, "overlap kanał {c}: różnica {diff}");
        }
    }

    /// Interleaved non-overlapping shape + text rows must coalesce into 2 draw calls
    /// (1 shape batch + 1 glyph batch) instead of 2*N draw calls, while an overlapping
    /// shape drawn on top of text must flush and preserve exact painter's order.
    #[test]
    fn gpu_batches_interleaved_shapes_and_text_safely() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(240, 320) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        let mut scene = Scene::new();
        for row in 0..8 {
            let y = row as f64 * 36.0 + 4.0;
            scene.fill_rounded_rect(
                Rect::from_xywh(8.0, y, 224.0, 30.0),
                6.0,
                Color::from_rgba8(0x22, 0x28, 0x34, 0xff),
            );
            scene.text(
                TextRun::new(Point::new(16.0, y + 20.0), format!("Row {row}"), 14.0)
                    .with_color(Color::WHITE),
            );
        }
        gpu.draw(&scene, 1.0, Color::BLACK);
        let stats = gpu.last_stats;
        assert!(
            stats.draw_calls <= 2,
            "expected <= 2 draw calls for 8 non-overlapping shape+text rows, got {}",
            stats.draw_calls
        );

        // Now place a solid red overlay ON TOP of Row 0's text — it must flush and paint over the text.
        scene.fill_rect(
            Rect::from_xywh(8.0, 4.0, 224.0, 30.0),
            Color::from_rgba8(220, 20, 20, 255),
        );
        gpu.draw(&scene, 1.0, Color::BLACK);
        let px = ((16 * 240 + 24) * 4) as usize;
        let data = gpu.data();
        assert!(
            data[px] > 200 && data[px + 1] < 40 && data[px + 2] < 40,
            "overlapping shape must draw above prior text, got rgba={:?}",
            &data[px..px + 4]
        );
    }

    /// Dropping an `Arc<ImageData>` must immediately evict its GPU texture on the next
    /// frame instead of leaking VRAM for 120 frames.
    #[test]
    fn gpu_evicts_dropped_image_texture_immediately() {
        if !available() {
            eprintln!("pominięto: brak EGL/GPU");
            return;
        }
        let mut gpu = match GpuRenderer::new(32, 32) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("pominięto: {e}");
                return;
            }
        };
        {
            let image = Arc::new(ImageData::new(4, 4, vec![255; 64]));
            let mut scene = Scene::new();
            scene.image(Rect::from_xywh(0.0, 0.0, 4.0, 4.0), image);
            gpu.draw(&scene, 1.0, Color::BLACK);
            assert_eq!(gpu.textures.len(), 1);
        }
        // `image` has been dropped; the very next frame must evict its GL texture.
        let empty = Scene::new();
        gpu.draw(&empty, 1.0, Color::BLACK);
        assert_eq!(
            gpu.textures.len(),
            0,
            "dropped Arc<ImageData> must be evicted on the next frame"
        );
    }
}
