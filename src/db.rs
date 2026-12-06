//! «База модов» (каталог GameBanana) и «Установленные» (свои моды из .vpk/.zip).
use crate::app::{msg_err, msg_info, msg_yes, Main};
use crate::engine;
use crate::mods::{self, Store};
use crate::ui::*;
use crate::{audio, browse, win};
use egui::{CornerRadius, Sense, Ui, Vec2};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};

pub struct Db {
    kind: String,
    cat: String,
    heroes: BTreeSet<i64>,
    sort: String,
    q: String,
    adult: bool,
    view: String,
    page: i64,
    gen: u64,
    recs: Vec<(Value, String)>,
    total: i64,
    info: String,
    started: bool,
    thumbs: HashMap<String, Option<String>>,
    /// ключ мода -> подпись на кнопке, пока идёт установка
    busy: HashMap<String, String>,
    /// выбор файла: (вид, id, название, файлы)
    pick: Option<(String, i64, String, Vec<(String, u64, String)>)>,
}

impl Default for Db {
    fn default() -> Db {
        // превью каталога каждый запуск заново, чтобы папка не росла
        let _ = std::fs::remove_dir_all(format!("{}/gbthumb", engine::data()));
        Db { kind: "Mod".into(), cat: "0".into(), heroes: BTreeSet::new(), sort: browse::SORTS[0].0.into(), q: String::new(), adult: false, view: "tiles".into(),
            page: 0, gen: 0, recs: vec![], total: 0, info: String::new(), started: false, thumbs: HashMap::new(), busy: HashMap::new(), pick: None }
    }
}

fn row(ui: &mut Ui, label: &str, f: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(90.0, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.set_min_width(90.0); ui.label(t(label, 13.0, MUT)); });
        ui.vertical(f);
    });
    ui.add_space(3.0);
}

fn go(m: &mut Main) {
    let d = &mut m.db;
    d.gen += 1;
    d.page = 0;
    d.recs.clear();
    d.total = 0;
    load(m);
}

fn load(m: &mut Main) {
    let d = &mut m.db;
    d.page += 1;
    d.info = "Загрузка…".into();
    let (kind, cat, heroes, q, sort, page, adult, gen) =
        (d.kind.clone(), d.cat.parse::<i64>().unwrap_or(0), d.heroes.iter().copied().collect::<Vec<_>>(), d.q.trim().to_string(), d.sort.clone(), d.page, d.adult, d.gen);
    let (tx, ctx) = (m.tx.clone(), m.ctx.clone());
    std::thread::spawn(move || {
        let r = browse::search(&kind, cat, &heroes, &q, &sort, page, 12, adult);
        Main::post(&tx, &ctx, move |m| {
            let d = &mut m.db;
            if gen != d.gen {
                return;
            }
            match r {
                Ok((recs, total)) => {
                    let empty = recs.is_empty() && d.recs.is_empty();
                    d.recs.extend(recs.into_iter().map(|r| (r, kind.clone())));
                    d.total = total;
                    d.info = format!("Найдено: {total}{}", if empty { " — ничего не подошло" } else { "" });
                }
                Err(e) => d.info = format!("Не удалось загрузить каталог: {e}"),
            }
        });
    });
}

fn thumb(m: &mut Main, r: &Value, kind: &str) -> Option<String> {
    let rid = r["_idRow"].as_i64().unwrap_or(0);
    let key = format!("{kind}{rid}");
    if let Some(p) = m.db.thumbs.get(&key) {
        return p.clone();
    }
    m.db.thumbs.insert(key.clone(), None);
    let (tx, ctx, r) = (m.tx.clone(), m.ctx.clone(), r.clone());
    std::thread::spawn(move || {
        let dst = format!("{}/gbthumb/{key}.jpg", engine::data());
        let _ = std::fs::create_dir_all(format!("{}/gbthumb", engine::data()));
        if std::path::Path::new(&dst).is_file() || browse::thumb(&r, &dst).unwrap_or(false) {
            Main::post(&tx, &ctx, move |m| {
                m.db.thumbs.insert(key, Some(dst));
            });
        }
    });
    None
}

fn listen_url(m: &Main, url: String) {
    let (tx, ctx) = (m.tx.clone(), m.ctx.clone());
    std::thread::spawn(move || {
        let kind = if url.to_lowercase().ends_with(".mp3") { "mp3" } else { "wav" };
        if let Err(e) = browse::get(&url).and_then(|d| audio::play_raw(kind, &d)) {
            Main::post(&tx, &ctx, move |m| m.log(format!("не удалось проиграть превью: {e}")));
        }
    });
}

fn fail(m: &mut Main, key: &str, name: &str, msg: &str) {
    m.db.busy.remove(key);
    msg_err(&format!("«{name}»: {msg}"));
}

fn install(m: &mut Main, kind: String, rid: i64, name: String) {
    let key = format!("{kind}/{rid}");
    if m.db.busy.contains_key(&key) {
        return;
    }
    m.db.busy.insert(key.clone(), "Ищу файл…".into());
    let (tx, ctx) = (m.tx.clone(), m.ctx.clone());
    std::thread::spawn(move || {
        let r = browse::files(&kind, rid);
        Main::post(&tx, &ctx, move |m| match r {
            Err(e) => fail(m, &key, &name, &format!("сайт не ответил: {e}")),
            Ok(fl) => {
                let ok: Vec<_> = fl.into_iter().filter(|f| { let l = f.0.to_lowercase(); l.ends_with(".zip") || l.ends_with(".vpk") }).collect();
                match ok.len() {
                    0 => fail(m, &key, &name, "в моде нет файла .zip или .vpk (другие форматы не поддерживаются)"),
                    1 => download(m, kind, rid, name, ok.into_iter().next().unwrap()),
                    _ => m.db.pick = Some((kind, rid, name, ok)),
                }
            }
        });
    });
}

fn download(m: &mut Main, kind: String, rid: i64, name: String, f: (String, u64, String)) {
    let key = format!("{kind}/{rid}");
    m.db.busy.insert(key.clone(), "Скачиваю 0%".into());
    let (tx, ctx) = (m.tx.clone(), m.ctx.clone());
    std::thread::spawn(move || {
        let tmp = format!("{}/dl", engine::data());
        let _ = std::fs::create_dir_all(&tmp);
        let safe: String = f.0.chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect();
        let dst = format!("{tmp}/{safe}");
        let mut last = -1i64;
        let r = browse::download(&f.2, &dst, &mut |n, t| {
            let p = if t > 0 { (100 * n / t) as i64 } else { 0 };
            if p != last {
                last = p;
                let k = key.clone();
                Main::post(&tx, &ctx, move |m| {
                    m.db.busy.insert(k, format!("Скачиваю {p}%"));
                });
            }
        });
        // превью для «Установленных»
        let shot = {
            let d = format!("{}/gbimg", engine::data());
            let _ = std::fs::create_dir_all(&d);
            let fname = format!("{kind}_{rid}.jpg");
            browse::shot(&kind, rid, &format!("{d}/{fname}")).ok().map(|_| fname)
        };
        Main::post(&tx, &ctx, move |m| {
            if let Err(e) = r {
                let _ = std::fs::remove_file(&dst);
                return fail(m, &key, &name, &format!("не скачалось: {e}"));
            }
            let (addons, owned, store) = (m.eng.addons.clone(), m.eng.owned(), m.eng.store());
            let res = store.add_file(m.eng.items_mut(), &dst, &addons, &owned);
            let _ = std::fs::remove_file(&dst);
            match res {
                Err(e) => fail(m, &key, &name, &e),
                Ok(list) => {
                    for e in list {
                        let id = mods::s(&e, "id").to_string();
                        if let Some(x) = m.eng.items_mut().iter_mut().find(|x| mods::s(x, "id") == id) {
                            x["gb"] = key.clone().into();
                            x["enabled"] = true.into();
                            x["shot"] = shot.clone().into();
                        }
                        m.log(format!("из базы: {} ({}), будет в pak{:02}", mods::s(&e, "name"), mods::s(&e, "kind"), mods::slot(&e)));
                    }
                    m.db.busy.remove(&key);
                    m.mods_changed();
                }
            }
        });
    });
}

fn hero_cell(ui: &mut Ui, hid: i64, name: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(64.0, 74.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r.shrink(1.0), CornerRadius::same(10), if on { ACC } else { CARD2 });
    let ic = format!("{}/heroes/{hid}.png", engine::lib());
    let img = egui::Rect::from_center_size(egui::pos2(r.center().x, r.top() + 5.0 + 21.5), Vec2::splat(43.0));
    egui::Image::new(format!("file:///{ic}")).paint_at(ui, img);
    let size = if name.chars().count() > 9 { 9.5 } else { 11.0 };
    ui.painter().text(egui::pos2(r.center().x, r.top() + 64.0), egui::Align2::CENTER_CENTER, name, if on { bold(size) } else { font(size) }, if on { ONACC } else { TXT });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn tab_db(m: &mut Main, ui: &mut Ui) {
    m.banner(ui, "База модов", "Каталог GameBanana для Deadlock. Выберите тип, категорию и героя, нажмите «Установить»: мод скачается, \
включится в «Мои моды» и попадёт в игру после «Применить».");
    if !m.db.started {
        m.db.started = true;
        go(m);
    }
    let mut again = false;
    ui.add_space(10.0);
    egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(14)).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let d = &mut m.db;
        row(ui, "Поиск", |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut d.q).desired_width(300.0).font(font(15.0)).margin(egui::Margin::symmetric(6, 6)));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    again = true;
                }
                if pill_btn(ui, "Найти", ACC, ONACC, 14.0, Vec2::new(16.0, 5.0)).clicked() {
                    again = true;
                }
                if ui.checkbox(&mut d.adult, t("Показывать 18+", 13.0, MUT)).changed() {
                    again = true;
                }
            });
        });
        row(ui, "Герой", |ui| {
            ui.horizontal(|ui| {
                let names: Vec<&str> = browse::HEROES.iter().filter(|h| d.heroes.contains(&h.0)).map(|h| h.1).collect();
                if names.is_empty() {
                    ui.label(t("Все герои (нажмите на иконки, можно несколько)", 13.0, MUT));
                } else {
                    ui.label(t(format!("Герои: {}", names.join(", ")), 13.0, ACCT));
                }
                if btn(ui, "Сбросить").clicked() && !d.heroes.is_empty() {
                    d.heroes.clear();
                    again = true;
                }
            });
            ui.add_space(4.0);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (hid, name) in browse::HEROES {
                        if hero_cell(ui, *hid, name, d.heroes.contains(hid)) {
                            if !d.heroes.remove(hid) {
                                d.heroes.insert(*hid);
                            }
                            again = true;
                        }
                    }
                });
            });
            ui.label(t("У скинов и «Все» фильтр по герою точный; в звуках и других разделах идёт поиск по имени героя", 12.0, MUT));
        });
        row(ui, "Тип", |ui| {
            if seg(ui, &mut d.kind, &[("Mod", "Моды и скины"), ("Sound", "Звуки")]) {
                d.cat = "0".into();
                again = true;
            }
        });
        row(ui, "Категория", |ui| {
            let cats = if d.kind == "Mod" { browse::MOD_CATS } else { browse::SOUND_CATS };
            let ids: Vec<String> = cats.iter().map(|c| c.0.to_string()).collect();
            let opts: Vec<(&str, &str)> = cats.iter().zip(&ids).map(|(c, i)| (i.as_str(), c.1)).collect();
            again |= seg(ui, &mut d.cat, &opts);
        });
        row(ui, "Сортировка", |ui| again |= seg(ui, &mut d.sort, browse::SORTS));
        row(ui, "Вид", |ui| {
            seg(ui, &mut d.view, &[("tiles", "▦ Плитки"), ("list", "☰ Список")]);
        });
    });
    if again {
        go(m);
    }
    ui.add_space(4.0);
    ui.label(t(m.db.info.clone(), 13.0, MUT));
    let recs = m.db.recs.clone();
    let tiles = m.db.view == "tiles";
    let n = if tiles { ((ui.available_width() / 262.0) as usize).max(1) } else { 1 };
    for chunk in recs.chunks(n) {
        ui.columns(n, |cols| {
            for (i, (r, kind)) in chunk.iter().enumerate() {
                db_card(m, &mut cols[i], r, kind, tiles);
            }
        });
    }
    if !recs.is_empty() && (recs.len() as i64) < m.db.total {
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            if pill_btn(ui, "Показать ещё", CARD2, TXT, 15.0, Vec2::new(20.0, 7.0)).clicked() {
                load(m);
            }
        });
    }
    pick_window(m, ui.ctx());
}

fn db_card(m: &mut Main, ui: &mut Ui, r: &Value, kind: &str, tile: bool) {
    let rid = r["_idRow"].as_i64().unwrap_or(0);
    let name = r["_sName"].as_str().unwrap_or("?").to_string();
    let key = format!("{kind}/{rid}");
    let pic = thumb(m, r, kind);
    let have = m.eng.items().iter().any(|e| mods::s(e, "gb") == key);
    egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(14)).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let body = |ui: &mut Ui| {
            let size = Vec2::new(230.0, 130.0);
            match &pic {
                Some(p) => { ui.add(egui::Image::new(format!("file:///{p}")).fit_to_exact_size(size).corner_radius(12)); }
                None => {
                    let (rc, _) = ui.allocate_exact_size(size, Sense::hover());
                    ui.painter().rect_filled(rc, CornerRadius::same(12), CARD2);
                }
            }
        };
        let text = |m: &mut Main, ui: &mut Ui| {
            ui.add(egui::Label::new(tb(&name, 16.0, TXT)).wrap());
            let by = r["_aSubmitter"]["_sName"].as_str().unwrap_or("");
            let cat = r["_aRootCategory"]["_sName"].as_str().unwrap_or("");
            let mut meta = vec![];
            if !by.is_empty() { meta.push(format!("автор {by}")); }
            if !cat.is_empty() { meta.push(cat.to_string()); }
            if let Some(v) = r["_nViewCount"].as_i64() { meta.push(format!("просмотров {v}")); }
            if let Some(v) = r["_nLikeCount"].as_i64() { meta.push(format!("♥ {v}")); }
            wrap(ui, meta.join("  ·  "), 13.0, MUT);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let (label, fill) = match m.db.busy.get(&key) {
                    Some(s) => (s.clone(), CARD2),
                    None if have => ("Установлено ✓".into(), CARD2),
                    None => ("Установить".into(), ACC),
                };
                if pill_btn(ui, &label, fill, ONACC, 14.0, Vec2::new(if tile { 12.0 } else { 18.0 }, 5.0)).clicked() && !have {
                    install(m, kind.to_string(), rid, name.clone());
                }
                if let Some(au) = r["_aPreviewMedia"]["_aMetadata"]["_sAudioUrl"].as_str() {
                    if pill_btn(ui, if tile { "▶" } else { "▶ Послушать" }, CARD2, TXT, 14.0, Vec2::new(10.0, 5.0)).clicked() {
                        listen_url(m, au.to_string());
                    }
                }
                if pill_btn(ui, if tile { "↗" } else { "На сайте" }, CARD2, TXT, 14.0, Vec2::new(10.0, 5.0)).clicked() {
                    win::open(r["_sProfileUrl"].as_str().unwrap_or("https://gamebanana.com"));
                }
            });
        };
        if tile {
            body(ui);
            ui.add_space(8.0);
            text(m, ui);
        } else {
            ui.horizontal_top(|ui| {
                body(ui);
                ui.add_space(14.0);
                ui.vertical(|ui| text(m, ui));
            });
        }
    });
}

/// Окно выбора файла, если у мода их несколько.
fn pick_window(m: &mut Main, ctx: &egui::Context) {
    let Some((kind, rid, name, files)) = m.db.pick.clone() else { return };
    let mut open = true;
    let mut chosen = None;
    egui::Window::new("Какой файл поставить?").collapsible(false).resizable(false).open(&mut open).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        ui.label(tb(format!("В «{name}» несколько файлов. Выберите:"), 15.0, TXT));
        ui.add_space(6.0);
        for f in &files {
            if btn(ui, &format!("{}  ({:.1} МБ)", f.0, f.1 as f64 / 1048576.0)).clicked() {
                chosen = Some(f.clone());
            }
        }
    });
    if let Some(f) = chosen {
        m.db.pick = None;
        download(m, kind, rid, name, f);
    } else if !open {
        m.db.pick = None;
        m.db.busy.remove(&format!("{kind}/{rid}"));
    }
}

// ---- «Установленные» ----

pub fn tab_installed(m: &mut Main, ui: &mut Ui) {
    m.banner(ui, "Установленные моды", "Добавьте .vpk или .zip с модом: приложение определит, что это (скин, звук, HUD), найдёт героя, \
даст включать части по отдельности и само разведёт конфликты файлов.");
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if pill_btn(ui, "+ Добавить мод…", ACC, ONACC, 15.0, Vec2::new(16.0, 6.0)).clicked() {
            import_pick(m);
        }
        if pill_btn(ui, "Забрать из addons…", CARD2, TXT, 15.0, Vec2::new(16.0, 6.0)).clicked() {
            import_adopt(m);
        }
        if pill_btn(ui, "Проверить конфликты", CARD2, TXT, 15.0, Vec2::new(16.0, 6.0)).clicked() {
            m.mods_ver += 1;
        }
    });
    let mut af = m.eng.autofix();
    let mut flip = false;
    Card::new("Автоисправление конфликтов", "Если два мода кладут один и тот же файл, игра берёт файл из мода с меньшим номером pak, а второй мод ломается наполовину. \
Автофикс убирает общие файлы из мода с большим номером, чтобы побеждал один мод, а остальное у обоих работало. Выключено: моды ставятся как есть.")
        .show(ui, |ui, r| if r { flip = switch(ui, &mut af) });
    if flip {
        m.eng.state["autofix"] = af.into();
        m.mods_changed();
    }
    if m.eng.items().is_empty() {
        ui.add_space(12.0);
        ui.label(t("Модов пока нет. Нажмите «Добавить мод…».", 15.0, MUT));
        return;
    }
    if m.conf_ver != m.mods_ver {
        m.conf_ver = m.mods_ver;
        m.conf.clear();
        if m.eng.game.is_some() {
            let store = m.eng.store();
            for e in m.eng.items() {
                if mods::enabled(e) {
                    m.conf.insert(mods::s(e, "id").to_string(), store.conflicts(m.eng.items(), e, &m.eng.addons));
                }
            }
        }
    }
    heading(ui, "Список", "Включите нужные и нажмите «Применить» вверху");
    let items = m.eng.items().to_vec();
    for e in &items {
        mod_card(m, ui, e);
    }
}

fn mod_card(m: &mut Main, ui: &mut Ui, e: &Value) {
    let id = mods::s(e, "id").to_string();
    let af = m.eng.autofix();
    let mine: HashSet<&str> = m.eng.items().iter().map(|x| mods::s(x, "name")).collect();
    let mut warn = String::new();
    for (who, n, other) in m.conf.get(&id).cloned().unwrap_or_default() {
        if mine.contains(who.as_str()) {
            warn += &format!("Общие файлы с «{who}»: {n}. {}\n", if !other { "Этот мод сильнее, файлы остаются у него." } else if af { "Автофикс убрал их из этого мода." } else { "Побеждает другой мод." });
        } else {
            warn += &format!("Общие файлы с {who}: {n}. {}\n", if !other { "Этот мод сильнее." } else { "Сильнее чужой мод." });
        }
    }
    let warn = warn.trim().to_string();
    let lib = engine::lib();
    let mut imgs: Vec<String> = e["images"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(|f| format!("{lib}/modimg/{f}")).filter(|p| std::path::Path::new(p).is_file()).collect()).unwrap_or_default();
    if let Some(sh) = e["shot"].as_str() {
        let p = format!("{}/gbimg/{sh}", engine::data());
        if std::path::Path::new(&p).is_file() {
            imgs.insert(0, p);
        }
    }
    imgs.truncate(3);
    let (mut on, mut toggled, mut part, mut delete) = (mods::enabled(e), false, None, false);
    let name = mods::s(e, "name").to_string();
    let note = mods::s(e, "note").to_string();
    Card::new(&name, &note).warn(&warn).badges(vec![(mods::s(e, "kind").to_string(), "acc")]).show(ui, |ui, r| {
        if r {
            toggled = switch(ui, &mut on);
            return;
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Что ставить:", 13.0, MUT));
            for (k, label) in mods::PARTS {
                let n = e["counts"][*k].as_i64().unwrap_or(0);
                if n > 0 {
                    let mut v = e["parts"][*k].as_bool().unwrap_or(true);
                    if chip(ui, &format!("{label} · {n}"), &mut v, 0.0) {
                        part = Some((k.to_string(), v));
                    }
                }
            }
            ui.add_space(10.0);
            if pill_btn(ui, "Удалить", CARD2, BAD, 13.0, Vec2::new(10.0, 4.0)).clicked() {
                delete = true;
            }
        });
        m.pictures(ui, imgs.clone());
        ui.label(t(format!("pak{:02}", mods::slot(e)), 12.0, MUT));
    });
    if toggled {
        let group = mods::s(e, "group").to_string();
        for o in m.eng.items_mut() {
            if mods::s(o, "id") == id {
                o["enabled"] = on.into();
            } else if on && !group.is_empty() && mods::s(o, "group") == group {
                o["enabled"] = false.into();
            }
        }
        m.mods_changed();
    }
    if let Some((k, v)) = part {
        if let Some(o) = m.eng.items_mut().iter_mut().find(|o| mods::s(o, "id") == id) {
            if !o["parts"].is_object() {
                o["parts"] = serde_json::json!({});
            }
            o["parts"][k] = v.into();
        }
        m.mods_changed();
    }
    if delete && msg_yes(&format!("Удалить «{name}» из приложения? При следующем «Применить» файл уберётся из игры.")) {
        let store = m.eng.store();
        store.remove(m.eng.items_mut(), &id);
        m.mods_changed();
    }
}

fn import_pick(m: &mut Main) {
    let Some(files) = rfd::FileDialog::new().set_title(tr("Мод Deadlock")).add_filter(tr("Моды"), &["vpk", "zip"]).add_filter(tr("Все файлы"), &["*"]).pick_files() else { return };
    let (addons, owned, store) = (m.eng.addons.clone(), m.eng.owned(), m.eng.store());
    for f in files {
        let p = f.to_string_lossy().into_owned();
        match store.add_file(m.eng.items_mut(), &p, &addons, &owned) {
            Ok(list) => {
                for e in list {
                    m.log(format!("импорт: {} ({}), будет в pak{:02}", mods::s(&e, "name"), mods::s(&e, "kind"), mods::slot(&e)));
                }
            }
            Err(e) => msg_err(&format!("{}: {e}", f.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default())),
        }
    }
    m.mods_changed();
}

/// Моды в addons не от нас и не от Deadlock Mod Manager: переносим в приложение (оригинал уходит в резервные).
fn import_adopt(m: &mut Main) {
    if m.eng.game.is_none() {
        return;
    }
    let addons = m.eng.addons.clone();
    let mut dmm: HashSet<String> = HashSet::new();
    if let Some(v) = std::fs::read_to_string(format!("{addons}/.dmm.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        if let Some(ms) = v["mods"].as_object() {
            for x in ms.values() {
                for f in x["currentVpks"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    dmm.insert(f.to_string());
                }
            }
        }
    }
    let owned = m.eng.owned();
    let own: HashSet<String> = owned.keys().filter_map(|k| k.parse::<i64>().ok()).map(|k| format!("pak{k:02}_dir.vpk")).collect();
    let base = regex::Regex::new(r"^pak0[1-4]_").unwrap();
    let mut cand: Vec<String> = std::fs::read_dir(&addons).map(|rd| rd.flatten().filter_map(|d| d.file_name().into_string().ok()).collect()).unwrap_or_default();
    cand.retain(|f| f.ends_with("_dir.vpk") && !own.contains(f) && !dmm.contains(f) && !base.is_match(f));
    cand.sort();
    if cand.is_empty() {
        msg_info("Чужих модов вне Deadlock Mod Manager в addons нет.");
        return;
    }
    let store: &Store = m.eng.store();
    for f in cand {
        if !msg_yes(&format!("Перенести «{f}» в приложение?\nФайл уберётся из addons (копия в резервных), дальше ставится галочкой здесь.")) {
            continue;
        }
        let src = format!("{addons}/{f}");
        let name = f[..f.len() - 8].to_string();
        let r = store.add_vpk(m.eng.items_mut(), &src, &name, &addons, &owned, true, "").and_then(|e| {
            let bak = format!("{}/backup/adopted", engine::data());
            std::fs::create_dir_all(&bak).map_err(|x| x.to_string())?;
            std::fs::rename(&src, format!("{bak}/{f}")).or_else(|_| std::fs::copy(&src, format!("{bak}/{f}")).and_then(|_| std::fs::remove_file(&src))).map_err(|x| x.to_string())?;
            Ok(e)
        });
        match r {
            Ok(e) => m.log(format!("перенёс {f} -> pak{:02}", mods::slot(&e))),
            Err(x) => msg_err(&format!("{f}: {x}")),
        }
    }
    m.mods_changed();
}
