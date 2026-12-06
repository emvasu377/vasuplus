//! Немного WinAPI без лишних зависимостей: время, место на диске, открыть папку или ссылку, звук через MCI.
#![allow(non_snake_case)]
use std::ffi::c_void;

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
