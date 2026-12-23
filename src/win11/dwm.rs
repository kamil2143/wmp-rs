use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Applies native Windows 11 DWM styling to the window:
/// - Immersive dark mode caption
/// - Rounded window corners (`DWMWCP_ROUND`)
/// - Mica / Acrylic system backdrop (`DWMSBT_MAINWINDOW` / `DWMSBT_TRANSIENTWINDOW`)
pub fn apply_win11_effects<W: HasWindowHandle>(window: &W) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
            DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWM_SYSTEMBACKDROP_TYPE,
        };

        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return;
        };

        let hwnd = HWND(win32.hwnd.get() as *mut c_void);

        unsafe {
            // Enable dark mode frame
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );

            // Windows 11 rounded corners
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const c_void,
                std::mem::size_of_val(&corner) as u32,
            );

            // System backdrop: 2 = DWMSBT_MAINWINDOW (Mica), 3 = DWMSBT_TRANSIENTWINDOW (Acrylic)
            let backdrop = DWM_SYSTEMBACKDROP_TYPE(2);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const _ as *const c_void,
                std::mem::size_of_val(&backdrop) as u32,
            );
        }
    }

    #[cfg(not(windows))]
    let _ = window;
}
