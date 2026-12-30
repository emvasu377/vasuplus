//! Немного WinAPI без лишних зависимостей: время, место на диске, открыть папку или ссылку, звук через MCI.
#![allow(non_snake_case)]
use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::{
    Foundation::{ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    System::{Diagnostics::ToolHelp::*, Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE}},
};

fn is_game(name: &[u16]) -> bool {
    ["deadlock.exe", "project8.exe"].iter().any(|exe| {
        name.get(exe.len()) == Some(&0) && name.iter().zip(exe.bytes()).all(|(&c, b)| {
            c < 128 && (c as u8).eq_ignore_ascii_case(&b)
        })
    })
}

pub fn game_pid() -> std::io::Result<Option<u32>> {
    // The snapshot is only needed to find the process. Always close it before waiting.
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if raw == INVALID_HANDLE_VALUE { return Err(std::io::Error::last_os_error()); }
        let snapshot = OwnedHandle::from_raw_handle(raw);
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snapshot.as_raw_handle(), &mut e);
        while ok != 0 {
            if is_game(&e.szExeFile) { return Ok(Some(e.th32ProcessID)); }
            ok = Process32NextW(snapshot.as_raw_handle(), &mut e);
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) { Ok(None) } else { Err(error) }
    }
}

pub fn wait_for_game_exit(pid: u32) -> bool {
    // Synchronization only. No access to game memory or process control.
    unsafe {
        let raw = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if raw.is_null() { return false; }
        let process = OwnedHandle::from_raw_handle(raw);
        // A PID can be reused between the snapshot and OpenProcess.
        if game_pid().ok().flatten() != Some(pid) { return false; }
        WaitForSingleObject(process.as_raw_handle(), INFINITE) == WAIT_OBJECT_0
    }
}

#[test]
fn game_process_names() {
    for name in ["DeadLock.exe", "PROJECT8.EXE"] { assert!(is_game(&w(name))); }
    for name in ["", "deadlock", "notdeadlock.exe", "project8.exe.old", "deadlock.exe2"] {
        assert!(!is_game(&w(name)));
    }
    assert!(game_pid().is_ok());
}

#[repr(C)]
#[derive(Default)]
struct SystemTime { y: u16, mo: u16, dow: u16, d: u16, h: u16, mi: u16, s: u16, ms: u16 }

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(t: *mut SystemTime);
    fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(h: *mut c_void, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
}
#[link(name = "winmm")]
extern "system" {
    fn mciSendStringW(cmd: *const u16, ret: *mut u16, len: u32, cb: *mut c_void) -> u32;
}

pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// "20261207-153000"
pub fn stamp() -> String {
    let mut t = SystemTime::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.y, t.mo, t.d, t.h, t.mi, t.s)
}

pub fn free_space(dir: &str) -> Option<u64> {
    let (mut a, mut t, mut f) = (0u64, 0u64, 0u64);
    (unsafe { GetDiskFreeSpaceExW(w(dir).as_ptr(), &mut a, &mut t, &mut f) } != 0).then_some(a)
}

/// Открыть папку, файл или ссылку программой по умолчанию.
pub fn open(target: &str) {
    unsafe { ShellExecuteW(std::ptr::null_mut(), w("open").as_ptr(), w(target).as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
}

pub fn mci(cmd: &str) -> u32 {
    unsafe { mciSendStringW(w(cmd).as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
}
