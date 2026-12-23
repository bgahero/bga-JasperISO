/// Attach to the parent console when the Windows GUI binary is started with CLI flags.
pub fn attach_for_cli() {
    #[cfg(windows)]
    windows_attach();
}

#[cfg(windows)]
fn windows_attach() {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
        fn AllocConsole() -> i32;
        fn SetStdHandle(n_std_handle: u32, h_handle: *mut core::ffi::c_void) -> i32;
        fn GetStdHandle(n_std_handle: u32) -> *mut core::ffi::c_void;
        fn GetFileType(h_file: *mut core::ffi::c_void) -> u32;
        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *mut core::ffi::c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: *mut core::ffi::c_void,
        ) -> *mut core::ffi::c_void;
    }

    unsafe {
        const FILE_TYPE_DISK: u32 = 0x0001;
        const FILE_TYPE_PIPE: u32 = 0x0003;

        // A handle that is a pipe or a disk file was redirected by the caller
        // (for example `bga-JasperISO.exe --info game.iso > out.txt`, `| jq`,
        // or a test harness capturing output). Never replace those with the
        // console, or redirected/captured CLI output is silently lost.
        let is_redirected = |handle: *mut core::ffi::c_void| -> bool {
            if handle.is_null() || handle as isize == INVALID_HANDLE_VALUE {
                return false;
            }
            let kind = GetFileType(handle);
            kind == FILE_TYPE_DISK || kind == FILE_TYPE_PIPE
        };

        // Capture inherited handles before attaching, since AttachConsole can
        // assign fresh console handles to a GUI-subsystem process.
        let orig_stdout = GetStdHandle(STD_OUTPUT_HANDLE);
        let orig_stderr = GetStdHandle(STD_ERROR_HANDLE);
        let orig_stdin = GetStdHandle(STD_INPUT_HANDLE);
        let stdout_redirected = is_redirected(orig_stdout);
        let stderr_redirected = is_redirected(orig_stderr);
        let stdin_redirected = is_redirected(orig_stdin);

        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 && !(stdout_redirected || stderr_redirected) {
            // Only pop up a new console window when nothing is capturing output.
            let _ = AllocConsole();
        }

        let open_con = |name: &str, access: u32| -> *mut core::ffi::c_void {
            let wide: Vec<u16> = OsStr::new(name).encode_wide().chain(Some(0)).collect();
            CreateFileW(
                wide.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null_mut(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };

        let stdout = open_con("CONOUT$", GENERIC_READ | GENERIC_WRITE);
        if stdout as isize != INVALID_HANDLE_VALUE {
            if !stdout_redirected {
                SetStdHandle(STD_OUTPUT_HANDLE, stdout);
            }
            if !stderr_redirected {
                SetStdHandle(STD_ERROR_HANDLE, stdout);
            }
        }
        let stdin = open_con("CONIN$", GENERIC_READ | GENERIC_WRITE);
        if stdin as isize != INVALID_HANDLE_VALUE && !stdin_redirected {
            SetStdHandle(STD_INPUT_HANDLE, stdin);
        }
    }
}
