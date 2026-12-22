//! Windows Media Foundation in frame-server mode. One shared Direct3D device,
//! one surface per video. All WGL calls run on eframe's render thread.
use crate::wall::Playback;
use eframe::{
    egui::TextureId,
    glow::{self, HasContext},
};
use image::RgbaImage;
use std::{
    cell::{OnceCell, RefCell},
    ffi::c_void,
    path::Path,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HMODULE, RECT, S_OK},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
            OpenGL::wglGetProcAddress,
        },
        Media::MediaFoundation::*,
        System::Com::*,
    },
    core::{BSTR, Interface, Result, implement, s},
};

type Handle = *mut c_void;
type Access = unsafe extern "system" fn(Handle, i32, *const Handle) -> i32;
type Name = (glow::Texture, TextureId);

struct Interop {
    close: unsafe extern "system" fn(Handle) -> i32,
    register: unsafe extern "system" fn(Handle, Handle, u32, u32, u32) -> Handle,
    unregister: unsafe extern "system" fn(Handle, Handle) -> i32,
    lock: Access,
    unlock: Access,
    handle: Handle,
}

impl Interop {
    fn open(device: &ID3D11Device) -> Result<Self> {
        // WGL extension entry points use WINAPI. Resolve the whole set before
        // opening a device so an unsupported driver cannot leak a handle.
        macro_rules! proc {
            ($name:literal, $signature:ty) => {{
                let f = wglGetProcAddress(s!($name)).ok_or(E_FAIL)?;
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $signature>(f)
            }};
        }
        unsafe {
            let open = proc!(
                "wglDXOpenDeviceNV",
                unsafe extern "system" fn(Handle) -> Handle
            );
            let api = Self {
                close: proc!(
                    "wglDXCloseDeviceNV",
                    unsafe extern "system" fn(Handle) -> i32
                ),
                register: proc!(
                    "wglDXRegisterObjectNV",
                    unsafe extern "system" fn(Handle, Handle, u32, u32, u32) -> Handle
                ),
                unregister: proc!(
                    "wglDXUnregisterObjectNV",
                    unsafe extern "system" fn(Handle, Handle) -> i32
                ),
                lock: proc!("wglDXLockObjectsNV", Access),
                unlock: proc!("wglDXUnlockObjectsNV", Access),
                handle: open(device.as_raw()),
            };
            if api.handle.is_null() {
                return Err(E_FAIL.into());
            }
            Ok(api)
        }
    }
}
impl Drop for Interop {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                (self.close)(self.handle);
            }
        }
    }
}

struct Foundation;
impl Foundation {
    fn start() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                CoUninitialize();
                return Err(e);
            }
        }
        Ok(Self)
    }
}
impl Drop for Foundation {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

struct Device {
    interop: Interop,
    d3d: ID3D11Device,
    manager: IMFDXGIDeviceManager,
    factory: IMFMediaEngineClassFactory,
    gl: Arc<glow::Context>,
    // eframe owns registered GL names until exit. Reuse them across tile
    // changes, keeping the count bounded by the peak number of players.
    available: RefCell<Vec<Name>>,
    _foundation: Foundation,
}
impl Device {
    fn new(frame: &eframe::Frame) -> Result<Rc<Self>> {
        let gl = frame.gl().ok_or(E_FAIL)?.clone();
        let foundation = Foundation::start()?;
        unsafe {
            let mut device = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let d3d = device.ok_or(E_FAIL)?;
            // Media Foundation can submit work from its own worker threads.
            let _ = d3d
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let mut token = 0;
            let mut manager = None;
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or(E_FAIL)?;
            manager.ResetDevice(&d3d, token)?;
            let factory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            Ok(Rc::new(Self {
                interop: Interop::open(&d3d)?,
                d3d,
                manager,
                factory,
                gl,
                available: RefCell::default(),
                _foundation: foundation,
            }))
        }
    }
}

#[derive(Default)]
pub struct Runtime(OnceCell<Result<Rc<Device>>>);
impl Runtime {
    pub fn open(
        &self,
        frame: &mut eframe::Frame,
        path: &Path,
        size: (u32, u32),
        at: f32,
    ) -> Option<Video> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        if !matches!(ext.as_str(), "mp4" | "mov" | "m4v" | "mkv" | "avi") {
            return None;
        }
        let device = self.0.get_or_init(|| Device::new(frame)).as_ref().ok()?;
        let source = url::Url::from_file_path(path).ok()?;
        Video::new(device.clone(), frame, source.as_str(), size, at)
            .inspect_err(|e| eprintln!("Windows video unavailable: {e}"))
            .ok()
    }
}

pub struct Surface {
    device: Rc<Device>,
    texture: ID3D11Texture2D,
    object: Handle,
    name: Name,
    pub size: (u32, u32),
    locked: bool,
}
impl Surface {
    fn new(device: Rc<Device>, frame: &mut eframe::Frame, size: (u32, u32)) -> Result<Self> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
            ..Default::default()
        };
        unsafe {
            let mut texture = None;
            device
                .d3d
                .CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = texture.ok_or(E_FAIL)?;
            let name = match device.available.borrow_mut().pop() {
                Some(name) => name,
                None => {
                    let tex = device.gl.create_texture().map_err(|_| E_FAIL)?;
                    (tex, frame.register_native_glow_texture(tex))
                }
            };
            let api = &device.interop;
            // WGL_ACCESS_READ_ONLY_NV = 0. Only D3D writes the pixels.
            let object = (api.register)(
                api.handle,
                texture.as_raw(),
                name.0.0.get(),
                glow::TEXTURE_2D,
                0,
            );
            if object.is_null() {
                device.available.borrow_mut().push(name);
                return Err(E_FAIL.into());
            }
            Ok(Self {
                device,
                texture,
                object,
                name,
                size,
                locked: false,
            })
        }
    }
    fn access(&mut self, lock: bool) -> Result<()> {
        if lock == self.locked {
            return Ok(());
        }
        let api = &self.device.interop;
        let f = if lock { api.lock } else { api.unlock };
        if unsafe { f(api.handle, 1, &self.object) } == 0 {
            return Err(E_FAIL.into());
        }
        self.locked = lock;
        Ok(())
    }
    fn transfer(&mut self, engine: &IMFMediaEngine) -> Result<()> {
        let first = !self.locked;
        self.access(false)?;
        let dest = RECT {
            right: self.size.0 as i32,
            bottom: self.size.1 as i32,
            ..Default::default()
        };
        unsafe {
            engine.TransferVideoFrame(&self.texture, None, &dest, None)?;
        }
        self.access(true)?;
        if first {
            let gl = &self.device.gl;
            unsafe {
                let previous = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.name.0));
                for param in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, param, glow::LINEAR as i32);
                }
                for param in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, param, glow::CLAMP_TO_EDGE as i32);
                }
                gl.bind_texture(glow::TEXTURE_2D, previous);
            }
        }
        Ok(())
    }
    pub fn id(&self) -> TextureId {
        self.name.1
    }
    // Only exports need CPU pixels. Normal playback uses the shared texture.
    pub fn read(&self) -> RgbaImage {
        let mut pixels = RgbaImage::new(self.size.0, self.size.1);
        let gl = &self.device.gl;
        unsafe {
            let previous = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.name.0));
            gl.get_tex_image(
                glow::TEXTURE_2D,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(pixels.as_mut())),
            );
            gl.bind_texture(glow::TEXTURE_2D, previous);
        }
        pixels
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        let _ = self.access(false);
        let api = &self.device.interop;
        if unsafe { (api.unregister)(api.handle, self.object) } != 0 {
            self.device.available.borrow_mut().push(self.name);
        }
    }
}

#[implement(IMFMediaEngineNotify)]
struct Notify(Arc<AtomicBool>);
impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _: usize, _: u32) -> Result<()> {
        if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 {
            self.0.store(true, Ordering::Release);
        }
        Ok(())
    }
}

pub struct Video {
    engine: IMFMediaEngine,
    surface: Surface,
    failed: Arc<AtomicBool>,
    seek: Option<f64>,
    last_frame: Instant,
    pub frames: u64,
}
impl Video {
    fn new(
        device: Rc<Device>,
        frame: &mut eframe::Frame,
        source: &str,
        size: (u32, u32),
        at: f32,
    ) -> Result<Self> {
        let surface = Surface::new(device.clone(), frame, size)?;
        let failed = Arc::new(AtomicBool::new(false));
        let notify: IMFMediaEngineNotify = Notify(failed.clone()).into();
        unsafe {
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 3)?;
            let attrs = attrs.ok_or(E_FAIL)?;
            attrs.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            attrs.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &device.manager)?;
            attrs.SetUINT32(
                &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
                DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
            )?;
            let engine = device.factory.CreateInstance(0, &attrs)?;
            let video = Self {
                engine,
                surface,
                failed,
                seek: (at > 0.).then_some(at as f64),
                last_frame: Instant::now(),
                frames: 0,
            };
            video.engine.SetMuted(true)?;
            video.engine.SetSource(&BSTR::from(source))?;
            video.engine.Load()?;
            Ok(video)
        }
    }
    pub fn surface(&self) -> Option<&Surface> {
        self.surface.locked.then_some(&self.surface)
    }
    pub fn seek(&mut self, time: f32) {
        self.seek = Some(time as f64);
        self.last_frame = Instant::now();
    }
    pub fn update(&mut self, p: &Playback, paused: bool) -> Result<(f32, bool)> {
        let engine = &self.engine;
        let paused = paused || p.paused;
        if self.failed.load(Ordering::Acquire) {
            return Err(windows::core::Error::new(
                E_FAIL,
                "Windows could not play this stream",
            ));
        }
        unsafe {
            // Opening a file can take longer than fetching the next frame.
            let timeout = if self.frames == 0 { 15 } else { 5 };
            if self.last_frame.elapsed() > Duration::from_secs(timeout)
                && (!paused || !self.surface.locked)
            {
                return Err(windows::core::Error::new(
                    E_FAIL,
                    format!(
                        "No video frames (ready {}, seeking {}, position {}, paused {})",
                        engine.GetReadyState(),
                        engine.IsSeeking().as_bool(),
                        engine.GetCurrentTime(),
                        engine.IsPaused().as_bool()
                    ),
                ));
            }
            if engine.GetReadyState() < MF_MEDIA_ENGINE_READY_HAVE_METADATA.0 as u16 {
                return Ok((p.time, false));
            }
            // Start the presentation clock before seeking. On a freshly
            // opened source a seek can otherwise wait indefinitely for Play.
            let muted = p.muted || paused || self.seek.is_some() || engine.IsSeeking().as_bool();
            if engine.GetMuted().as_bool() != muted {
                engine.SetMuted(muted)?;
            }
            let ended = engine.IsEnded().as_bool();
            let hold = paused
                && self.surface.locked
                && self.seek.is_none()
                && !engine.IsSeeking().as_bool();
            if (!ended || self.seek.is_some()) && engine.IsPaused().as_bool() != hold {
                if hold {
                    engine.Pause()?;
                } else {
                    engine.Play()?;
                }
            }
            if let Some(at) = self.seek.take() {
                engine.SetCurrentTime(at)?;
                return Ok((p.time, false));
            }
            // Seeking completes only after the frame server consumes the new
            // sample. Continue ticking while IsSeeking is true.
            if !engine.IsSeeking().as_bool() && engine.GetPlaybackRate() != p.speed as f64 {
                engine.SetPlaybackRate(p.speed as f64)?;
            }
            // The generated wrapper maps both S_OK and S_FALSE to Ok. A
            // transfer is valid only on S_OK (a newly available sample).
            let mut pts = 0;
            let status = (engine.vtable().OnVideoStreamTick)(engine.as_raw(), &mut pts);
            status.ok()?;
            if status == S_OK {
                self.surface.transfer(engine)?;
                self.frames += 1;
                self.last_frame = Instant::now();
                if paused && !hold {
                    engine.Pause()?;
                }
            } else if paused && self.surface.locked {
                self.last_frame = Instant::now();
            }
            if engine.IsSeeking().as_bool() {
                return Ok((p.time, false));
            }
            Ok((engine.GetCurrentTime() as f32, ended))
        }
    }
}
impl Drop for Video {
    fn drop(&mut self) {
        unsafe {
            let _ = self.engine.Shutdown();
        }
    }
}
