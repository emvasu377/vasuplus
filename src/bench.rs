//! «Проверить систему»: меряем FPS на реплее и советуем режим HUD++.
//! PresentMon (Intel, MIT) считает кадры по событиям Windows, к игре не подключается.
use crate::engine::{self, R};
use std::os::windows::process::CommandExt;

pub const DELAY: u32 = 15;
pub const SECONDS: u32 = 60;

/// Local matched replays, grouped by HUD. Never distribute a PC's readings as pack defaults.
#[derive(Debug, Clone, Copy)]
pub struct HudSample {
    hud_crc: u32,
    scope: Option<(u32, u32)>,
    stock: (f64, f64),
    classic: (f64, f64),
    unified: (f64, f64),
}

impl HudSample {
    pub fn load(citadel: &str) -> Option<Self> {
        if citadel.is_empty() {
            return None;
        }
        let path = format!("{}/hud-fps.json", engine::data());
        let data: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        // Check the actual installation once at launch, never read the VPK every UI frame.
        let crc = |rel: &str| engine::fcrc(&format!("{citadel}/{rel}")).ok();
        if data["steam_crc"].as_u64()? != u64::from(crc("steam.inf")?)
            || data["video_crc"].as_u64()? != u64::from(crc("cfg/video.txt")?)
        {
            return None;
        }
        let s = Self::parse(&data)?;
        if let Some((slot, expected)) = s.scope {
            if crc(&format!("addons/pak{slot:02}_dir.vpk"))? != expected { return None; }
        }
        (s.hud_crc == crc("addons/pak01_dir.vpk")?).then_some(s)
    }

    fn parse(v: &serde_json::Value) -> Option<Self> {
        let pair = |name: &str| {
            let m = &v[name];
            let (avg, low) = (m["fps"].as_f64()?, m["low"].as_f64()?);
            (avg <= 5000.0 && low > 0.0 && low <= avg).then_some((avg, low))
        };
        let frames = v["stock"]["frames"].as_u64()?;
        if frames < 300 || v["classic"]["frames"].as_u64()? != frames
            || v["unified"]["frames"].as_u64()? != frames
        {
            return None;
        }
        Some(Self {
            hud_crc: v["hud_crc"].as_u64()?.try_into().ok()?,
            scope: match v.get("scope") {
                None => None,
                Some(s) => Some((s["slot"].as_u64()?.try_into().ok()?, s["crc"].as_u64()?.try_into().ok()?)),
            },
            stock: pair("stock")?,
            classic: pair("classic")?,
            unified: pair("unified")?,
        })
    }

    pub fn matches(&self, state: &serde_json::Value) -> bool {
        state["owned"]["1"]["crc"].as_u64() == Some(u64::from(self.hud_crc))
            && self.scope.is_none_or(|(slot, crc)| state["owned"][slot.to_string()]["crc"].as_u64() == Some(u64::from(crc)))
    }

    pub fn detail(&self) -> String {
        let en = crate::i18n::en();
        let (text, stock, combined, delta) = if en {
            let scope = if self.scope.is_some() { "\nAll three HUDs use the same AKella scope." } else { "" };
            (format!("CompLock estimate adjusted for the HUD on this PC.{scope}\n\nReplay FPS, average / 1% low"), "Stock HUD", "Unified HUD", "Unified vs. stock")
        } else {
            let scope = if self.scope.is_some() { "\nВсе три варианта проверены с одинаковым зумом AKella." } else { "" };
            (format!("Оценка CompLock с поправкой на HUD на этом ПК.{scope}\n\nЗамеры в повторе, средний FPS / 1% low"), "Штатный HUD", "Объединённый HUD", "Новый HUD к штатному")
        };
        let row = |label: &str, (a, l): (f64, f64)| format!("{label}   {a:.1} / {l:.1}");
        let avg = (self.unified.0 / self.stock.0 - 1.0) * 100.0;
        let low = (self.unified.1 / self.stock.1 - 1.0) * 100.0;
        format!("{text}\n{}\n{}\n{}\n\n{delta}   {avg:+.1}% / {low:+.1}%",
            row(stock, self.stock), row("HUD++", self.classic), row(combined, self.unified))
    }
}

pub fn hud_estimate(pack: &serde_json::Value, mut sel: engine::Sel, sample: Option<HudSample>)
    -> ((f64, f64), Option<HudSample>)
{
    if !engine::b(&sel, "customlock") || matches!(engine::st(&sel, "hud"), "" | "off") {
        return (engine::estimate(pack, &sel), None);
    }
    // Both measured variants already include damage numbers. Exclude both site bonuses.
    sel.insert("hud".into(), "off".into());
    let base = engine::estimate(pack, &sel);
    let Some(s) = sample else { return (base, None) };
    let adjust = |gain: f64, current: f64, stock: f64| (1.0 + gain) * (current / stock) - 1.0;
    ((adjust(base.0, s.unified.0, s.stock.0), adjust(base.1, s.unified.1, s.stock.1)), Some(s))
}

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
    use serde_json::json;

    fn fixture() -> serde_json::Value {
        json!({"hud_crc":123,
            "stock":{"fps":200,"low":100,"frames":3200},
            "classic":{"fps":215,"low":105,"frames":3200},
            "unified":{"fps":210,"low":90,"frames":3200}})
    }

    #[test]
    fn measured_hud_replaces_both_site_bonuses_once() {
        let p = json!({"base":[
            {"id":"gameinfo","avg":"+20%","low":"+10%"},
            {"id":"hud","avg":"+8%","low":"+9%","choice":[{"id":"cumulative","avg":"+2%","low":"+3%"}]}
        ]});
        let sample = HudSample::parse(&fixture()).unwrap();
        let mode = |hud: &str, merged: bool| -> engine::Sel {
            serde_json::from_value(json!({"customlock":merged,"hud":hud})).unwrap()
        };
        let cur = mode("cumulative", true);
        let ((a,l), active) = hud_estimate(&p, cur.clone(), Some(sample));
        assert!(active.is_some());
        assert!((a - 0.26).abs() < 1e-9 && (l + 0.01).abs() < 1e-9);
        let fallback = hud_estimate(&p, cur, None);
        assert!(fallback.1.is_none());
        assert_eq!(fallback.0, engine::estimate(&p, &mode("off", false)));
        for sel in [mode("off", false), mode("off", true), mode("cumulative", false)] {
            let (value, used) = hud_estimate(&p, sel.clone(), Some(sample));
            assert!(used.is_none());
            assert_eq!(value, engine::estimate(&p, &sel));
        }
    }

    #[test]
    fn rejects_different_hud_incomplete_and_unmatched_runs() {
        let mut j = fixture();
        let sample = HudSample::parse(&j).unwrap();
        assert!(sample.matches(&json!({"owned":{"1":{"crc":123}}})));
        assert!(!sample.matches(&json!({"owned":{"1":{"crc":124}}})));
        assert!(!sample.matches(&json!({})));
        j["scope"] = json!({"slot":58,"crc":789});
        let paired = HudSample::parse(&j).unwrap();
        assert!(paired.matches(&json!({"owned":{"1":{"crc":123},"58":{"crc":789}}})));
        assert!(!paired.matches(&json!({"owned":{"1":{"crc":123},"58":{"crc":790}}})));
        assert!(!paired.matches(&json!({"owned":{"1":{"crc":123}}})));
        j["scope"] = json!({"slot":58});
        assert!(HudSample::parse(&j).is_none());
        j = fixture();
        for invalid in [json!(0),json!(-100),json!("90"),json!(211),json!(null)] {
            j["unified"]["low"] = invalid;
            assert!(HudSample::parse(&j).is_none());
        }
        j = fixture();
        j["classic"]["frames"] = json!(3199);
        assert!(HudSample::parse(&j).is_none());
    }

    #[test]
    #[ignore = "Needs MYLOCK_DATA with a matched replay measurement and a local game"]
    fn local_hud_replay() {
        let dir = std::env::var("MYLOCK_DATA").expect("Provide a test profile");
        engine::init_paths();
        let read = |name: &str| -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(format!("{dir}/{name}")).unwrap()).unwrap()
        };
        let state = read("mylock.json");
        let citadel = format!("{}/game/citadel", state["game"].as_str().unwrap());
        let measured = HudSample::load(&citadel).expect("Replay must match the installed HUD and video settings");
        assert!(measured.matches(&state));
        let mut sel = state["applied"].as_object().unwrap().clone();
        engine::derive(&mut sel);
        let ((a, l), used) = hud_estimate(&read("pack-data.json"), sel, Some(measured));
        println!("{}\n{:+.1}% avg / {:+.1}% low", used.unwrap().detail(), a*100.0, l*100.0);
    }
    #[test]
    fn fps() {
        let csv = format!("Application,msBetweenPresents\n{}{}", "d,5.0\n".repeat(990), "d,20.0\n".repeat(10));
        let (avg, low) = stats(&csv).unwrap();
        assert!((avg - 194.17).abs() < 0.1 && (low - 50.0).abs() < 0.1, "{avg} {low}");
        assert_eq!(stats("Application,msBetweenPresents\nd,5\n"), None);
        assert_eq!((advise(199.0).0, advise(200.0).0, advise(300.0).0), ("max", "std", "min"));
    }
}
