//! First-launch desktop shortcut for Windows.
//! Creates `Serein.lnk` on the Desktop once; silently does nothing if it already exists,
//! the Desktop path is unavailable, or any COM call fails.

/// Spawns a background thread to create the Desktop shortcut if it is absent.
/// No-op on non-Windows platforms or when the app is in demo mode.
pub fn create_if_absent(demo: bool) {
	if demo {
		return;
	}
	#[cfg(target_os = "windows")]
	std::thread::spawn(|| {
		let _ = create();
	});
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn create() -> windows::core::Result<()> {
	use std::ffi::OsString;
	use std::os::windows::ffi::OsStringExt;
	use std::path::PathBuf;
	use windows::Win32::{
		System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
		UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
	};

	// Get the executable path; bail if unavailable or non-UTF-8.
	let exe = std::env::current_exe().map_err(|_| windows::core::Error::from_win32())?;
	let Some(exe_str) = exe.to_str() else {
		return Ok(());
	};

	// Get the Desktop folder path and free the shell-allocated buffer.
	let desktop_pwstr =
		unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)? };
	let desktop_path = {
		let len = unsafe { (0..).take_while(|&i| *desktop_pwstr.0.add(i) != 0).count() };
		let slice = unsafe { std::slice::from_raw_parts(desktop_pwstr.0, len) };
		PathBuf::from(OsString::from_wide(slice))
	};
	unsafe { CoTaskMemFree(Some(desktop_pwstr.0.cast())) };

	let lnk_path = desktop_path.join("Serein.lnk");
	if lnk_path.exists() {
		return Ok(());
	}
	let Some(lnk_str) = lnk_path.to_str() else {
		return Ok(());
	};

	// Initialize COM for this thread; uninitialize before returning.
	unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };

	let result = create_link(exe_str, lnk_str, exe.parent().and_then(|p| p.to_str()));
	unsafe { CoUninitialize() };
	result
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn create_link(
	exe: &str,
	lnk: &str,
	work_dir: Option<&str>,
) -> windows::core::Result<()> {
	use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, IPersistFile};
	use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
	use windows::core::{Interface, PCWSTR};

	fn wide(s: &str) -> Vec<u16> {
		s.encode_utf16().chain(Some(0)).collect()
	}

	let exe_w = wide(exe);
	let lnk_w = wide(lnk);
	let desc_w = wide("Serein");

	let link: IShellLinkW =
		unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };

	unsafe {
		link.SetPath(PCWSTR(exe_w.as_ptr()))?;
		link.SetDescription(PCWSTR(desc_w.as_ptr()))?;
		link.SetIconLocation(PCWSTR(exe_w.as_ptr()), 0)?;
		if let Some(dir) = work_dir {
			let dir_w = wide(dir);
			link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))?;
		}
	}

	let persist: IPersistFile = link.cast()?;
	unsafe { persist.Save(PCWSTR(lnk_w.as_ptr()), true)? };
	Ok(())
}
