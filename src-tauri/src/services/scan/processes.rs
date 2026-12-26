//! Running-process discovery for agent instances (read-only).
//!
//! Uses the Win32 ToolHelp snapshot + process query APIs directly through
//! `windows-sys`, without pulling in a heavy process crate. Only candidate
//! processes (codex / deepseek harness / workbuddy) are opened. On other
//! platforms the scan returns an empty list.

/// One process entry relevant to agent instance detection.
#[derive(Debug, Clone)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub started_at_ms: Option<i64>,
    pub is_foreground: bool,
    pub window_title: Option<String>,
}

fn is_candidate(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("codex")
        || lower.contains("chatgpt")
        || lower.contains("deepseek")
        || lower == "dsh"
        || lower == "dsh.exe"
        || lower.contains("workbuddy")
        || lower.contains("doubao")
}

#[cfg(windows)]
pub fn scan() -> Vec<ProcessEntry> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    };

    fn utf16_to_string(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    fn filetime_to_ms(ft: FILETIME) -> i64 {
        let raw = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
        // 100-ns intervals since 1601-01-01 → Unix epoch milliseconds.
        (raw as i64) / 10_000 - 11_644_473_600_000
    }

    let mut entries: Vec<ProcessEntry> = Vec::new();
    unsafe {
        let foreground = GetForegroundWindow();
        let mut foreground_pid: u32 = 0;
        let mut foreground_title: Option<String> = None;
        if !foreground.is_null() {
            GetWindowThreadProcessId(foreground, &mut foreground_pid);
            let length = GetWindowTextLengthW(foreground);
            if length > 0 {
                let mut buffer = vec![0u16; (length + 1) as usize];
                let written = GetWindowTextW(foreground, buffer.as_mut_ptr(), buffer.len() as i32);
                if written > 0 {
                    foreground_title = Some(utf16_to_string(&buffer[..written as usize]));
                }
            }
        }

        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return entries;
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snapshot, &mut entry) != 0;
        while ok {
            let pid = entry.th32ProcessID;
            let name = utf16_to_string(&entry.szExeFile);
            if pid != 0 && is_candidate(&name) {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if handle.is_null() {
                    // Cannot open the process (e.g. elevated or packaged app):
                    // still report it as a running instance, without details.
                    entries.push(ProcessEntry {
                        pid,
                        name: name.clone(),
                        exe_path: None,
                        started_at_ms: None,
                        is_foreground: pid == foreground_pid,
                        window_title: if pid == foreground_pid {
                            foreground_title.clone()
                        } else {
                            None
                        },
                    });
                } else {
                    let mut image_buffer = [0u16; 1024];
                    let mut image_len = image_buffer.len() as u32;
                    let exe_path = if QueryFullProcessImageNameW(
                        handle,
                        0,
                        image_buffer.as_mut_ptr(),
                        &mut image_len,
                    ) != 0
                    {
                        Some(String::from_utf16_lossy(&image_buffer[..image_len as usize]))
                    } else {
                        None
                    };

                    let mut creation = FILETIME {
                        dwLowDateTime: 0,
                        dwHighDateTime: 0,
                    };
                    let mut exit = FILETIME {
                        dwLowDateTime: 0,
                        dwHighDateTime: 0,
                    };
                    let mut kernel = FILETIME {
                        dwLowDateTime: 0,
                        dwHighDateTime: 0,
                    };
                    let mut user = FILETIME {
                        dwLowDateTime: 0,
                        dwHighDateTime: 0,
                    };
                    let started_at_ms = if GetProcessTimes(
                        handle,
                        &mut creation,
                        &mut exit,
                        &mut kernel,
                        &mut user,
                    ) != 0
                    {
                        Some(filetime_to_ms(creation))
                    } else {
                        None
                    };
                    CloseHandle(handle);

                    let is_foreground = pid == foreground_pid;
                    entries.push(ProcessEntry {
                        pid,
                        name,
                        exe_path,
                        started_at_ms,
                        is_foreground,
                        window_title: if is_foreground {
                            foreground_title.clone()
                        } else {
                            None
                        },
                    });
                }
            }
            ok = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    entries
}

#[cfg(not(windows))]
pub fn scan() -> Vec<ProcessEntry> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_matching_is_case_insensitive() {
        assert!(is_candidate("codex.exe"));
        assert!(is_candidate("Codex Desktop"));
        assert!(is_candidate("DeepSeek Harness.exe"));
        assert!(is_candidate("workbuddy.exe"));
        assert!(!is_candidate("explorer.exe"));
        assert!(!is_candidate("notepad.exe"));
    }
}
