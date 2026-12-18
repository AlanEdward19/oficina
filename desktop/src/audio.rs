//! O volume da saída de som padrão, para a central da Dock.

#[cfg(windows)]
mod win {
    use crate::com::Com;
    use std::ffi::c_void;
    use windows_sys::core::GUID;

    const ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
    const IID_ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
    const IID_VOLUME: GUID = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);

    /// `IAudioEndpointVolume` da saída padrão.
    fn endpoint() -> Option<Com> {
        crate::dock::com_init();
        let devices = Com::create(ENUMERATOR, IID_ENUMERATOR)?;
        let (mut dev, mut vol) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: GetDefaultAudioEndpoint(eRender, eMultimedia) é o método 4 e Activate, o 3.
        unsafe {
            let default: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32 = devices.method(4);
            if default(devices.raw(), 0, 1, &mut dev) < 0 {
                return None;
            }
            let dev = Com::own(dev)?;
            let activate: unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void, *mut *mut c_void) -> i32 = dev.method(3);
            if activate(dev.raw(), &IID_VOLUME, 23, std::ptr::null(), &mut vol) < 0 {
                return None;
            }
        }
        Com::own(vol)
    }

    pub fn get() -> Option<(f32, bool)> {
        let v = endpoint()?;
        let (mut level, mut mute) = (0f32, 0i32);
        // SAFETY: GetMasterVolumeLevelScalar é o método 9 e GetMute, o 15.
        unsafe {
            let scalar: unsafe extern "system" fn(*mut c_void, *mut f32) -> i32 = v.method(9);
            let muted: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = v.method(15);
            (scalar(v.raw(), &mut level) >= 0 && muted(v.raw(), &mut mute) >= 0).then_some((level, mute != 0))
        }
    }

    pub fn set(level: f32) {
        let Some(v) = endpoint().filter(|_| level.is_finite()) else { return };
        // SAFETY: SetMasterVolumeLevelScalar é o método 7.
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> i32 = v.method(7);
            f(v.raw(), level.clamp(0.0, 1.0), std::ptr::null());
        }
    }

    pub fn mute(on: bool) {
        let Some(v) = endpoint() else { return };
        // SAFETY: SetMute é o método 14.
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> i32 = v.method(14);
            f(v.raw(), on as i32, std::ptr::null());
        }
    }
}

#[cfg(windows)]
pub use win::*;

// No Linux, pelo `pactl` (PulseAudio ou PipeWire).
#[cfg(target_os = "linux")]
pub use crate::linux::{set_mute as mute, set_volume as set, volume as get};

#[cfg(not(any(windows, target_os = "linux")))]
pub fn get() -> Option<(f32, bool)> {
    None
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn set(_: f32) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn mute(_: bool) {}
