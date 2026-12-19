//! Окно VASU+: шапка, боковая панель, вкладки и кнопка «Применить».
use crate::engine::{self, Engine, Sel};
use crate::ui::*;
use crate::{audio, catalog, db, win};
use egui::{Align, Color32, CornerRadius, Layout, Margin, Sense, TextureHandle, Ui, Vec2, ViewportCommand};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

const RESET_HINT: &str = "Всё, что поставило приложение, уберётся из игры, gameinfo.gi вернётся к состоянию до приложения.\nВсе пункты и все моды выключатся. Чужие файлы в addons не трогаются.\nИгра должна быть закрыта.";
const SW_HINT:&str = "Включено: после «Применить» этот пункт запишется в игру.\nВыключено: пункт не ставится, в игре остаётся как без VASU+.";
const EMVASU_ASK: &str = "Поставить конфиг EMVASU? Все ваши пункты, моды и настройки графики заменятся на настройки автора. Прежний gameinfo.gi сохранится рядом.";
pub const TABS:&[(&str, &str)] = &[("Оптимизация", "▦"), ("EMVASU mods", "♥"), ("Мои моды", "★"), ("Моды", "⌕"), ("Графика", "◐"), ("Урон", "✦"), ("Конфиги", "⚙")];

pub enum Msg {
    Log(String),
    Prog(String, f32),
    Done(Result<Value, String>),
    Ui(Box<dyn FnOnce(&mut Main) + Send>),
}

pub struct Tex {
    pub side_logo: Option<TextureHandle>,
    pub wordmark: Option<TextureHandle>,
}

/// Логотип без квадрата: малиновые линии сразу на цвете фона.
fn blended(ctx: &egui::Context, size: u32, bg: Color32, strength: f32) -> Option<TextureHandle> {
    let im = image::open(format!("{}/logo.png", engine::lib())).ok()?.to_rgb8();
    let im = image::imageops::resize(&im, size, size, image::imageops::FilterType::Lanczos3);
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    // логотип нарисован на чёрном: чёрное становится фоном окна, розовый остаётся своим (без перекраски)
    for p in im.pixels() {
        let a = p[0].max(p[1]).max(p[2]) as f32 / 255.0 * strength;
        let mix = |c: u8, b: u8| (b as f32 * (1.0 - a) + c as f32 * strength).min(255.0) as u8;
        px.extend([mix(p[0], bg.r()), mix(p[1], bg.g()), mix(p[2], bg.b()), 255]);
    }
    Some(ctx.load_texture(format!("logo{size}"), egui::ColorImage::from_rgba_unmultiplied([size as usize, size as usize], &px), egui::TextureOptions::LINEAR))
}

fn wordmark(ctx: &egui::Context) -> Option<TextureHandle> {
    let im = image::open(format!("{}/wordmark.png", engine::lib())).ok()?.to_rgba8();
    let h = 46u32;
    let w = im.width() * h / im.height().max(1);
    let im = image::imageops::resize(&im, w, h, image::imageops::FilterType::Lanczos3);
    let mut px = Vec::new();
    for p in im.pixels() {
        let a = p[0] as f32 / 255.0;
        let mix = |c: u8, b: u8| (b as f32 + (c as f32 - b as f32) * a) as u8;
        px.extend([mix(ACC.r(), SIDE.r()), mix(ACC.g(), SIDE.g()), mix(ACC.b(), SIDE.b()), 255]);
    }
    Some(ctx.load_texture("wordmark", egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px), egui::TextureOptions::LINEAR))
}

pub struct Main {
    pub eng: Engine,
    pub sel: Sel,
    pub tab: usize,
    pub busy: bool,
    pub status: String,
    pub prog: f32,
    pub tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub running: Arc<AtomicBool>,
    pub tex: Tex,
    pub bufs: HashMap<String, String>,
    pub db: db::Db,
    pub mods_ver: u64,
    pub conf: HashMap<String, Vec<(String, usize, bool)>>,
    pub conf_ver: u64,
    pub ctx: egui::Context,
    asked: bool,
    /// открытое окно мода: own:vin, item:<id>, grp:<группа>
    pub detail: Option<String>,
    /// окно 3D-просмотра мода
    pub view3d: Option<crate::view3d::View>,
    /// (версия, ссылка на exe, размер), если на GitHub вышла новее
    update: Option<(String, String, u64)>,
    /// идёт установка заново после обновления игры: в конце сообщить об этом
    repairing: bool,
    /// идёт замер FPS
    pub benching: bool,
    /// каталог готовых конфигов: {presets, community} или причина, почему не загрузился
    pub cfg_cat: Option<Result<Value, String>>,
    pub cfg_loading: bool,
    /// gameinfo.gi готовых конфигов, прошедших проверку: ключ gh:<id> или gb:<id>
    pub cfg_texts: HashMap<String, String>,
    /// открытая страница сборки с GitHub (ключ из cfg_texts)
    pub cfg_open: Option<String>,
    cfg_seen: bool,
}

impl Main {
    pub fn new(ctx: &egui::Context) -> Main {
        let mut eng = Engine::new();
        // включённый мод с выключенными частями ничего не ставит в игру (баг переключения вариантов Better Glow): включаем части обратно
        for o in eng.items_mut() {
            let has = |o: &Value, k: &str| o["counts"][k].as_i64().unwrap_or(0) > 0;
            if crate::mods::enabled(o) && crate::mods::PARTS.iter().all(|(k, _)| !has(o, k) || !o["parts"][*k].as_bool().unwrap_or(true)) {
                for (k, _) in crate::mods::PARTS {
                    if has(o, k) {
                        o["parts"][*k] = true.into();
                    }
                }
            }
        }
        let mut sel = engine::default_sel();
        // новая установка: моды (Виндикта, тема, голос, HUD, полоска HP) не отмечены, их включают вручную
        if eng.state.get("sel").is_none() && eng.state.get("applied").is_none() {
            let off = engine::off_sel();
            for (k, v) in sel.iter_mut() {
                if k.starts_with("hud") || ["vin", "theme", "voice", "hpbar"].contains(&k.as_str()) {
                    *v = off[k.as_str()].clone();
                }
            }
            engine::derive(&mut sel);
        }
        let mut saved = eng.state.get("sel").and_then(Value::as_object).cloned().unwrap_or_default();
        let uiver = eng.state.get("uiver").and_then(Value::as_i64);
        if uiver != Some(3) {
            if uiver != Some(2) {
                saved.remove("voice.lead");
            }
            for k in ["opt.lowdetailmap", "gfx.shaderquality", "gfx.r_texture_stream_mip_bias"] {
                saved.remove(k);
            }
            eng.state["uiver"] = 3.into();
        }
        let same = |a: &Value, b: &Value| match (a, b) {
            (Value::Bool(_), Value::Bool(_)) | (Value::String(_), Value::String(_)) => true,
            (Value::Number(x), Value::Number(y)) => x.is_f64() == y.is_f64(),
            _ => false,
        };
        for (k, v) in saved {
            if sel.get(&k).is_some_and(|d| same(d, &v)) || (k.starts_with("col.") && v.is_string()) {
                sel.insert(k, v);
            }
        }
        voice_all_on(&mut sel);
        for id in engine::skipped() {
            match id.as_str() {
                "vin" => { sel.insert("vin".into(), "off".into()); }
                "voice" => { sel.insert("voice".into(), false.into()); }
                h => {
                    for (k, ..) in engine::HERO_MODS.iter().filter(|x| x.0.split('.').nth(1) == Some(h)) {
                        sel.insert(k.to_string(), false.into());
                    }
                }
            }
        }
        let (tx, rx) = channel();
        let running = Arc::new(AtomicBool::new(false));
        {
            let running = running.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || loop {
                let r = engine::game_running();
                if running.swap(r, Ordering::Relaxed) != r {
                    ctx.request_repaint();
                }
                std::thread::sleep(std::time::Duration::from_secs(5));
            });
        }
        // gameinfo.gi изменился или игру закрыли: проверить, не слетело ли поставленное
        {
            let (tx, ctx, running, gi) = (tx.clone(), ctx.clone(), running.clone(), eng.gi.clone());
            let game_pak = format!("{}/pak01_dir.vpk", eng.citadel);
            std::thread::spawn(move || {
                let mut last = None;
                loop {
                    let mtime = |p: &str| std::fs::metadata(p).and_then(|m| m.modified()).ok();
                    let now = Some((mtime(&gi), mtime(&game_pak), running.load(Ordering::Relaxed)));
                    if now != last {
                        last = now;
                        Main::post(&tx, &ctx, Main::repair);
                    }
                    std::thread::sleep(std::time::Duration::from_secs(10));
                }
            });
        }
        let tex = Tex { side_logo: blended(ctx, 176, SIDE, 1.0), wordmark: wordmark(ctx) };
        let mut m = Main { eng, sel, tab: 0, busy: false, status: String::new(), prog: 0.0, tx, rx, running, tex, bufs: HashMap::new(),
            db: db::Db::default(), mods_ver: 0, conf: HashMap::new(), conf_ver: u64::MAX, ctx: ctx.clone(), asked: false, detail: None, view3d: None, update: None, repairing: false, benching: false, cfg_cat: None, cfg_loading: false, cfg_texts: HashMap::new(), cfg_open: None, cfg_seen: false };
        {
            let (tx, ctx) = (m.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                if let Some(u) = engine::newer_release() {
                    Main::post(&tx, &ctx, move |m| m.update = Some(u));
                }
            });
        }
        if let Ok(t) = std::env::var("MYLOCK_TAB") {
            m.tab = TABS.iter().position(|x| x.0 == t).unwrap_or(0);
        }
        let mode = m.hud_detect();
        m.sel.insert("hud.mode".into(), mode.into());
        // оба были включены ещё до этого правила: остаётся яркое освещение
        if m.exclude("opt.brighterlighting") {
            m.save_sel();
        }
        // моды из addons (в том числе от Deadlock Mod Manager) сами появляются в «Моих модах»
        db::sync_addons(&mut m, false, true);
        // после обновления один раз показываем, что нового; закрывается кнопкой или Esc
        let ver = env!("CARGO_PKG_VERSION");
        if m.eng.state["seen_ver"].as_str() != Some(ver) {
            let (ru, en) = NEWS;
            *DLG.lock().unwrap() = Some((format!("{} {ver}", if crate::i18n::en() { "What's new in" } else { "Что нового в" }), (if crate::i18n::en() { en } else { ru }).into(), None));
            m.eng.state["seen_ver"] = ver.into();
            m.eng.save();
        }
        m
    }

    pub fn log(&self, s: impl Into<String>) {
        let _ = self.tx.send(Msg::Log(s.into()));
        self.ctx.request_repaint();
    }

    /// Выполнить f в окне (из любого потока).
    fn update_app(&mut self, url: String, size: u64) {
        self.busy = true;
        self.status = "Скачиваю обновление…".to_string();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let mut last = 0;
            let r = engine::self_update(&url, size, &mut |done, total| {
                let pc = done * 100 / total.max(1);
                if pc != last {
                    last = pc;
                    Main::post(&tx, &ctx, move |m| m.prog = pc as f32 / 100.0);
                }
            });
            match r {
                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => Main::post(&tx, &ctx, move |m| {
                    m.busy = false;
                    m.prog = 0.0;
                    m.status = format!("не удалось обновить: {e}");
                }),
            }
        });
    }

    pub fn post(tx: &Sender<Msg>, ctx: &egui::Context, f: impl FnOnce(&mut Main) + Send + 'static) {
        let _ = tx.send(Msg::Ui(Box::new(f)));
        ctx.request_repaint();
    }

    // ---- выбор ----
    pub fn b(&self, k: &str) -> bool {
        if k == "mod.hitflash" {
            return self.eng.items().iter().any(|e| crate::mods::s(e, "name") == "VASU+ Hit Flash" && crate::mods::enabled(e));
        }
        engine::bd(&self.sel, k, k.starts_with("tab."))
    }
    pub fn s(&self, k: &str) -> String {
        engine::st(&self.sel, k).to_string()
    }
    pub fn f(&self, k: &str) -> f64 {
        engine::f(&self.sel, k)
    }
    pub fn set(&mut self, k: &str, v: impl Into<Value>) {
        self.sel.insert(k.into(), v.into());
        if k == "voice" {
            voice_all_on(&mut self.sel);
        }
        self.exclude(k);
        self.changed(k);
    }

    /// Выключает пункт, несовместимый с только что включённым, и говорит об этом окном.
    fn exclude(&mut self, key: &str) -> bool {
        let Some(off) = engine::exclude(&mut self.sel, key) else { return false };
        msg_info(if off == "fps.light" {
            "«Урезать освещение и постобработку» идёт поверх «Яркого освещения» и убирает его эффект, вместе они не работают. Тумблер «Урезать освещение и постобработку» выключен. Нажмите «Применить»."
        } else {
            "«Урезать освещение и постобработку» идёт поверх «Яркого освещения» и убирает его эффект, вместе они не работают. Тумблер «Яркое освещение» выключен. Нажмите «Применить»."
        });
        true
    }

    fn hud_detect(&self) -> String {
        if self.s("hud") == "off" {
            return "off".into();
        }
        for m in catalog::HUD_MODES {
            let (on, bar, hud) = catalog::hud_mode(m).unwrap();
            if catalog::HUD_FEATS.iter().all(|(k, ..)| self.b(&format!("hud.{k}")) == on.contains(k)) && self.s("hud.barstyle") == bar && self.s("hud") == hud {
                return m.to_string();
            }
        }
        "custom".into()
    }

    pub fn changed(&mut self, key: &str) {
        if key == "hud.mode" {
            let m = self.s("hud.mode");
            if m == "off" {
                self.sel.insert("hud".into(), "off".into());
            } else if let Some((on, bar, hud)) = catalog::hud_mode(&m) {
                for (k, ..) in catalog::HUD_FEATS {
                    self.sel.insert(format!("hud.{k}"), on.contains(k).into());
                }
                self.sel.insert("hud.barstyle".into(), bar.into());
                self.sel.insert("hud".into(), hud.into());
            }
        } else if key == "hud" || key.starts_with("hud.") {
            if key.starts_with("hud.") && self.s("hud") == "off" {
                self.sel.insert("hud".into(), "cumulative".into());
            }
            let d = self.hud_detect();
            self.sel.insert("hud.mode".into(), d.into());
        }
        if key == "gfx.preset" {
            let n = self.s("gfx.preset");
            if engine::PRESETS.iter().any(|p| p.0 == n) {
                for (k, v) in engine::preset_values(&n) {
                    self.sel.insert(format!("gfx.{k}"), v.into());
                }
            }
        } else if key.starts_with("gfx.") && key != "gfx.scale" {
            self.sel.insert("gfx.preset".into(), "Свои".into());
        }
        engine::derive(&mut self.sel);
    }

    pub fn cur_sel(&self) -> Sel {
        let mut s = self.sel.clone();
        let fov = (self.f("fov") * 100.0).round() / 100.0;
        s.insert("fov".into(), json!(fov));
        engine::derive(&mut s);
        s
    }

    pub fn custom_sig(&self) -> Value {
        json!([crate::mods::Store::signature(self.eng.items()), self.eng.autofix()])
    }

    pub fn mods_changed(&mut self) {
        self.mods_ver += 1;
        self.eng.save();
    }

    fn pending(&self) -> (String, Color32) {
        if self.eng.game.is_none() {
            return ("папка игры не найдена".into(), BAD);
        }
        let Some(applied) = self.eng.state.get("applied") else { return ("приложением ещё ничего не применялось".into(), WARN) };
        if applied != &Value::Object(self.cur_sel()) || self.custom_sig() != self.eng.state.get("applied_custom").cloned().unwrap_or(Value::Null) {
            return ("есть неприменённые изменения".into(), WARN);
        }
        ("Готово, можно запускать Deadlock".into(), GOOD)
    }

    /// «Сбросить»: убрать из игры всё поставленное приложением, выключить все пункты и моды.
    fn reset_all(&mut self) {
        let tx = self.tx.clone();
        let log = move |s: String| {
            let _ = tx.send(Msg::Log(s));
        };
        if let Err(e) = self.eng.remove_all(&log) {
            msg_err(&e);
            return;
        }
        for o in self.eng.items_mut() {
            o["enabled"] = false.into();
        }
        self.sel = engine::off_sel();
        self.bufs.clear();
        // в игре уже ничего нет: считаем выключенное состояние применённым
        self.eng.state["applied"] = Value::Object(self.cur_sel());
        self.eng.state["applied_custom"] = self.custom_sig();
        self.save_sel();
        self.log("сброс: всё выключено и убрано из игры");
    }

    // ---- общие части вкладок ----
    pub fn game_on(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }
    /// «Конфиги»: поставить чужой gameinfo.gi (ваш прежний остаётся рядом), сказать, что выключено, и открыть нужную вкладку.
    pub fn cfg_install(&mut self) {
        if self.busy || self.game_on() {
            msg_err("Deadlock запущен. Закройте игру и повторите.");
            return;
        }
        if self.eng.game.is_none() {
            msg_err("Папка Deadlock не найдена. Нажмите на надпись под логотипом, чтобы указать её.");
            return;
        }
        let Some(p) = rfd::FileDialog::new().set_title(tr("Конфиг: файл VASU+ или gameinfo.gi другого игрока")).add_filter(tr("Конфиг"), &["vasucfg", "gi", "txt"]).add_filter(tr("Все файлы"), &["*"]).pick_file() else { return };
        let text = match std::fs::read(&p) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => return msg_err(&e.to_string()),
        };
        let is_gi = p.file_name().is_some_and(|f| f.eq_ignore_ascii_case("gameinfo.gi"));
        let name = if is_gi { p.parent().and_then(|d| d.file_name()) } else { p.file_stem() }.map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "конфиг".into());
        self.cfg_from_text(&text, &name);
    }

    pub fn emvasu_cfg(&mut self) {
        if self.busy || self.game_on() {
            return msg_err("Deadlock запущен. Закройте игру и повторите.");
        }
        if self.eng.game.is_none() {
            return msg_err("Папка Deadlock не найдена. Нажмите на надпись под логотипом, чтобы указать её.");
        }
        let read = |f: &str| std::fs::read_to_string(format!("{}/{f}", engine::lib())).map_err(|e| e.to_string());
        let (text, sel) = match (read("emvasu_cfg.gi"), read("emvasu_sel.json").and_then(|s| serde_json::from_str::<engine::Sel>(&s).map_err(|e| e.to_string()))) {
            (Ok(text), Ok(sel)) => (text, sel),
            (Err(e), _) | (_, Err(e)) => return msg_err(&e),
        };
        let yes = rfd::MessageDialog::new().set_title("VASU+").set_description(tr(EMVASU_ASK)).set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes;
        if !yes {
            return;
        }
        self.cfg_from_text(&text, "EMVASU cfg");
        // gameinfo.gi не встал (причину уже показали): пункты не трогаем
        if self.eng.cfg_name().as_deref() != Some("EMVASU cfg") {
            return;
        }
        // все пункты, моды и настройки графики как у автора, и сразу в игру
        self.sel.extend(sel);
        self.bufs.clear();
        self.save_sel();
        self.apply();
    }

    /// Файл VASU+ несёт и gameinfo.gi, и список модов автора; обычный gameinfo.gi идёт как есть.
    fn cfg_from_text(&mut self, text: &str, name: &str) {
        match serde_json::from_str::<Value>(text).ok().filter(|v| v.get("vasu_cfg").is_some()) {
            Some(v) => self.cfg_apply(v["gameinfo"].as_str().unwrap_or_default(), v["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(name), v["mods"].clone(), false, v["author"].as_str().unwrap_or_default()),
            None => self.cfg_apply(text, name, json!([]), false, ""),
        }
    }

    /// «Сохранить мой конфиг»: gameinfo.gi, который сейчас в игре, и список скачанных модов с GameBanana.
    pub fn cfg_export(&mut self) {
        if self.nick().is_empty() {
            return msg_info("Сначала впишите свой ник в поле «Ваш профиль» вверху вкладки «Конфиги»: он подпишет конфиг, когда его будут ставить другие.");
        }
        let Some(p) = rfd::FileDialog::new().set_title(tr("Сохранить мой конфиг")).set_file_name("moy-konfig.vasucfg").add_filter(tr("Конфиг"), &["vasucfg"]).save_file() else { return };
        self.cfg_write(&p);
    }

    /// «Архив для ручной установки»: то, что стоит в игре сейчас, одним zip.
    pub fn cfg_export_archive(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(tr("Сохранить архив для ручной установки")).set_file_name("moy-konfig.zip").add_filter(tr("Архив"), &["zip"]).save_file() else { return };
        match self.eng.export_archive(&p) {
            Ok(n) => msg_info(&format!("Архив сохранён, файлов модов в нём: {n}. Как поставить вручную, написано внутри, в файле README.txt.")),
            Err(e) => msg_err(&format!("Не удалось собрать архив: {e}")),
        }
    }

    /// Описание конфига для страницы GameBanana: что изменено в gameinfo.gi и какие файлы затронуты. ru: язык; max: сколько параметров перечислить.
    fn cfg_describe(&self, ru: bool, max: usize) -> String {
        let l = |r: &str, e: &str| if ru { r.to_string() } else { e.to_string() };
        let mut s = format!("{}\n\n", if ru { format!("Конфиг {} для Deadlock, собран в VASU+.", self.nick()) } else { format!("Deadlock config by {}, made with VASU+.", self.nick()) });
        match self.eng.cfg_changes() {
            Some((ch, add)) => {
                s += &format!("{}\n", if ru { format!("gameinfo.gi: изменено значений {}, добавлено параметров {}.", ch.len(), add.len()) } else { format!("gameinfo.gi: {} values changed, {} parameters added.", ch.len(), add.len()) });
                let all: Vec<String> = ch.iter().map(|(k, o, n)| format!("• {k}: {o} → {n}")).chain(add.iter().map(|(k, v)| format!("• {k} = {v} ({})", l("новый", "new")))).collect();
                s += &all.iter().take(max).cloned().collect::<Vec<_>>().join("\n");
                if all.len() > max {
                    s += &if ru { format!("\n… и ещё {}", all.len() - max) } else { format!("\n… and {} more", all.len() - max) };
                }
                s += "\n";
            }
            None => s += &format!("{}\n", l("gameinfo.gi: чистой копии файла игры для сравнения нет, список изменений не составлен.", "gameinfo.gi: no clean copy of the game file to compare with, so no change list.")),
        }
        s += &format!("\n{}\n• citadel/gameinfo.gi\n", l("Какие файлы менялись:", "Files changed:"));
        let mut n = 0;
        for e in self.eng.items().iter().filter(|e| crate::mods::enabled(e) && crate::mods::slot(e) > 0) {
            let t = crate::mods::s(e, "title");
            let t = if t.is_empty() { crate::mods::s(e, "name") } else { t };
            let link = crate::mods::s(e, "gb").split_once('/').map(|(k, r)| format!(" https://gamebanana.com/{}s/{r}", k.to_lowercase())).unwrap_or_default();
            s += &format!("• citadel/addons/pak{:02}_dir.vpk: {t}{link}\n", crate::mods::slot(e));
            n += 1;
        }
        if n == 0 {
            s += &format!("{}\n", l("Файлов модов нет: только gameinfo.gi.", "No mod files, only gameinfo.gi."));
        }
        s + &format!("\n{}", l("В конфиге нет читов и ускорения игры.", "The config has no cheats or game speed changes."))
    }

    /// «Опубликовать»: одним нажатием собирает zip (gameinfo.gi для Mod Manager, .vasucfg со списком модов и описание) на рабочем столе,
    /// показывает его в проводнике, кладёт описание в буфер и открывает страницу загрузки GameBanana. Не вошли в аккаунт: сайт сам попросит войти.
    /// Выкладывает человек сам под своей учётной записью: приложение ничего не отправляет.
    pub fn cfg_publish(&mut self) {
        use std::io::Write;
        if self.nick().is_empty() {
            return msg_info("Сначала впишите свой ник в поле «Ваш профиль» вверху вкладки «Конфиги»: он подпишет конфиг, когда его будут ставить другие.");
        }
        let (doc, n) = match self.cfg_doc("VASU+ config") {
            Ok(d) => d,
            Err(e) => return msg_err(&e),
        };
        let gi = std::fs::read(&self.eng.gi).unwrap_or_default();
        let (en, ru) = (self.cfg_describe(false, 200), self.cfg_describe(!crate::i18n::en(), 18));
        let desk = std::env::var("USERPROFILE").map(|u| std::path::PathBuf::from(u).join("Desktop")).unwrap_or_default();
        let nick: String = self.nick().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect();
        let zip = desk.join(format!("{nick} - VASU+ config.zip"));
        let r = (|| -> Result<(), String> {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&zip).map_err(|e| e.to_string())?);
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (name, data) in [("gameinfo.gi", gi.as_slice()), ("moy-konfig.vasucfg", doc.as_bytes()), ("description.txt", en.as_bytes())] {
                w.start_file(name, o).map_err(|e| e.to_string())?;
                w.write_all(data).map_err(|e| e.to_string())?;
            }
            w.finish().map_err(|e| e.to_string())?;
            Ok(())
        })();
        if let Err(e) = r {
            return msg_err(&format!("Не удалось собрать архив на рабочем столе: {e}"));
        }
        self.ctx.copy_text(en);
        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", zip.display())).spawn();
        crate::win::open("https://gamebanana.com/mods/add");
        msg_info(&format!("{ru}\n\nАрхив «{nick} - VASU+ config.zip» (модов в списке: {n}) лежит на рабочем столе. Описание на английском уже в буфере обмена: вставьте его в описание мода. Открылась страница загрузки GameBanana: если вы не вошли в аккаунт, сайт сам попросит войти. Игра Deadlock, название, перетащите архив и опубликуйте. Приложение само ничего не отправляет."));
    }
    /// Текст файла .vasucfg: gameinfo.gi, который сейчас в игре, и включённые моды с GameBanana. (текст, число модов)
    /// Ник из локального профиля: подписывает ваши конфиги.
    pub fn nick(&self) -> String {
        self.eng.state.get("nick").and_then(Value::as_str).unwrap_or_default().trim().to_string()
    }

    fn cfg_doc(&self, name: &str) -> Result<(String, usize), String> {
        let gi = std::fs::read_to_string(&self.eng.gi).map_err(|e| e.to_string())?;
        let mut mods: Vec<Value> = Vec::new();
        for e in self.eng.items().iter().filter(|e| crate::mods::enabled(e) && !crate::mods::s(e, "gb").is_empty()) {
            let gb = crate::mods::s(e, "gb");
            if !mods.iter().any(|x| x["gb"] == gb) {
                let t = crate::mods::s(e, "title");
                mods.push(json!({"gb": gb, "name": if t.is_empty() { crate::mods::s(e, "name") } else { t }}));
            }
        }
        let doc = json!({"vasu_cfg": 1, "name": name, "author": self.nick(), "gameinfo": gi, "mods": mods});
        Ok((serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?, mods.len()))
    }

    fn cfg_write(&mut self, p: &std::path::Path) {
        let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        match self.cfg_doc(&name).and_then(|(d, n)| std::fs::write(p, d).map(|_| n).map_err(|e| e.to_string())) {
            Ok(n) => msg_info(&format!("Конфиг сохранён вместе со списком модов: {n}. Моды в файл не кладутся, только ссылки на них.")),
            Err(e) => msg_err(&e),
        }
    }
    /// Готовый конфиг из каталога: файл уже скачан и проверен при загрузке каталога.
    pub fn cfg_install_known(&mut self, key: &str, name: &str, author: &str) {
        if self.busy || self.game_on() {
            return msg_err("Deadlock запущен. Закройте игру и повторите.");
        }
        let Some(t) = self.cfg_texts.get(key).cloned() else { return msg_err("Конфиг ещё не загрузился, подождите.") };
        self.cfg_apply(&t, name, json!([]), false, author);
    }
    /// Каталог готовых конфигов (api.deadlockmods.app), один раз за запуск. Каждый конфиг сразу скачивается и проверяется той же проверкой, что и установка:
    /// в записи каталога поле check пустое (поставится) или с причиной отказа.
    pub fn cfg_catalog(&mut self) {
        if self.cfg_cat.is_some() || self.cfg_loading {
            return;
        }
        self.cfg_loading = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let mut texts: HashMap<String, String> = HashMap::new();
            let r = crate::browse::get("https://api.deadlockmods.app/api/v2/perf-catalog").and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string())).map(|v| {
                let (mut presets, mut com) = (Vec::new(), Vec::new());
                for mut p in v["presets"].as_array().cloned().unwrap_or_default() {
                    let s = p["source"].clone();
                    if s["kind"] != "github" {
                        continue;
                    }
                    let sv = |k: &str| s[k].as_str().unwrap_or_default().to_string();
                    let url = format!("https://raw.githubusercontent.com/{}/{}/{}", sv("repo"), sv("commit"), sv("path").split('/').map(crate::browse::enc).collect::<Vec<_>>().join("/"));
                    let got = crate::browse::get(&url).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| format!("не скачался ({e})")).and_then(|t| crate::engine::cfg_check(&t).map(|_| t));
                    p["check"] = match got {
                        Ok(t) => {
                            texts.insert(format!("gh:{}", p["id"].as_str().unwrap_or_default()), t);
                            "".into()
                        }
                        Err(e) => e.into(),
                    };
                    presets.push(p);
                }
                for mut x in v["community"].as_array().cloned().unwrap_or_default() {
                    let (file, hint) = (x["fileId"].as_i64().unwrap_or(0), x["variantHint"].as_str().unwrap_or_default().to_string());
                    let got = crate::browse::get(&format!("https://gamebanana.com/dl/{file}")).map_err(|e| format!("архив не скачался ({e})")).and_then(|b| crate::mods::gameinfo_in_archive(&b, &hint)).and_then(|f| {
                        if f.vpk {
                            return Err("кроме gameinfo.gi в архиве есть файлы модов (VPK), целиком из этой вкладки такой конфиг не ставится".to_string());
                        }
                        crate::engine::cfg_check(&f.text).map(|_| f.text)
                    });
                    x["check"] = match got {
                        Ok(t) => {
                            texts.insert(format!("gb:{}", x["gamebananaId"].as_i64().unwrap_or(0)), t);
                            "".into()
                        }
                        Err(e) => e.into(),
                    };
                    com.push(x);
                }
                json!({"presets": presets, "community": com})
            });
            Main::post(&tx, &ctx, move |m| {
                m.cfg_loading = false;
                m.cfg_texts = texts;
                m.cfg_cat = Some(r);
            });
        });
    }
    /// found: файл уже стоял в игре до запуска приложения, а не выбран сейчас.
    /// При запуске: в gameinfo.gi уже стоит чужое (другой менеджер, конфиг вручную): учесть это в пунктах и предупредить.
    fn cfg_detect(&mut self) {
        if self.cfg_seen || self.eng.game.is_none() || self.busy || self.game_on() {
            return;
        }
        self.cfg_seen = true;
        if let Some(t) = self.eng.gi_foreign() {
            self.cfg_apply(&t, "текущий gameinfo.gi", json!([]), true, "");
        }
    }

    fn cfg_apply(&mut self, text: &str, name: &str, mods: Value, found: bool, author: &str) {
        let sel = self.cur_sel();
        let off = match self.eng.cfg_install(text, name, &sel, mods) {
            Ok(o) => o,
            Err(e) => return if !found { msg_err(&e) },
        };
        if !author.trim().is_empty() {
            self.eng.state["cfg"]["author"] = author.trim().into();
            self.eng.save();
        }
        for (k, _) in &off {
            self.sel.insert(k.clone(), Value::Bool(k == "fov.auto"));
            self.changed(k);
        }
        // пункты, которые файл уже содержит целиком, заново включать не нужно
        let have: Vec<String> = self.eng.cfg_match(text).into_iter().filter(|k| !off.iter().any(|o| &o.0 == k)).collect();
        let on: Vec<String> = have.iter().filter(|k| !self.b(k)).cloned().collect();
        for k in &on {
            self.sel.insert(k.clone(), true.into());
            self.changed(k);
        }
        // FOV и дальность берём из файла, чтобы ползунки показывали то, что стоит в игре
        let values = self.eng.cfg_values(text);
        for (k, v) in &values {
            self.sel.insert(k.clone(), v.clone());
            self.changed(k);
        }
        self.save_sel();
        let set: Vec<String> = on.iter().cloned().chain(values.iter().map(|v| v.0.clone())).collect();
        let synced = off.iter().map(|o| &o.0).chain(&have).chain(values.iter().map(|v| &v.0)).filter_map(|k| self.sel.get(k).map(|v| (k.clone(), v.clone()))).collect();
        self.eng.cfg_synced(&set, &synced);
        let mut msg = if found {
            format!("В вашем gameinfo.gi уже стоят параметры не от VASU+ ({} шт.). Приложение их учло: пункты «Оптимизации» подстроены под файл, переключать заново не нужно (включено по файлу: {}). Сам файл сохранён и не будет перезаписан. Вернуть прежний вид можно во вкладке «Конфиги».", crate::engine::cvar_count(text), on.len())
        } else {
            format!("Конфиг «{name}»{} установлен. Ваш прежний gameinfo.gi сохранён: вернуть его можно кнопкой «Вернуть мой gameinfo» во вкладке «Конфиги».", if author.trim().is_empty() { String::new() } else { format!(" {} {}", tr("от"), author.trim()) })
        };
        let shown: Vec<_> = off.iter().filter(|o| !values.iter().any(|v| v.0 == o.0)).collect();
        if shown.is_empty() {
            msg += "\n\nПараметры из «Оптимизации» с ним не спорят, всё осталось включённым.";
        } else {
            msg += "\n\nВыключены пункты «Оптимизации», которых в конфиге нет или которые он задаёт по-своему:";
            for (k, _) in shown {
                msg += &format!("\n• {} (вкладка «{}»)", crate::tabs::cfg_item(self, k).0, crate::tabs::cfg_item(self, k).1);
            }
            msg += "\n\nСейчас откроется первая из них.";
        }
        let d = self.eng.cfg_diff();
        if d["changed_n"].as_i64().unwrap_or(0) + d["added"].as_i64().unwrap_or(0) + d["removed"].as_i64().unwrap_or(0) > 0 {
            msg += &format!("\n\nЧем файл отличается от прежнего: значений изменено {}, параметров добавлено {}, убрано {}.", d["changed_n"], d["added"], d["removed"]);
            msg += "\nПолный список: вкладка «Конфиги», плитка «Что изменилось».";
        }
        let mods = self.eng.cfg_mods();
        if !mods.is_empty() {
            let missing = mods.iter().filter(|x| !self.eng.items().iter().any(|e| crate::mods::s(e, "gb") == x["gb"].as_str().unwrap_or_default())).count();
            msg += &if missing == 0 {
                format!("\n\nАвтор конфига пользуется {} модами, все они у вас уже есть, скачивать ничего не нужно.", mods.len())
            } else {
                format!("\n\nАвтор конфига пользуется {} модами, у вас нет {missing}. Ставить их не обязательно: конфиг работает и без них. Список со ссылками во вкладке «Конфиги», ничего само не скачивается.", mods.len())
            };
        }
        msg_info(&msg);
        if let Some((k, _)) = off.first() {
            self.cfg_goto(k);
        }
    }

    /// «Вернуть мой gameinfo»: прежний файл на месте, выключенные конфигом пункты снова как были.
    pub fn cfg_restore(&mut self) {
        if self.busy || self.game_on() {
            msg_err("Deadlock запущен. Закройте игру и повторите.");
            return;
        }
        match self.eng.cfg_restore() {
            Err(e) => msg_err(&e),
            Ok(prior) => {
                for (k, v) in &prior {
                    self.sel.insert(k.clone(), v.clone());
                    self.changed(k);
                }
                self.save_sel();
                self.eng.cfg_synced(&[], &Sel::from_iter(prior));
                msg_info("Ваш прежний gameinfo.gi возвращён. Выключенные конфигом пункты включены, как были.");
            }
        }
    }

    /// Открывает «Оптимизацию» на группе, где лежит пункт.
    pub fn cfg_goto(&mut self, key: &str) {
        let g = crate::tabs::cfg_item(self, key).1;
        self.tab = 0;
        self.ctx.data_mut(|d| {
            d.insert_persisted(egui::Id::new(("vasu_group", g)), true);
            d.insert_temp(egui::Id::new("vasu_goto"), g.to_string());
        });
    }

    pub fn set_hitflash(&mut self, on: bool) {
        for e in self.eng.items_mut().iter_mut().filter(|e| crate::mods::s(e, "name") == "VASU+ Hit Flash") {
            e["enabled"] = on.into();
        }
        self.mods_changed();
    }
    pub fn sw(&mut self, ui: &mut Ui, key: &str) {
        let mut v = self.b(key);
        if switch_hint(ui, &mut v, SW_HINT) {
            self.set(key, v);
        }
    }
    pub fn seg_key(&mut self, ui: &mut Ui, key: &str, opts: &[(&str, &str)]) {
        let mut v = self.s(key);
        if seg(ui, &mut v, opts) {
            self.set(key, v);
        }
    }
    /// Число: поле ввода справа, левее степпер.
    pub fn number(&mut self, ui: &mut Ui, key: &str, lo: f64, hi: f64, step: f64, int: bool, fmt: &dyn Fn(f64) -> String) {
        let v = self.f(key);
        let mut buf = self.bufs.remove(key).unwrap_or_default();
        let a = num_entry(ui, &mut buf, v, lo, hi, int);
        self.bufs.insert(key.into(), buf);
        let b = stepper(ui, v, lo, hi, step, &fmt(v));
        if let Some(x) = a.or(b) {
            if int { self.set(key, x as i64) } else { self.set(key, x) }
        }
    }
    pub fn master_btns(&mut self, ui: &mut Ui, keys: &[String]) {
        ui.horizontal(|ui| {
            ui.label(t("Всё сразу:", 13.0, MUT));
            for (label, val) in [("включить все", true), ("выключить все", false)] {
                if btn(ui, label).clicked() {
                    for k in keys {
                        self.sel.insert(k.clone(), val.into());
                        self.exclude(k);
                    }
                    self.changed(&keys[0]);
                }
            }
        });
    }
    pub fn banner(&self, ui: &mut Ui, title: &str, text: &str) {
        ui.add_space(6.0);
        let w = ui.available_width();
        ui.vertical(|ui| {
            ui.set_width(w);
            ui.add_space(20.0);
            ui.label(tb(title, 28.0, TXT));
            ui.add_space(4.0);
            wrap(ui, text, 14.5, MUT);
        });
    }
    /// Ряд кадров мода из lib/modimg/<prefix>_*.
    pub fn shots(&self, ui: &mut Ui, prefix: &str) {
        let d = format!("{}/modimg", engine::lib());
        let mut imgs: Vec<String> = std::fs::read_dir(&d).map(|rd| rd.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|f| f.starts_with(&format!("{prefix}_"))).collect()).unwrap_or_default();
        imgs.sort();
        self.pictures(ui, imgs.iter().take(3).map(|f| format!("{d}/{f}")).collect());
    }
    pub fn pictures(&self, ui: &mut Ui, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        ui.add_space(8.0);
        let (cols, w) = grid(ui, paths.len(), 360.0);
        for row in paths.chunks(cols) {
            ui.horizontal(|ui| {
                for p in row {
                    shot(ui, p, Vec2::new(w, (w * 9.0 / 16.0).round()));
                }
            });
        }
    }
    /// Кнопки прослушивания: (подпись, источник: lib-пак + путь или звук игры).
    pub fn listen(&mut self, ui: &mut Ui, items: &[(&str, Option<&str>, String)]) {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Послушать:", 13.0, MUT));
            for (label, pak, path) in items {
                if btn(ui, &format!("▶ {label}")).clicked() {
                    let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                    let (pak, path, label, cit) = (pak.map(String::from), path.clone(), label.to_string(), self.eng.game.as_ref().map(|_| self.eng.citadel.clone()));
                    std::thread::spawn(move || {
                        let r = match &pak { Some(p) => audio::from_lib(p, &path), None => audio::from_game(cit.as_deref(), &path) }.and_then(|d| audio::play(&d));
                        let msg = match r { Ok(()) => format!("играет: {}", tr(&label)), Err(e) => format!("не удалось проиграть «{}»: {e}", tr(&label)) };
                        let _ = tx.send(Msg::Log(msg));
                        ctx.request_repaint();
                    });
                }
            }
            if btn(ui, "■").clicked() {
                audio::stop();
            }
        });
    }
    pub fn gain_badges(o: &Value, choice: Option<&Value>) -> Vec<(String, &'static str)> {
        let src = choice.unwrap_or(o);
        let (a, l) = (engine::pct(src.get("avg").and_then(Value::as_str)), engine::pct(src.get("low").and_then(Value::as_str)));
        let mut b = vec![];
        if a != 0.0 || l != 0.0 {
            for (x, n) in [(a, "среднее"), (l, "1% low")] {
                b.push((if x != 0.0 { format!("{:+.1}% {n}", x * 100.0) } else { format!("±0% {n}") }, if x != 0.0 { "good" } else { "mut" }));
            }
        } else if let Some(e) = src.get("est_avg").and_then(Value::as_str) {
            b.push((format!("≈ {:+.1}% оценка", engine::pct(Some(e)) * 100.0), "mut"));
        }
        if o.get("updated").and_then(|u| u.get("new")).and_then(Value::as_bool).unwrap_or(false) {
            b.push(("НОВОЕ".into(), "acc"));
        }
        b
    }

    // ---- действия ----
    /// Моды применяются сразу, как только их включили. Пункты «Оптимизации» остаются как были применены: им нужно общее «Применить».
    pub fn apply_mods(&mut self) {
        self.mods_changed();
        if self.game_on() {
            msg_info("Игра запущена: изменение мода сохранено, но в игру попадёт после её закрытия и кнопки «Применить».");
            return;
        }
        let sel = match self.eng.state.get("applied") {
            Some(Value::Object(o)) => o.clone(),
            _ => engine::off_sel(),
        };
        self.apply_sel(sel);
    }

    /// Свои моды (Виндикта, тема, голос) применяются сразу; остальные пункты остаются как были применены.
    pub fn apply_builtin(&mut self) {
        if self.game_on() {
            msg_info("Игра запущена: выбор сохранён, но в игру попадёт после её закрытия и кнопки «Применить».");
            return;
        }
        let cur = self.cur_sel();
        let mut sel = match self.eng.state.get("applied") {
            Some(Value::Object(o)) => o.clone(),
            _ => engine::off_sel(),
        };
        for (k, v) in cur {
            if k.starts_with("vin") || k.starts_with("theme") || k.starts_with("voice") || k.starts_with("mod.") || k.starts_with("snow.") || k.starts_with("col.") {
                sel.insert(k, v);
            }
        }
        engine::derive(&mut sel);
        self.apply_sel(sel);
    }

    /// Обновление игры стёрло поставленное: ставим применённое заново.
    fn repair(&mut self) {
        if self.busy || engine::game_running() || !(self.eng.wiped() || self.eng.outdated_layouts()) {
            return;
        }
        let Some(Value::Object(sel)) = self.eng.state.get("applied").cloned() else { return };
        self.repairing = true;
        self.apply_sel(sel);
    }

    /// Кнопка в боковой панели: то же самое по просьбе, с ответом в любом случае.
    fn check(&mut self) {
        if self.busy {
            return;
        }
        if self.game_on() {
            msg_err("Deadlock запущен. Закройте игру и нажмите «Проверить» снова.");
        } else if self.eng.owned().is_empty() {
            msg_info("Приложением в игру пока ничего не поставлено, проверять нечего.");
        } else if self.eng.drifted() {
            if let Some(Value::Object(sel)) = self.eng.state.get("applied").cloned() {
                self.repairing = true;
                self.apply_sel(sel);
            }
        } else {
            msg_info("Проверил: всё на месте, ничего не слетело.");
        }
    }

    pub fn ask_bench(&mut self) {
        if !self.game_on() {
            msg_info("Сначала запустите Deadlock и откройте реплей любого матча, потом нажмите «Проверить систему» снова.");
            return;
        }
        ask("Проверить систему", "1. В Deadlock откройте реплей матча и ускорьте его кнопками скорости.\n2. Лимит FPS в игре должен быть выключен.\n3. Нажмите «Да», разрешите запрос Windows и сразу переключитесь в игру.\n\nЧерез 15 секунд начнётся замер, он идёт минуту. Потом вернитесь сюда за советом.", Act::Bench);
    }

    fn bench(&mut self) {
        self.benching = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = crate::bench::run();
            Main::post(&tx, &ctx, move |m| m.bench_done(r));
        });
    }

    fn bench_done(&mut self, r: engine::R<(f64, f64)>) {
        self.benching = false;
        let (avg, low) = match r {
            Ok(v) => v,
            Err(e) => return msg_err(&e),
        };
        let (mode, name) = crate::bench::advise(avg);
        let head = format!("{}: {avg:.0}\n{}: {low:.0}", tr("Средний FPS на реплее"), tr("1% низкий"));
        if self.s("hud.mode") == mode {
            msg_info(&format!("{head}\n\n{} «{}».", tr("У вас уже стоит советуемый режим"), tr(name)));
        } else {
            let text = format!("{head}\n\n{} «{}». {}", tr("Советую общий режим"), tr(name), tr("Поставить его? Ваш выбор пунктов HUD заменится, потом закройте игру и нажмите «Применить»."));
            ask("Результат замера", &text, Act::Mode(mode));
        }
    }

    pub fn apply(&mut self) {
        let sel = self.cur_sel();
        self.apply_sel(sel);
    }

    fn apply_sel(&mut self, mut sel: Sel) {
        // при запущенной игре рядом с кнопкой и так горит плитка «Игра запущена»
        if self.busy || self.game_on() {
            return;
        }
        if self.eng.game.is_none() {
            msg_err("Папка Deadlock не найдена. Нажмите на надпись под логотипом, чтобы указать её.");
            return;
        }
        self.busy = true;
        self.status.clear();
        let mut eng = self.eng.clone();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let log = |s: String| {
                let _ = tx.send(Msg::Log(s));
                ctx.request_repaint();
            };
            let prog = |m: &str, f: f64| {
                let _ = tx.send(Msg::Prog(m.into(), f as f32));
                ctx.request_repaint();
            };
            let ask = |q: &str| rfd::MessageDialog::new().set_title("VASU+").set_description(tr(q)).set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes;
            let r = eng.apply(&mut sel, &log, &prog, &ask).map(|_| eng.state.clone());
            let _ = tx.send(Msg::Done(r));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Log(s) => self.status = s,
                Msg::Prog(s, f) => {
                    self.status = s;
                    self.prog = f;
                }
                Msg::Done(r) => {
                    self.busy = false;
                    self.prog = 0.0;
                    let repaired = std::mem::take(&mut self.repairing);
                    match r {
                        Ok(st) => {
                            for k in ["owned", "first_run", "applied", "applied_custom", "cfg"] {
                                if let Some(v) = st.get(k) {
                                    self.eng.state[k] = v.clone();
                                }
                            }
                            self.eng.state["sel"] = Value::Object(self.cur_sel());
                            self.eng.save();
                            self.status.clear();
                            if self.eng.owned().values().any(|r| r["stale"] == true) {
                                msg_info("Часть модов ещё не обновлена под новую версию игры. Чтобы игра не падала, их изменения интерфейса временно выключены, остальное работает.\n\nКогда авторы обновят моды, нажмите «Обновить данные паков» и «Применить».");
                            } else if repaired {
                                msg_info("После обновления Deadlock настройки слетели. VASU+ поставила всё заново.");
                            }
                        }
                        Err(e) => {
                            msg_err(&e);
                        }
                    }
                }
                Msg::Ui(f) => f(self),
            }
        }
    }

    pub fn save_sel(&mut self) {
        self.eng.state["sel"] = Value::Object(self.cur_sel());
        self.eng.save();
    }

    // ---- окно ----
    pub fn update(&mut self, root: &mut Ui) {
        self.poll();
        resize_edges(root.ctx());
        self.cfg_detect();
        if !self.asked {
            // у другого человека игра может стоять где угодно: не нашли сами, спрашиваем один раз
            self.asked = true;
            if self.eng.game.is_none() {
                msg_info("Не удалось найти папку Deadlock автоматически. Укажите её: обычно это ...\\steamapps\\common\\Deadlock.");
                pick_game(self);
            }
            // папки игры ещё нет: отмеченное в установщике подождёт следующего запуска
            if self.eng.game.is_some() {
                if let Some(names) = engine::take_extras() {
                    db::install_extras(self, names);
                }
            }
        }
        self.dialog(&root.ctx().clone());
        zoom_view(&root.ctx().clone());
        // открытый Modal накрывает шапку: окно всё равно тянем за верхнюю полосу
        let ctx = root.ctx().clone();
        if ctx.memory(|m| m.top_modal_layer().is_some()) && ctx.input(|i| i.pointer.is_decidedly_dragging() && i.pointer.press_origin().is_some_and(|p| p.y < 80.0)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        self.header(root);
        egui::Panel::left("side").exact_size(190.0).resizable(false).frame(egui::Frame::new().fill(SIDE).inner_margin(Margin::symmetric(8, 6))).show(root, |ui| self.side(ui));
        egui::Panel::bottom("actions").frame(egui::Frame::new().fill(SIDE).inner_margin(Margin::symmetric(18, 8))).show(root, |ui| self.actions(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 18, right: 8, top: 0, bottom: 0 })).show(root, |ui| {
            if self.db.page_open(self.tab) {
                db::page_view(self, ui);
                return;
            }
            if (self.tab == 1 || self.tab == 2) && self.detail.is_some() {
                db::detail_view(self, ui);
                return;
            }
            egui::ScrollArea::vertical().id_salt(self.tab).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 20.0);
                // в «Оптимизации» и «Графике» описания в карточках короткие, полный текст в подсказке
                ui.data_mut(|d| d.insert_temp(egui::Id::new("vasu_brief"), matches!(self.tab, 0 | 4)));
                match self.tab {
                    0 => crate::tabs::tab_packs(self, ui),
                    1 => crate::tabs::tab_emvasu(self, ui),
                    2 => crate::tabs::tab_mine(self, ui),
                    3 => db::tab_db(self, ui),
                    4 => crate::tabs::tab_gfx(self, ui),
                    5 => crate::tabs::tab_damage(self, ui),
                    _ => crate::tabs::tab_cfg(self, ui),
                }
                ui.add_space(20.0);
            });
        });
        // новая версия на GitHub: метка в правом верхнем углу под кнопками окна, клик скачивает её и перезапускает программу
        if let Some((ver, url, size)) = self.update.clone().filter(|_| !self.busy) {
            egui::Area::new(egui::Id::new("update")).anchor(egui::Align2::RIGHT_TOP, Vec2::new(-8.0, 41.0)).show(root.ctx(), |ui| {
                // картинка в стиле логотипа; под курсором белеет и подсказывает версию
                let img = egui::Image::new(egui::include_image!("../lib/update.png")).fit_to_exact_size(Vec2::new(122.0, 52.0)).sense(Sense::click());
                let id = ui.next_auto_id();
                let hot = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
                let r = ui.add(img.tint(if hot { Color32::from_rgb(255, 150, 215) } else { Color32::from_gray(225) }));
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr(&format!("Обновить до {ver}"))).clicked() {
                    self.update_app(url, size);
                }
            });
        }
    }

    fn header(&mut self, root: &mut Ui) {
        let ctx = root.ctx().clone();
        egui::Panel::top("head").exact_size(95.0).frame(egui::Frame::new().fill(SIDE)).show(root, |ui| {
            let rect = ui.max_rect();
            // фон шапки: за него окно тянет сама Windows (как за обычный заголовок)
            let bg = ui.interact(rect, ui.scope_id().with("drag"), Sense::click_and_drag());
            if bg.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if bg.double_clicked() {
                let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!m));
            }
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.add_space(12.0);
                    match &self.tex.wordmark {
                        Some(tx) => { ui.add(egui::Image::new(tx).sense(Sense::hover())); }
                        None => { ui.label(tb("VASU+", 28.0, ACCT)); }
                    }
                    // путь игры: клик меняет папку (или указывает, если её не нашли)
                    let (txt, c) = match &self.eng.game { Some(g) => (format!("v{}   ·   {g}   ·   сменить папку", env!("CARGO_PKG_VERSION")), MUT), None => ("папка игры не найдена — нажмите, чтобы указать".into(), WARN) };
                    let row = ui.horizontal(|ui| {
                        if ui.add(egui::Label::new(t(txt, 12.0, c)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            pick_game(self);
                        }
                        ui.label(t("   ·  ", 12.0, MUT));
                        lang_switch(ui);
                    }).response.rect;
                    // ход установки: мелко справа от языка, целиком по наведению
                    let st = if self.running.load(Ordering::Relaxed) && !self.busy { "Deadlock запущен: закройте игру перед установкой".to_string() } else { self.status.clone() };
                    let free = egui::Rect::from_min_max(egui::pos2(row.right() + 16.0, row.top()), egui::pos2(rect.right() - 14.0, row.bottom()));
                    if !st.is_empty() && free.width() > 80.0 {
                        ui.scope_builder(egui::UiBuilder::new().max_rect(free).layout(Layout::left_to_right(Align::Center)), |ui| {
                            ui.add(egui::Label::new(t(st.clone(), 11.0, MUT)).truncate()).on_hover_text(tr(&st));
                        });
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (txt, hov, act) in [("✕", BAD, 2), ("▢", CARD2, 1), ("—", CARD2, 0)] {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(46.0, 34.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 0.0, hov);
                        }
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, txt, font(16.0), TXT);
                        if resp.clicked() {
                            match act {
                                2 => {
                                    self.save_sel();
                                    ctx.send_viewport_cmd(ViewportCommand::Close);
                                }
                                1 => {
                                    let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!m));
                                }
                                _ => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                            }
                        }
                    }
                });
            });
            // оценка прироста FPS: рядом с названием, над строкой пути
            let (a, l) = engine::estimate(&self.eng.pack, &self.cur_sel());
            let box_ = egui::Rect::from_min_size(egui::pos2(rect.left() + 206.0, rect.top() + 18.0), Vec2::new(320.0, 38.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(box_).layout(Layout::top_down(Align::Min)), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 1.0);
                ui.label(t("Оценка прироста FPS по данным сайта", 12.0, MUT));
                ui.horizontal(|ui| {
                    ui.label(tb(format!("{:+.1}% среднее", a * 100.0), 15.0, GOOD));
                    ui.label(tb(format!("{:+.1}% 1% low", l * 100.0), 15.0, GOOD));
                });
            });
            if self.busy && self.prog > 0.0 {
                let r = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - 3.0), Vec2::new(rect.width() * self.prog.min(1.0), 3.0));
                ui.painter().rect_filled(r, 0.0, ACC);
            }
        });
    }

    /// Нижняя полоса: «Применить» и «Запустить Deadlock» всегда на виду, слева кнопки открытого мода.
    fn actions(&mut self, ui: &mut Ui) {
        let (busy, on) = (self.busy, self.game_on());
        let (p, pc) = self.pending();
        let ready = p.starts_with("Готово") && !busy && !on;
        let (mut apply, mut go) = (false, false);
        let pad = Vec2::new(22.0, 6.0);
        ui.horizontal(|ui| {
            db::page_bar(self, ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if on && !busy {
                    pill_btn(ui, "● Игра запущена", hex(0x2b2314), WARN, 15.0, pad);
                } else {
                    go = pill_btn(ui, "▶ Запустить Deadlock", CARD2, GOOD, 15.0, pad).clicked();
                }
                // залитая кнопка напоминает, что выбор ещё не в игре
                let (label, fill, fg) = if busy { ("Идёт установка…", CARD2, MUT) } else if pc == WARN { ("Применить", ACC, ONACC) } else { ("Применить", CARD2, ACCT) };
                apply = pill_btn(ui, label, fill, fg, 15.0, pad).clicked() && !busy;
                if !busy && !on && self.eng.game.is_some() {
                    ui.add_space(6.0);
                    ui.label(t(if ready { "Готово" } else { &p }, 12.0, if ready { GOOD } else { pc }));
                }
            });
        });
        if apply {
            self.apply();
        }
        if go {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("cmd").args(["/C", "start", "", "steam://rungameid/1422450"]).creation_flags(0x08000000).spawn();
        }
    }
    fn side(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        for (i, (name, ic)) in TABS.iter().enumerate() {
            let on = self.tab == i;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
            let hot = resp.hovered();
            if on || hot {
                ui.painter().rect_filled(r, CornerRadius::same(4), if hot { GLOW } else { CARD });
            }
            nav_text(ui, r, ic, name, if hot { BG } else if on { ACCT } else { MUT });
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.tab = i;
                self.detail = None; // открытый мод принадлежит прежней вкладке
                if i == 2 {
                    db::sync_addons(self, false, false);
                }
            }
            ui.add_space(1.0);
        }
        // «Проверить»: слетело ли поставленное после обновления игры
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(4), GLOW);
        }
        nav_text(ui, r, "⟳", "Проверить моды", if resp.hovered() { BG } else { MUT });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Проверяет, не слетели ли моды и настройки после обновления игры, и ставит их заново.")).clicked() {
            self.check();
        }
        // «Сбросить» под вкладками: при наведении предупреждение, при нажатии подтверждение
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(4), BAD);
        }
        nav_text(ui, r, "↺", "Сбросить", if resp.hovered() { BG } else { MUT });
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_ui(|ui| {
            ui.label(tb("⚠ Внимание", 14.0, WARN));
            ui.label(t(RESET_HINT, 13.0, TXT));
        });
        if resp.clicked() && !self.busy {
            if self.game_on() {
                msg_err("Deadlock запущен. Закройте игру и нажмите «Сбросить» снова.");
            } else {
                ask("Сбросить всё?", RESET_HINT, Act::Reset);
            }
        }
        // конфиг автора приложения, лежит в lib
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(4), GLOW);
        }
        nav_text(ui, r, "⇩", "EMVASU cfg", if resp.hovered() { BG } else { ACCT });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Ставит конфиг EMVASU. Ваш прежний gameinfo.gi сохраняется рядом.")).clicked() {
            self.emvasu_cfg();
        }
        // перенос из Mod Manager виден с любой вкладки и пропадает, когда переносить нечего
        if db::can_import(self) {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
            let hot = resp.hovered();
            if hot {
                ui.painter().rect_filled(r, CornerRadius::same(4), GLOW);
            } else {
                ui.painter().rect_stroke(r, CornerRadius::same(4), egui::Stroke::new(1.0, ACC), egui::StrokeKind::Inside);
            }
            nav_text(ui, r, "⇄", "Из Mod Manager", if hot { BG } else { ACCT });
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Перенести мои моды из Mod Manager")).clicked() {
                db::sync_addons(self, true, true);
            }
        }
        // логотип чуть выше нижнего края; оценка прироста FPS живёт в шапке
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(44.0);
            if let Some(tx) = &self.tex.side_logo {
                ui.add(egui::Image::new(tx).fit_to_exact_size(Vec2::splat(176.0)));
            }
        });
    }
}

/// Окно без рамки Windows: тянем за края и углы сами (полоса 6 px), как у обычного окна.
fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let r = ctx.viewport_rect();
    let e = 6.0;
    let (l, rt, t, b) = (p.x < r.left() + e, p.x > r.right() - e, p.y < r.top() + e, p.y > r.bottom() - e);
    let dir = match (l, rt, t, b) {
        (true, _, true, _) => Some((D::NorthWest, C::ResizeNwSe)),
        (_, true, _, true) => Some((D::SouthEast, C::ResizeNwSe)),
        (_, true, true, _) => Some((D::NorthEast, C::ResizeNeSw)),
        (true, _, _, true) => Some((D::SouthWest, C::ResizeNeSw)),
        (true, ..) => Some((D::West, C::ResizeHorizontal)),
        (_, true, ..) => Some((D::East, C::ResizeHorizontal)),
        (_, _, true, _) => Some((D::North, C::ResizeVertical)),
        (.., true) => Some((D::South, C::ResizeVertical)),
        _ => None,
    };
    if let Some((d, c)) = dir {
        ctx.set_cursor_icon(c);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
}

/// Действие, которое ждёт «Да» в окне подтверждения.
#[derive(Clone)]
pub enum Act {
    Reset,
    Delete(Vec<String>),
    Bench,
    Mode(&'static str),
    FixConflicts,
}
/// Окно внутри приложения: (заголовок, текст, действие; None — просто «Понятно»).
static DLG: std::sync::Mutex<Option<(String, String, Option<Act>)>> = std::sync::Mutex::new(None);

/// Системное окно: только для экрана установки, где окна приложения ещё нет.
pub fn sys_err(text: &str) {
    rfd::MessageDialog::new().set_title("VASU+").set_level(rfd::MessageLevel::Error).set_description(tr(text)).show();
}
/// Напоминания включены, а все четыре выключены — молчало бы всё: включаем сразу все.
fn voice_all_on(sel: &mut engine::Sel) {
    if engine::b(sel, "voice") && engine::VOICE.iter().all(|(t, ..)| !engine::b(sel, &format!("voice.{t}"))) {
        for (t, ..) in engine::VOICE {
            sel.insert(format!("voice.{t}"), true.into());
        }
    }
}

/// Коротко о версии для окна после обновления (русский, английский). При выходе новой версии заменить.
const NEWS: (&str, &str) = (
    "• Паки CompLock скачиваются и без VPN: приложение берёт их из копии на GitHub, а сайт остался запасным.\n• Ошибка: чужой конфиг не выключал пункты «Оптимизации», которых в нём нет.\n• У «Урезанных частиц» есть предупреждение: будет плохо видно 1-й спелл Paige и огненную дорожку Infernus.\n• Конфиги: новая плитка «Архив для ручной установки» (gameinfo.gi, video.txt и моды из addons).\n• Конфиги: FOV и дальность прорисовки из чужого конфига теперь видны в настройках.\n• Конфиги: на плитках видно, что задано в чужом конфиге и что было у вас.\n• Конфиги: в подписях и изменениях стоит ник автора конфига; для выгрузки нужен ваш ник.\n• HUD++: окно настроек в игре стало шире, а подписи крупнее.\n• HUD++: во вкладке Colors можно менять цвет плашек команд, душ (число и значок) и колбы уровня.\n• Цвета в игре и в VASU+ выбираются квадратиками: все сразу, без панели.\n• HUD++: окно настроек можно перетаскивать за шапку.\n• Новое: цвет летящих душ (VASU+ → Custom HUD colors).\n• Новое: цвет фона за портретами героев, отдельно для каждой команды.\n• Новое: кнопка «EMVASU cfg» в меню слева ставит все настройки автора одним нажатием.\n• Меню слева стало компактнее.",
    "• CompLock packs now download without a VPN: the app takes them from a copy on GitHub, with the site as a fallback.\n• Fixed: a foreign config did not turn off the «Optimization» settings it doesn't contain.\n• Trimmed particles now warn that Paige's 1st spell and Infernus's fire trail get hard to see.\n• Configs: new «Archive for manual install» tile (gameinfo.gi, video.txt and the mods from addons).\n• Configs: FOV and view distance from a foreign config now show in the settings.\n• Configs: tiles show what the foreign config sets and what you had.\n• Configs: labels and changes carry the config author's nickname; saving yours needs a nickname.\n• HUD++: the in-game settings window is wider and its text bigger.\n• HUD++: the Colors tab now sets the team plates, the souls (number and icon) and the level jar.\n• Colors in the game and in VASU+ are picked from swatches: all visible, no panel.\n• HUD++: the settings window can be dragged by its header.\n• New: color of the flying souls (VASU+ → Custom HUD colors).\n• New: background color behind the hero portraits, per team.\n• New: the «EMVASU cfg» button in the left menu installs all of the author's settings in one click.\n• The left menu is more compact.",
);

pub fn dlg_open() -> bool {
    DLG.lock().unwrap().is_some()
}
pub fn msg_err(text: &str) {
    *DLG.lock().unwrap() = Some(("Ошибка".into(), text.into(), None));
}
pub fn msg_info(text: &str) {
    *DLG.lock().unwrap() = Some(("VASU+".into(), text.into(), None));
}
pub fn ask(title: &str, text: &str, act: Act) {
    *DLG.lock().unwrap() = Some((title.into(), text.into(), Some(act)));
}

impl Main {
    /// Затемнение и карточка по центру в стиле приложения.
    fn dialog(&mut self, ctx: &egui::Context) {
        let Some((title, text, act)) = DLG.lock().unwrap().clone() else { return };
        let mut close = false;
        let mut run = None;
        egui::Modal::new(egui::Id::new("vasu_dlg"))
            .backdrop_color(Color32::from_black_alpha(170))
            .frame(egui::Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0, ACC)).corner_radius(CornerRadius::same(6)).inner_margin(22))
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(tb(&title, 18.0, if act.is_some() { WARN } else { ACCT }));
                ui.add_space(10.0);
                // длинный текст прокручивается, окно не вылезает за экран
                let max = (ui.ctx().content_rect().height() - 190.0).max(120.0);
                egui::ScrollArea::vertical().id_salt(&text).max_height(max).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(t(&text, 14.0, TXT)).wrap());
                });
                ui.add_space(18.0);
                // horizontal: без него ряд кнопок забирает всю высоту прошлого, более длинного окна
                ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(a) = act {
                        if pill_btn(ui, "Отмена", CARD2, TXT, 15.0, Vec2::new(18.0, 7.0)).clicked() {
                            close = true;
                        }
                        ui.add_space(6.0);
                        if pill_btn(ui, "Да", ACC, ONACC, 15.0, Vec2::new(22.0, 7.0)).clicked() {
                            run = Some(a);
                        }
                    } else if pill_btn(ui, "Понятно", ACC, ONACC, 15.0, Vec2::new(18.0, 7.0)).clicked() {
                        close = true;
                    }
                }));
            });
        if close || run.is_some() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            *DLG.lock().unwrap() = None;
        }
        match run {
            Some(Act::Reset) => self.reset_all(),
            Some(Act::Delete(ids)) => crate::db::delete_items(self, &ids),
            Some(Act::Bench) => self.bench(),
            Some(Act::Mode(m)) => self.set("hud.mode", m),
            Some(Act::FixConflicts) => {
                self.eng.state["autofix"] = true.into();
                self.apply_mods();
            }
            None => {}
        }
    }

}

/// «RU · EN»: выбранный язык розовый, клик по другому переключает и запоминает.
pub fn lang_switch(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 6.0;
    for (code, en) in [("RU", false), ("EN", true)] {
        let on = crate::i18n::en() == en;
        let r = ui.add(egui::Label::new(tb(code, 12.0, if on { ACCT } else { MUT })).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.clicked() && !on {
            crate::i18n::set_en(en);
        }
    }
}

/// Ярлык VASU+ на рабочем столе; ошибки не мешают установке.
pub fn desktop_link() {
    use std::os::windows::process::CommandExt;
    let ps = "$d=[Environment]::GetFolderPath('Desktop');$s=(New-Object -ComObject WScript.Shell).CreateShortcut(\"$d\\VASU+.lnk\");$s.TargetPath=$env:VASU_EXE;$s.WorkingDirectory=Split-Path $env:VASU_EXE;$s.Save()";
    let _ = std::process::Command::new("powershell").args(["-NoProfile", "-Command", ps]).env("VASU_EXE", engine::exe().replace('/', "\\")).creation_flags(0x08000000).status();
}

/// Выбор папки Deadlock вручную; подходит и сама папка игры, и папка Steam-библиотеки.
pub fn pick_game(m: &mut Main) {
    let Some(d) = rfd::FileDialog::new().set_title(tr("Папка Deadlock (внутри steamapps/common)")).pick_folder() else { return };
    let d = [d.clone(), d.join("steamapps/common/Deadlock"), d.join("common/Deadlock"), d.join("Deadlock")].into_iter().find(|p| p.join("game/citadel/gameinfo.gi").is_file());
    let Some(d) = d else {
        msg_err("Это не папка Deadlock: внутри нет game/citadel/gameinfo.gi.");
        return;
    };
    let g = d.to_string_lossy().replace('\\', "/");
    let steam = g.rsplitn(4, '/').nth(3).map(String::from);
    m.eng.set_game(Some(g), steam);
    m.eng.seed_mods();
    m.mods_changed();
}

/// Сетка кадров: (сколько в ряду, ширина кадра). Четыре ставятся 2×2, остальное по три.
pub fn grid(ui: &Ui, n: usize, max: f32) -> (usize, f32) {
    let cols = if n == 4 { 2 } else { n.clamp(1, 3) };
    let w = ((ui.available_width() - 12.0 * cols as f32) / cols as f32).floor();
    (cols, w.clamp(120.0, max))
}

/// Пункт меню: значки разной ширины стоят по центру своей колонки, названия в одну линию.
fn nav_text(ui: &Ui, r: egui::Rect, icon: &str, name: &str, c: Color32) {
    ui.painter().text(r.left_center() + Vec2::new(24.0, 0.0), egui::Align2::CENTER_CENTER, icon, font(14.0), c);
    ui.painter().text(r.left_center() + Vec2::new(44.0, 0.0), egui::Align2::LEFT_CENTER, tr(name), font(14.0), c);
}
