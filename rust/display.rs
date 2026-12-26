use std::io;

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub key: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub hz: f64,
    pub wireless: bool,
}
#[cfg(windows)]
mod platform {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Devices::Display::*;
    fn topology() -> io::Result<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>)> {
        let (mut p, mut m) = (0, 0);
        // Windows supplies the array lengths. A hot-plug can change them between calls.
        unsafe {
            for _ in 0..4 {
                let code = GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p, &mut m);
                if code != 0 {
                    return Err(io::Error::from_raw_os_error(code as i32));
                }
                let mut paths = vec![std::mem::zeroed(); p as usize];
                let mut modes = vec![std::mem::zeroed(); m as usize];
                let code = QueryDisplayConfig(
                    QDC_ONLY_ACTIVE_PATHS,
                    &mut p,
                    paths.as_mut_ptr(),
                    &mut m,
                    modes.as_mut_ptr(),
                    null_mut(),
                );
                if code == 122 {
                    continue;
                }
                if code != 0 {
                    return Err(io::Error::from_raw_os_error(code as i32));
                }
                paths.truncate(p as usize);
                modes.truncate(m as usize);
                return Ok((paths, modes));
            }
        }
        Err(io::Error::other("Display configuration changed"))
    }
    fn key(p: &DISPLAYCONFIG_PATH_INFO) -> String {
        let t = p.targetInfo;
        // The adapter LUID can change across Windows sessions. Prefer the
        // monitor device path, which also distinguishes identical panels.
        unsafe {
            let mut name: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
            name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            name.header.size = std::mem::size_of_val(&name) as u32;
            name.header.adapterId = t.adapterId;
            name.header.id = t.id;
            if DisplayConfigGetDeviceInfo(&mut name.header) == 0 && name.monitorDevicePath[0] != 0 {
                let path = &name.monitorDevicePath;
                let len = path.iter().position(|v| *v == 0).unwrap_or(path.len());
                return String::from_utf16_lossy(&path[..len]).to_lowercase();
            }
        }
        format!("{}:{}:{}", t.adapterId.HighPart, t.adapterId.LowPart, t.id)
    }
    fn wireless(p: &DISPLAYCONFIG_PATH_INFO) -> bool {
        let t = p.targetInfo;
        if t.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST {
            return true;
        }
        // The target may report HDMI while its adapter identifies a wireless receiver.
        unsafe {
            let mut name: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
            name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            name.header.size = std::mem::size_of_val(&name) as u32;
            name.header.adapterId = t.adapterId;
            name.header.id = t.id;
            DisplayConfigGetDeviceInfo(&mut name.header) == 0
                && name.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST
        }
    }
    pub fn screens() -> io::Result<Vec<Screen>> {
        let (paths, modes) = topology()?;
        Ok(paths
            .iter()
            .filter_map(|p| {
                // QueryDisplayConfig without virtual mode flags returns a source mode index.
                let m = modes.get(unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize)?;
                if m.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
                    return None;
                }
                let mode = unsafe { m.Anonymous.sourceMode };
                Some(Screen {
                    key: key(p),
                    x: mode.position.x,
                    y: mode.position.y,
                    width: mode.width,
                    height: mode.height,
                    hz: {
                        let r = p.targetInfo.refreshRate;
                        if r.Denominator > 0 && r.Numerator > 0 {
                            r.Numerator as f64 / r.Denominator as f64
                        } else {
                            60.
                        }
                    },
                    wireless: wireless(p),
                })
            })
            .collect())
    }
    pub fn disconnect(receiver: &str) -> io::Result<()> {
        let (mut paths, modes) = topology()?;
        let old = paths.len();
        paths.retain(|p| key(p) != receiver || !wireless(p));
        if paths.len() == old || paths.is_empty() {
            return Ok(());
        }
        // Both arrays are from the same query. Never remove an unrelated display.
        let code = unsafe {
            SetDisplayConfig(
                paths.len() as u32,
                paths.as_ptr(),
                modes.len() as u32,
                modes.as_ptr(),
                SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG,
            )
        };
        if code != 0 {
            return Err(io::Error::from_raw_os_error(code));
        }
        Ok(())
    }
    pub fn extend() -> io::Result<()> {
        // SDC_TOPOLOGY_EXTEND requires no caller-supplied paths or modes.
        let code =
            unsafe { SetDisplayConfig(0, null(), 0, null(), SDC_APPLY | SDC_TOPOLOGY_EXTEND) };
        if code != 0 {
            return Err(io::Error::from_raw_os_error(code));
        }
        Ok(())
    }
    pub fn picker() -> io::Result<()> {
        crate::media::tool("explorer.exe")
            .arg("ms-settings-connectabledevices:devicediscovery")
            .spawn()
            .map(|_| ())
    }
}
#[cfg(not(windows))]
mod platform {
    use super::*;
    pub fn screens() -> io::Result<Vec<Screen>> {
        Ok(vec![])
    }
    pub fn disconnect(_: &str) -> io::Result<()> {
        Ok(())
    }
    pub fn extend() -> io::Result<()> {
        Ok(())
    }
    pub fn picker() -> io::Result<()> {
        Err(io::Error::other("Cast requires Windows"))
    }
}
pub use platform::*;

#[derive(Default)]
pub struct Displays {
    pub screens: Vec<Screen>,
    pub mirror: Option<Screen>,
    pub waiting: Option<(Vec<Screen>, std::time::Instant)>,
    pub receiver: Option<String>,
    pub extended: bool,
}
impl Displays {
    pub fn refresh(&mut self, screens: Vec<Screen>) -> io::Result<()> {
        if let Some(old) = &self.mirror {
            self.mirror = screens.iter().find(|s| s.key == old.key).cloned();
            if self.mirror.is_none() {
                self.receiver = None
            }
        }
        self.screens = screens;
        if let Some((known, start)) = &self.waiting {
            if start.elapsed().as_secs() >= 60 {
                self.waiting = None;
                return Err(io::Error::other("No receiver connected"));
            }
            let new: Vec<_> = self
                .screens
                .iter()
                .filter(|s| s.wireless && !known.iter().any(|k| k.key == s.key))
                .collect();
            if let [s] = new.as_slice() {
                if self.screens.len() > 1
                    && self
                        .screens
                        .iter()
                        .all(|other| other.key == s.key || (s.x, s.y) != (other.x, other.y))
                {
                    self.mirror = Some((*s).clone());
                    self.receiver = Some(s.key.clone());
                    self.waiting = None;
                } else if !self.extended {
                    self.extended = true;
                    extend()?
                }
            }
        }
        Ok(())
    }
    pub fn stop(&mut self) -> io::Result<()> {
        self.waiting = None;
        self.mirror = None;
        if let Some(key) = self.receiver.as_ref() {
            disconnect(key)?;
            self.receiver = None
        }
        Ok(())
    }
}
