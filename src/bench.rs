//! «Проверить систему»: меряем FPS на реплее и советуем режим HUD++.
//! PresentMon (Intel, MIT) считает кадры по событиям Windows, к игре не подключается.
use crate::engine::{self, R};
use std::os::windows::process::CommandExt;

pub const DELAY: u32 = 15;
pub const SECONDS: u32 = 60;

/// (средний FPS, 1% низкий) по CSV PresentMon; None, если кадров слишком мало для вывода.
pub fn stats(csv: &str) -> Option<(f64, f64)> {
    let mut lines = csv.lines();
    let col = lines.next()?.split(',').position(|h| h.trim().eq_ignore_ascii_case("msBetweenPresents"))?;
    let mut ms: Vec<f64> = lines.filter_map(|l| l.split(',').nth(col)?.trim().parse().ok()).filter(|v| *v > 0.0).collect();
    if ms.len() < 300 {
        return None;
    }
    ms.sort_by(|a, b| b.total_cmp(a));
    let fps = |s: &[f64]| 1000.0 * s.len() as f64 / s.iter().sum::<f64>();
    Some((fps(&ms), fps(&ms[..ms.len() / 100])))
}

/// Какой «Общий режим» советовать: чем меньше FPS, тем сильнее урезаем.
pub fn advise(avg: f64) -> (&'static str, &'static str) {
    match avg {
        a if a < 200.0 => ("max", "Максимум"),
        a if a < 300.0 => ("std", "Стандарт"),
        _ => ("min", "Минимум"),
    }
}

/// Ждёт DELAY секунд, пишет кадры SECONDS секунд. Windows спрашивает права: без них события кадров не читаются.
pub fn run() -> R<(f64, f64)> {
    let q = |s: String| s.replace('/', "\\").replace('\'', "''");
    let (exe, csv) = (format!("{}/presentmon.exe", engine::lib()), format!("{}/bench.csv", engine::data()));
    let _ = std::fs::remove_file(&csv);
    let ps = format!(
        "Start-Process -FilePath '{}' -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '--process_name deadlock.exe --process_name project8.exe --delay {DELAY} --timed {SECONDS} --terminate_after_timed --stop_existing_session --session_name VASUplus --no_console_stats --v1_metrics --output_file \"{}\"'",
        q(exe),
        q(csv.clone())
    );
    std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ps]).creation_flags(0x08000000).status().map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(&csv).map_err(|_| "замер не записался: нужно разрешить запрос Windows".to_string())?;
    stats(&text).ok_or_else(|| "почти не увидел кадров: во время замера игра с реплеем должна быть открыта на экране".to_string())
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn fps() {
        let csv = format!("Application,msBetweenPresents\n{}{}", "d,5.0\n".repeat(990), "d,20.0\n".repeat(10));
        let (avg, low) = stats(&csv).unwrap();
        assert!((avg - 194.17).abs() < 0.1 && (low - 50.0).abs() < 0.1, "{avg} {low}");
        assert_eq!(stats("Application,msBetweenPresents\nd,5\n"), None);
        assert_eq!((advise(199.0).0, advise(200.0).0, advise(300.0).0), ("max", "std", "min"));
    }
}
