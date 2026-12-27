#![cfg_attr(not(test), windows_subsystem = "windows")]
mod akella;
mod solo;
mod app;
mod audio;
mod bench;
mod browse;
mod catalog;
mod db;
mod engine;
mod i18n;
mod layouts;
mod mods;
mod ru;
mod souls;
mod tabs;
mod ui;
mod view3d;
mod vpk;
mod vres;
mod win;

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use ui::*;

/// Первый запуск одиночного exe: папка установки, потом распаковка модов с прогрессом.
struct Setup {
    path: String,
    link: bool,
    /// какие моды из engine::PARTS ставить
    parts: Vec<bool>,
    /// какие моды из engine::EXTRAS поставить сразу
    extras: Vec<bool>,
    err: String,
    /// прогресс распаковки в десятых процента; None, пока не начали
    prog: Option<Arc<AtomicU64>>,
    done: Arc<Mutex<Option<Result<(), String>>>>,
}

enum Screen {
    Setup(Setup),
    Main(Box<app::Main>),
}

struct App(Screen);

impl Setup {
    fn start(&mut self, ctx: &egui::Context) {
        let p = Arc::new(AtomicU64::new(0));
        self.prog = Some(p.clone());
        let (done, ctx) = (self.done.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = engine::ensure_lib(&|d, t| {
                p.store(d * 1000 / t.max(1), Ordering::Relaxed);
                ctx.request_repaint();
            });
            *done.lock().unwrap() = Some(r.map(|_| ()));
            ctx.request_repaint();
        });
    }

    fn go(&mut self, ctx: &egui::Context) {
        let p = self.path.trim().replace('/', "\\");
        if let Err(e) = std::fs::create_dir_all(&p) {
            self.err = format!("Папка недоступна: {e}");
            return;
        }
        if win::free_space(&p).is_some_and(|f| f < 1 << 30) {
            self.err = "В этой папке меньше 1 ГБ свободного места, выберите другую.".into();
            return;
        }
        if let Err(e) = engine::set_home(&p) {
            self.err = format!("Папка недоступна: {e}");
            return;
        }
        let skip: Vec<String> = engine::PARTS.iter().zip(&self.parts).filter(|(_, on)| !**on).map(|(p, _)| p.0.to_string()).collect();
        if let Err(e) = engine::set_skipped(&skip) {
            self.err = format!("Папка недоступна: {e}");
            return;
        }
        let extras: Vec<String> = engine::EXTRAS.iter().zip(&self.extras).filter(|(_, on)| **on).map(|(x, _)| x.to_string()).collect();
        if let Err(e) = engine::set_extras(&extras) {
            self.err = format!("Папка недоступна: {e}");
            return;
        }
        if self.link {
            app::desktop_link();
        }
        self.start(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(18.0);
        if let Some(p) = &self.prog {
            ui.add_space(150.0);
            ui.vertical_centered(|ui| {
                ui.label(t(format!("Распаковываю моды… {}%", p.load(Ordering::Relaxed) / 10), 17.0, TXT));
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.label(tb("Куда установить VASU+?", 18.0, TXT));
            ui.add_space(ui.available_width() - 56.0);
            app::lang_switch(ui);
        });
        ui.label(t("Здесь будут лежать моды и настройки, нужно около 1 ГБ места.", 13.0, MUT));
        ui.add_space(10.0);
        // кнопка прижата к низу окна, остальное прокручивается над ней: её не вытолкнуть за край
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Max), |ui| {
            if big_btn(ui, "Установить", ACC, ONACC).clicked() {
                self.go(ui.ctx());
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.form(ui));
            });
        });
    }

    fn form(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new().fill(CARD).corner_radius(egui::CornerRadius::same(4)).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width() - 4.0);
            ui.label(tb("Что установить", 14.0, TXT));
            for ((_, label, mb, _), on) in engine::PARTS.iter().zip(&mut self.parts) {
                ui.checkbox(on, t(format!("{label}  ·  {mb} МБ"), 13.0, TXT));
            }
            wrap(ui, "Всегда ставятся: сама программа, картинки, Custom HUD colors, полоска HP и небольшие моды. Пропущенное можно доставить позже во вкладке «Мои моды».", 12.0, MUT);
        });
        ui.add_space(10.0);
        egui::Frame::new().fill(CARD).corner_radius(egui::CornerRadius::same(4)).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width() - 4.0);
            ui.label(tb("Поставить мои моды", 14.0, TXT));
            for (name, on) in engine::EXTRAS.iter().zip(&mut self.extras) {
                ui.checkbox(on, t(name.to_string(), 13.0, TXT));
            }
            wrap(ui, "Все они уже внутри программы. В игру попадут после «Применить».", 12.0, MUT);
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 110.0).max(200.0);
            ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(w).font(font(14.0)).margin(egui::Margin::symmetric(6, 6)));
            if btn(ui, "Обзор…").clicked() {
                if let Some(d) = rfd::FileDialog::new().set_title(tr("Папка установки VASU+")).pick_folder() {
                    let d = d.to_string_lossy().into_owned();
                    self.path = if d.ends_with("VASU+") { d } else { format!("{d}\\VASU+") };
                }
            }
        });
        ui.add_space(6.0);
        ui.checkbox(&mut self.link, t("Создать ярлык VASU+ на рабочем столе", 14.0, TXT));
        ui.label(t(self.err.clone(), 13.0, WARN));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        if let Screen::Setup(s) = &mut self.0 {
            let fin = s.done.lock().unwrap().take();
            match fin {
                Some(Ok(())) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::Vec2::from(WIN)));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(980.0, 640.0)));
                    self.0 = Screen::Main(Box::new(app::Main::new(ctx)));
                }
                Some(Err(e)) => {
                    app::sys_err(&format!("Не удалось распаковать моды: {e}"));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                None => {
                    egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(20)).show(ui, |ui| s.ui(ui));
                    return;
                }
            }
        }
        if let Screen::Main(m) = &mut self.0 {
            m.update(ui);
            if ctx.input(|i| i.viewport().close_requested()) {
                m.save_sel();
            }
        }
    }
}

/// Размер главного окна при открытии (и после экрана распаковки).
const WIN: [f32; 2] = [1326.0, 823.0];

fn main() -> eframe::Result {
    // остаток прошлого самообновления
    if let Ok(e) = std::env::current_exe() {
        let _ = std::fs::remove_file(e.with_extension("old"));
    }
    engine::init_paths();
    i18n::init();
    let (embedded, pointer, home) = engine::with(|p| (p.embedded, p.pointer.clone(), p.home.clone()));
    let first = !Path::new(&pointer).is_file();
    let mut setup = None;
    if embedded && (first || !engine::lib_current()) {
        setup = Some(Setup { path: home.replace('/', "\\"), link: true, parts: vec![true; engine::PARTS.len()], extras: vec![true; engine::EXTRAS.len()], err: String::new(), prog: None, done: Arc::new(Mutex::new(None)) });
    }
    // значок вшит в exe: на первом запуске папки lib ещё нет
    let icon = image::load_from_memory(include_bytes!("../lib/icon.png")).ok().map(|i| {
        let i = i.to_rgba8();
        egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
    });
    let mut vp = egui::ViewportBuilder::default().with_title(concat!("VASU+ ", env!("CARGO_PKG_VERSION"))).with_active(true);
    vp = if setup.is_some() { vp.with_inner_size([600.0, 720.0]).with_min_inner_size([520.0, 400.0]) } else { vp.with_inner_size(WIN).with_min_inner_size([980.0, 640.0]).with_decorations(false) };
    if let Some(i) = icon {
        vp = vp.with_icon(i);
    }
    let opts = eframe::NativeOptions { viewport: vp, centered: true, ..Default::default() };
    eframe::run_native("VASU+", opts, Box::new(move |cc| {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        setup_fonts(&cc.egui_ctx);
        let screen = match setup {
            Some(mut s) => {
                if !first {
                    // путь уже выбран раньше, моды устарели: сразу распаковываем
                    s.start(&cc.egui_ctx);
                }
                Screen::Setup(s)
            }
            None => Screen::Main(Box::new(app::Main::new(&cc.egui_ctx))),
        };
        Ok(Box::new(App(screen)))
    }))
}
