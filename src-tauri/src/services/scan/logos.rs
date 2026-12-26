//! Extracts the agent products' OWN icons from their installed executables
//! (or the icon file / shortcut icon location). No hand-drawn brand marks:
//! the real `.ico` shipped with each client is read (read-only) and inlined as
//! a base64 data URL.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::models::environment::InstanceInfo;

struct LogoSpec {
    id: &'static str,
    exe_names: &'static [&'static str],
    exclude: &'static [&'static str],
    /// Top-level directory / shortcut name fragments that may host this product.
    dir_keywords: &'static [&'static str],
}

const SPECS: &[LogoSpec] = &[
    LogoSpec {
        id: "codex",
        exe_names: &["ChatGPT.exe", "Codex.exe", "codex.exe"],
        exclude: &["sandbox-bin", "sandbox", "cc switch", "cc-switch", "command-runner", "rg.exe"],
        dir_keywords: &["chatgpt", "openai"],
    },
    LogoSpec {
        id: "dsh",
        exe_names: &["DeepSeek Harness.exe"],
        exclude: &["uninstall", "update"],
        dir_keywords: &["dsh", "deepseek", "harness"],
    },
    LogoSpec {
        id: "workbuddy",
        exe_names: &["WorkBuddy.exe"],
        exclude: &["uninstall", "update", "share-target", "versions", ".stub"],
        dir_keywords: &["workbuddy"],
    },
    LogoSpec {
        id: "doubao",
        exe_names: &["Doubao.exe"],
        exclude: &["uninstall", "update", "linkrouter", "proxy", "launcher", "browser"],
        dir_keywords: &["doubao", "豆包"],
    },
];

/// Detected installed products: `(agent id, executable or icon file)`.
pub fn installed_products(instances: &[InstanceInfo]) -> Vec<(String, PathBuf)> {
    let roots = search_roots();
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for spec in SPECS {
        for candidate in candidate_paths(spec, instances, &roots) {
            if candidate.is_file() {
                out.push((spec.id.to_string(), candidate));
                break;
            }
        }
    }
    out
}

/// Collects `agent id -> data URL` for every installed product (real icon).
pub fn collect(instances: &[InstanceInfo], installed: &[(String, PathBuf)]) -> HashMap<String, String> {
    let roots = search_roots();
    let mut logos: HashMap<String, String> = HashMap::new();
    for spec in SPECS {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some((_, exe)) = installed.iter().find(|(id, _)| id == spec.id) {
            candidates.push(exe.clone());
        }
        candidates.extend(candidate_paths(spec, instances, &roots));
        for candidate in candidates {
            if !candidate.is_file() {
                continue;
            }
            let bytes = if candidate.extension().and_then(|ext| ext.to_str()).map(|ext| ext.eq_ignore_ascii_case("ico")).unwrap_or(false) {
                std::fs::read(&candidate).ok()
            } else {
                extract_icon(&candidate)
            };
            if let Some(bytes) = bytes {
                logos.insert(
                    spec.id.to_string(),
                    format!("data:image/x-icon;base64,{}", base64_encode(&bytes)),
                );
                break;
            }
        }
    }
    logos
}

fn candidate_paths(spec: &LogoSpec, instances: &[InstanceInfo], roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    // 1. Icon locations referenced by desktop shortcuts (the client's own
    //    brand icon — e.g. Doubao's icon.ico / ChatGPT's packaged exe).
    if let Some(desktop) = desktop_dir() {
        if let Ok(entries) = std::fs::read_dir(&desktop) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if !name.ends_with(".lnk") {
                    continue;
                }
                if spec.dir_keywords.iter().any(|keyword| name.contains(keyword)) {
                    for target in icon_paths_from_lnk(&path) {
                        if !out.contains(&target) {
                            out.push(target);
                        }
                    }
                }
            }
        }
    }
    // 2. Executable of a running instance.
    if let Some(exe) = instances
        .iter()
        .find(|instance| instance.agent_id == spec.id)
        .and_then(|instance| instance.executable_path.clone())
    {
        let path = PathBuf::from(exe);
        if !out.contains(&path) {
            out.push(path);
        }
    }
    // 3. Bounded directory search.
    for exe in find_executables(spec, roots) {
        if !out.contains(&exe) {
            out.push(exe);
        }
    }
    out
}

fn search_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        roots.push(PathBuf::from(&local).join("Programs"));
    }
    // Portable / cross-machine: enumerate every fixed drive's common software
    // locations instead of hard-coding one computer's folder layout.
    for letter in 'C'..='Z' {
        let drive = PathBuf::from(format!("{letter}:\\"));
        if !drive.is_dir() {
            continue;
        }
        for sub in ["Program Files", "Program Files (x86)", "Software", "Apps", "Applications", "X\\Software", "Tools"] {
            let candidate = drive.join(sub);
            if candidate.is_dir() && !roots.contains(&candidate) {
                roots.push(candidate);
            }
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        let home = PathBuf::from(home);
        for sub in ["Software", "Apps", "scoop\\apps", "AppData\\Local\\Programs"] {
            let candidate = home.join(sub);
            if candidate.is_dir() && !roots.contains(&candidate) {
                roots.push(candidate);
            }
        }
    }
    roots
}

fn find_executables(spec: &LogoSpec, roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if spec.dir_keywords.iter().any(|keyword| name.contains(keyword)) {
                    dirs.push(path);
                }
            } else if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                if spec.exe_names.iter().any(|candidate| candidate.eq_ignore_ascii_case(name))
                    && accept(spec, &path)
                {
                    found.push(path);
                }
            }
        }
        dirs.sort();
        for dir in dirs {
            let mut visited_dirs = 0usize;
            walk_find(&dir, spec, 0, 5, &mut visited_dirs, 1500, &mut found);
            if found.len() >= 4 {
                break;
            }
        }
    }
    found
}

fn accept(spec: &LogoSpec, path: &Path) -> bool {
    let lowered = path.to_string_lossy().to_lowercase();
    !spec.exclude.iter().any(|fragment| lowered.contains(fragment))
}

fn walk_find(
    dir: &Path,
    spec: &LogoSpec,
    depth: usize,
    max_depth: usize,
    visited_dirs: &mut usize,
    max_dirs: usize,
    out: &mut Vec<PathBuf>,
) {
    if depth > max_depth || *visited_dirs > max_dirs || out.len() >= 4 {
        return;
    }
    *visited_dirs += 1;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
        } else if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
            if spec.exe_names.iter().any(|candidate| candidate.eq_ignore_ascii_case(name))
                && accept(spec, &path)
                && !out.contains(&path)
            {
                out.push(path);
            }
        }
    }
    subdirs.sort();
    for subdir in subdirs {
        walk_find(&subdir, spec, depth + 1, max_depth, visited_dirs, max_dirs, out);
    }
}

/// Reads a desktop `.lnk` and extracts every existing icon/target path stored
/// inside it (as UTF-16LE), e.g. `C:\...\ChatGPT.exe` or `D:\...\icon.ico`.
fn icon_paths_from_lnk(lnk: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = std::fs::read(lnk) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = Vec::new();
    // UTF-16 strings in a .lnk may start at an odd byte offset — scan both
    // alignments.
    for offset in [0usize, 1usize] {
        let slice = &bytes[offset..];
        let utf: Vec<u16> = slice
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        for suffix in [".exe", ".ico", ".png"] {
            let needle: Vec<u16> = suffix.encode_utf16().collect();
            let mut index = 0usize;
            while index + needle.len() <= utf.len() {
                if utf[index..index + needle.len()] == needle[..] {
                    // Walk back to a drive prefix (`X:`).
                    let mut start = index;
                    let mut found_start: Option<usize> = None;
                    while start > 0 {
                        let ch = utf[start];
                        if ch == ':' as u16 && start > 0 {
                            let prev = utf[start - 1];
                            if prev < 0x80 && (prev as u8 as char).is_ascii_alphabetic() {
                                found_start = Some(start - 1);
                                break;
                            }
                        }
                        if ch < 0x20 {
                            break;
                        }
                        start -= 1;
                    }
                    if let Some(start) = found_start {
                        let text: String =
                            String::from_utf16_lossy(&utf[start..index + needle.len()]);
                        let candidate = PathBuf::from(text);
                        if candidate.is_file() && !found.contains(&candidate) {
                            found.push(candidate);
                        }
                    }
                }
                index += 1;
            }
        }
    }
    found
}

/// Resolves the user's real desktop folder (works when the desktop is moved).
#[cfg(windows)]
fn desktop_dir() -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{SHGetKnownFolderPath, FOLDERID_Desktop};
    unsafe {
        let mut ptr: *mut u16 = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(&FOLDERID_Desktop, 0, std::ptr::null_mut(), &mut ptr);
        if hr != 0 || ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        CoTaskMemFree(ptr as *const std::ffi::c_void);
        let path = PathBuf::from(text);
        path.is_dir().then_some(path)
    }
}

#[cfg(not(windows))]
fn desktop_dir() -> Option<PathBuf> {
    None
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 0x3f) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 0x3f) as usize] as char } else { '=' });
    }
    out
}

/// Reads the best icon from an executable's resources and rebuilds a standard
/// `.ico` byte stream (ICONDIR + one ICONDIRENTRY + image data).
#[cfg(windows)]
pub fn extract_icon(exe: &Path) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{
        EnumResourceNamesW, FindResourceW, LoadLibraryExW, LoadResource, LockResource,
        SizeofResource,
    };

    const LOAD_LIBRARY_AS_DATAFILE: u32 = 0x0000_0002;
    const RT_ICON: *const u16 = 3usize as *const u16;
    const RT_GROUP_ICON: *const u16 = 14usize as *const u16;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn enum_group(
        _module: HMODULE,
        _type: *const u16,
        name: *const u16,
        lparam: isize,
    ) -> i32 {
        let collected = &mut *(lparam as *mut Option<*const u16>);
        if collected.is_none() {
            *collected = Some(name);
        }
        1
    }

    let exe_wide = wide(&exe.to_string_lossy());
    unsafe {
        let module = LoadLibraryExW(exe_wide.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_DATAFILE);
        if module.is_null() {
            return None;
        }
        let mut group_name: Option<*const u16> = None;
        EnumResourceNamesW(module, RT_GROUP_ICON, Some(enum_group), &mut group_name as *mut _ as isize);
        let Some(group_name) = group_name else {
            FreeLibrary(module);
            return None;
        };
        let group_res = FindResourceW(module, group_name, RT_GROUP_ICON);
        if group_res.is_null() {
            FreeLibrary(module);
            return None;
        }
        let group_size = SizeofResource(module, group_res) as usize;
        let group_ptr = LockResource(LoadResource(module, group_res));
        if group_ptr.is_null() || group_size < 6 {
            FreeLibrary(module);
            return None;
        }
        let group = std::slice::from_raw_parts(group_ptr as *const u8, group_size);
        let count = u16::from_le_bytes([group[4], group[5]]) as usize;
        let mut best: Option<(u32, u8, u8, u8, u16, u16, u16)> = None;
        for index in 0..count {
            let offset = 6 + index * 14;
            if offset + 14 > group.len() {
                break;
            }
            let width = group[offset];
            let height = group[offset + 1];
            let colors = group[offset + 2];
            let planes = u16::from_le_bytes([group[offset + 4], group[offset + 5]]);
            let bit_count = u16::from_le_bytes([group[offset + 6], group[offset + 7]]);
            let id = u16::from_le_bytes([group[offset + 12], group[offset + 13]]);
            let score = if width == 0 { 256u32 } else { width as u32 };
            if best.map(|entry| score > entry.0).unwrap_or(true) {
                best = Some((score, width, height, colors, planes, bit_count, id));
            }
        }
        let Some((_, width, height, colors, planes, bit_count, id)) = best else {
            FreeLibrary(module);
            return None;
        };
        let icon_res = FindResourceW(module, id as usize as *const u16, RT_ICON);
        if icon_res.is_null() {
            FreeLibrary(module);
            return None;
        }
        let icon_size = SizeofResource(module, icon_res) as usize;
        let icon_ptr = LockResource(LoadResource(module, icon_res));
        if icon_ptr.is_null() || icon_size == 0 {
            FreeLibrary(module);
            return None;
        }
        let pixels = std::slice::from_raw_parts(icon_ptr as *const u8, icon_size);
        let mut ico: Vec<u8> = Vec::with_capacity(22 + icon_size);
        ico.extend_from_slice(&0u16.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.push(width);
        ico.push(height);
        ico.push(colors);
        ico.push(0);
        ico.extend_from_slice(&planes.to_le_bytes());
        ico.extend_from_slice(&bit_count.to_le_bytes());
        ico.extend_from_slice(&(icon_size as u32).to_le_bytes());
        ico.extend_from_slice(&22u32.to_le_bytes());
        ico.extend_from_slice(pixels);
        FreeLibrary(module);
        Some(ico)
    }
}

#[cfg(not(windows))]
pub fn extract_icon(_exe: &Path) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::base64_encode;

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }
}
