use std::{ffi::{CString, c_char, c_void}, path::{Path, PathBuf}, ptr::NonNull};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(crate) const MOD: &str = "orca-review";

unsafe extern "C" {
    fn herdorca_review_create(address: *const c_char) -> *mut c_void;
    fn herdorca_review_show(view: *mut c_void, parent: *mut c_void, x: f64, y: f64, width: f64, height: f64);
    fn herdorca_review_hide(view: *mut c_void);
    fn herdorca_review_destroy(view: *mut c_void);
}

pub(crate) struct Browser(NonNull<c_void>);

impl Browser {
    pub(crate) fn new(address: &str) -> Result<Self, String> {
        let address = CString::new(address).map_err(|_| "Invalid orca-diff URL")?;
        // The browser is created, used and dropped by GPUI on the AppKit thread.
        NonNull::new(unsafe { herdorca_review_create(address.as_ptr()) })
            .map(Self)
            .ok_or_else(|| "orca-diff must return a loopback HTTP URL".into())
    }

    pub(crate) fn hide(&self) {
        unsafe { herdorca_review_hide(self.0.as_ptr()) };
    }

    pub(crate) fn show(&self, bounds: gpui::Bounds<gpui::Pixels>, window: &mut gpui::Window) {
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
        let px = |value: gpui::Pixels| f64::from(f32::from(value));
        unsafe {
            herdorca_review_show(self.0.as_ptr(), handle.ns_view.as_ptr(),
                px(bounds.origin.x), px(bounds.origin.y), px(bounds.size.width), px(bounds.size.height));
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        unsafe { herdorca_review_destroy(self.0.as_ptr()) };
    }
}

pub(crate) fn review_url(folder: &Path) -> Result<String, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or("Home directory is unavailable")?;
    let entry = std::env::var_os("HERDORCA_ORCA_DIFF").map(PathBuf::from)
        .or_else(|| ["projects/orca-diff/bin/orca-diff.ts", ".local/share/orca-diff/bin/orca-diff.ts"]
            .into_iter().map(|path| home.join(path)).find(|path| path.is_file()))
        .ok_or("orca-diff was not found. Set HERDORCA_ORCA_DIFF to its bin/orca-diff.ts.")?;
    let node = std::env::var_os("HERDR_ORCA_NODE").unwrap_or_else(|| "node".into());
    let mut path = vec![PathBuf::from("/usr/local/bin"), PathBuf::from("/opt/homebrew/bin"), home.join(".local/bin")];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    let output = crate::spawn::command(node).arg(entry)
        .arg("--url-only").arg(folder).current_dir(folder)
        .env("PATH", std::env::join_paths(path).map_err(|_| "Invalid PATH")?)
        .output().map_err(|_| "Could not start orca-diff")?;
    if !output.status.success() {
        return Err("orca-diff could not open this worktree. Check its installed build and server log.".into());
    }
    String::from_utf8(output.stdout).map(|line| line.trim().to_owned())
        .map_err(|_| "orca-diff returned an invalid URL".into())
}
