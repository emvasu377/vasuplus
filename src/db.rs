//! «База модов» (каталог GameBanana) и «Установленные» (свои моды из .vpk/.zip).
use crate::app::{msg_err, msg_info, Main};
use crate::engine;
use crate::mods::{self, Store};
use crate::ui::*;
use crate::{audio, browse, win};
use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, Sense, Ui, Vec2};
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
    /// выбор файлов: (вид, id, название, файлы, отмеченные)
    pick: Option<(String, i64, String, Vec<(String, u64, String)>, Vec<bool>)>,
    /// открытая страница мода
    open: Option<ModPage>,
    /// для каких модов уже спрашивали название страницы
    titled: HashSet<String>,
}

struct ModPage {
    kind: String,
    rid: i64,
    name: String,
    info: Option<Result<Value, String>>,
    images: Vec<String>,
    /// перевод описания и выбор «показать оригинал»
    ru: Option<Result<String, String>>,
    original: bool,
    /// вкладка, на которой страницу открыли
    tab: usize,
}

impl Db {
    pub fn page_open(&self, tab: usize) -> bool {
        self.open.as_ref().is_some_and(|p| p.tab == tab)
    }
}

impl Default for Db {
    fn default() -> Db {
        // превью каталога каждый запуск заново, чтобы папка не росла
        let _ = std::fs::remove_dir_all(format!("{}/gbthumb", engine::data()));
        Db { kind: "Mod".into(), cat: "0".into(), heroes: BTreeSet::new(), sort: browse::SORTS[0].0.into(), q: String::new(), adult: false, view: "tiles".into(),
            page: 0, gen: 0, recs: vec![], total: 0, info: String::new(), started: false, thumbs: HashMap::new(), busy: HashMap::new(), pick: None, open: None, titled: HashSet::new() }
    }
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
                Err(e) => {
                    d.page -= 1; // «Показать ещё» после ошибки не должно пропускать страницу
                    d.info = if e.to_string().contains("429") {
                        "GameBanana временно ограничил запросы. Подождите несколько минут и нажмите «Обновить».".into()
                    } else {
                        format!("Не удалось загрузить каталог: {e}")
                    };
                }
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

/// Имя файла, безопасное для диска; по его основе называется добавленный мод.
fn safe_name(f: &str) -> String {
    f.chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn installed_ids(m: &Main, key: &str, file: &str) -> Vec<String> {
    let safe = safe_name(file);
    let stem = std::path::Path::new(&safe).file_stem().and_then(|x| x.to_str()).unwrap_or_default();
    m.eng.items().iter().filter(|e| mods::s(e, "gb") == key && (mods::s(e, "gbfile") == file || mods::s(e, "name") == stem))
        .map(|e| mods::s(e, "id").to_string()).collect()
}

fn installed(m: &Main, key: &str, file: &str) -> bool {
    !installed_ids(m, key, file).is_empty()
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
                let ok: Vec<_> = fl.into_iter().filter(|f| { let l = f.0.to_lowercase(); l.ends_with(".zip") || l.ends_with(".vpk") || l.ends_with(".rar") || l.ends_with(".7z") }).collect();
                match ok.len() {
                    0 => fail(m, &key, &name, "в моде нет файла .vpk, .zip, .rar или .7z (другие форматы не поддерживаются)"),
                    1 if m.eng.items().iter().any(|e| mods::s(e, "gb") == key) => {
                        m.db.busy.remove(&key);
                    }
                    1 => download(m, kind, rid, name, ok, vec![]),
                    n => {
                        m.db.busy.remove(&key);
                        m.db.pick = Some((kind, rid, name, ok, vec![false; n]));
                    }
                }
            }
        });
    });
}

/// Моды, отмеченные при первой установке, включаются; остальные из списка остаются выключенными. В игру всё уходит по «Применить».
pub fn install_extras(m: &mut Main, names: Vec<String>) {
    for e in m.eng.items_mut() {
        let title = match mods::s(e, "title") { "" => mods::s(e, "name"), x => x };
        if let Some(x) = engine::EXTRAS.iter().find(|x| **x == title) {
            let on = names.iter().any(|n| n == x);
            e["enabled"] = on.into();
        }
    }
    m.mods_changed();
    if !names.is_empty() {
        msg_info("Ваши моды готовы. Закройте Deadlock и нажмите «Применить», чтобы они попали в игру.");
    }
}
/// Качает файлы по очереди; done — id уже добавленных, в игру всё применяется после последнего.
fn download(m: &mut Main, kind: String, rid: i64, name: String, mut rest: Vec<(String, u64, String)>, mut done: Vec<String>) {
    if rest.is_empty() {
        return;
    }
    let f = rest.remove(0);
    let key = format!("{kind}/{rid}");
    m.db.busy.insert(key.clone(), "Скачиваю 0%".into());
    let (tx, ctx) = (m.tx.clone(), m.ctx.clone());
    std::thread::spawn(move || {
        let tmp = format!("{}/dl", engine::data());
        let _ = std::fs::create_dir_all(&tmp);
        let safe = safe_name(&f.0);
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
                    done.extend(list.iter().map(|e| mods::s(e, "id").to_string()));
                    for e in list {
                        let id = mods::s(&e, "id").to_string();
                        if let Some(x) = m.eng.items_mut().iter_mut().find(|x| mods::s(x, "id") == id) {
                            x["gb"] = key.clone().into();
                            x["gbfile"] = f.0.clone().into();
                            x["enabled"] = true.into();
                            x["shot"] = shot.clone().into();
                        }
                        m.log(format!("из базы: {} ({}), будет в pak{:02}", mods::s(&e, "name"), mods::s(&e, "kind"), mods::slot(&e)));
                    }
                    m.db.busy.remove(&key);
                    if !rest.is_empty() {
                        download(m, kind, rid, name, rest, done);
                    } else {
                        warn_problems(m, &done);
                        m.apply_mods();
                    }
                }
            }
        });
    });
}

/// Добавление мода файлом, забор из addons и автоисправление конфликтов.
fn mod_tools(m: &mut Main, ui: &mut Ui) {
    heading(ui, "Свои файлы и конфликты", "Добавьте .vpk, .zip, .rar или .7z: приложение определит, что это (скин, звук, HUD), найдёт героя, даст включать части по отдельности и разведёт конфликты файлов. Скачанные из библиотеки попадают в «Мои моды».");
    ui.add_space(6.0);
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
        m.apply_mods();
    }
}

/// Кнопка с выпадающим списком; список закрывается щелчком мимо.
fn dropdown(ui: &mut Ui, label: egui::Button<'_>, width: f32, body: impl FnOnce(&mut Ui)) {
    let r = ui.add(label.corner_radius(CornerRadius::same(8)).min_size(Vec2::new(0.0, 30.0)));
    egui::Popup::from_toggle_button_response(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_width(width);
        body(ui);
    });
}

fn pick_label(text: &str, active: bool) -> egui::Button<'_> {
    egui::Button::new(t(format!("{text}  ⏷"), 13.5, if active { ACCT } else { TXT })).fill(CARD2)
}

fn hero_icon(hid: i64) -> egui::Image<'static> {
    egui::Image::new(format!("file:///{}/heroes/{hid}.png", engine::lib())).fit_to_exact_size(Vec2::splat(20.0))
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

/// Строка фильтров: поиск, тип, герои, категория, прочее, сортировка. Возвращает «искать заново».
fn toolbar(d: &mut Db, ui: &mut Ui) -> bool {
    let mut again = false;
    ui.horizontal_wrapped(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut d.q).hint_text(t("Поиск модов…", 13.5, MUT)).desired_width(220.0).font(font(14.0)).margin(egui::Margin::symmetric(8, 7)));
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            again = true;
        }
        if seg(ui, &mut d.kind, &[("Mod", "Моды и скины"), ("Sound", "Звуки")]) {
            d.cat = "0".into();
            again = true;
        }

        let chosen: Vec<(i64, &str)> = browse::HEROES.iter().filter(|h| d.heroes.contains(&h.0)).map(|h| (h.0, h.1)).collect();
        let label = match chosen.as_slice() {
            [] => pick_label("Все герои", false),
            [(hid, name), rest @ ..] => {
                let more = if rest.is_empty() { String::new() } else { format!(" +{}", rest.len()) };
                egui::Button::new((hero_icon(*hid), t(format!("{name}{more}  ⏷"), 13.5, ACCT))).fill(CARD2)
            }
        };
        // 5 плиток по 64 с отступом 4 и место под полосу прокрутки
        dropdown(ui, label, 352.0, |ui| {
            let id = ui.id().with("hero_q");
            let mut q: String = ui.data(|x| x.get_temp(id)).unwrap_or_default();
            ui.add(egui::TextEdit::singleline(&mut q).hint_text(t("Поиск героя…", 13.0, MUT)).desired_width(f32::INFINITY));
            if !d.heroes.is_empty() && btn(ui, "Сбросить").clicked() {
                d.heroes.clear();
                again = true;
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                ui.set_width(340.0);
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                ui.horizontal_wrapped(|ui| {
                    let low = q.to_lowercase();
                    for (hid, name) in browse::HEROES.iter().filter(|h| h.1.to_lowercase().contains(&low)) {
                        if hero_cell(ui, *hid, name, d.heroes.contains(hid)) {
                            if !d.heroes.remove(hid) {
                                d.heroes.insert(*hid);
                            }
                            again = true;
                        }
                    }
                });
            });
            ui.data_mut(|x| x.insert_temp(id, q));
        });

        let cats = if d.kind == "Mod" { browse::MOD_CATS } else { browse::SOUND_CATS };
        let cur = cats.iter().find(|c| c.0.to_string() == d.cat && c.0 != 0).map(|c| c.1);
        dropdown(ui, pick_label(cur.unwrap_or("Все категории"), cur.is_some()), 170.0, |ui| {
            for (id, name) in cats {
                let id = id.to_string();
                if ui.selectable_label(d.cat == id, t(*name, 13.5, TXT)).clicked() {
                    d.cat = id;
                    again = true;
                    ui.close();
                }
            }
        });

        dropdown(ui, pick_label("Фильтры", d.adult), 200.0, |ui| {
            if ui.checkbox(&mut d.adult, t("Показывать 18+", 13.5, TXT)).changed() {
                again = true;
            }
            ui.separator();
            ui.label(t("Вид", 12.0, MUT));
            seg(ui, &mut d.view, &[("tiles", "▦ Плитки"), ("list", "☰ Список")]);
        });

        let sort = browse::SORTS.iter().find(|x| x.0 == d.sort).map_or("Сортировка", |x| x.1);
        dropdown(ui, pick_label(sort, false), 170.0, |ui| {
            for (id, name) in browse::SORTS {
                if ui.selectable_label(d.sort == *id, t(*name, 13.5, TXT)).clicked() {
                    d.sort = id.to_string();
                    again = true;
                    ui.close();
                }
            }
        });
    });
    again
}

/// Панель фильтров ушла вверх: её короткая копия прилипает к верху списка. Рисуется после карточек, поэтому лежит поверх них.
fn sticky(m: &mut Main, ui: &mut Ui, panel: egui::Rect) -> bool {
    let mut again = false;
    let top = ui.clip_rect().top();
    let id = egui::Id::new("vasu_sticky_h");
    let h = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(52.0);
    let area = egui::Rect::from_min_size(egui::pos2(panel.left(), top), Vec2::new(panel.width(), h));
    // щелчки по фону полосы не должны доставаться карточкам под ней
    ui.interact(area, id.with("block"), Sense::click_and_drag());
    let mut c = ui.new_child(egui::UiBuilder::new().id_salt("sticky").max_rect(area).layout(Layout::top_down(Align::Min)));
    let used = egui::Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0, CARD2)).corner_radius(CornerRadius::same(14)).inner_margin(10).show(&mut c, |ui| {
        ui.set_width(ui.available_width());
        again |= toolbar(&mut m.db, ui);
    }).response.rect.height();
    ui.ctx().data_mut(|d| d.insert_temp(id, used));
    again
}

fn open_page(m: &mut Main, kind: String, rid: i64, name: String) {
    m.db.open = Some(ModPage { kind: kind.clone(), rid, name, info: None, images: vec![], ru: None, original: false, tab: m.tab });
    let (tx, ctx) = (m.tx.clone(), m.ctx.clone());
    std::thread::spawn(move || {
        let info = browse::profile(&kind, rid);
        let images = info.as_ref().ok().and_then(|p| p["_aPreviewMedia"]["_aImages"].as_array().cloned()).unwrap_or_default();
        let text = info.as_ref().map(description).unwrap_or_default();
        let (k, r) = (kind.clone(), info);
        Main::post(&tx, &ctx, move |m| {
            if let Ok(v) = &r {
                set_title(m, &format!("{k}/{rid}"), v["_sName"].as_str().unwrap_or_default());
            }
            if let Some(p) = m.db.open.as_mut().filter(|p| p.rid == rid && p.kind == k) {
                p.info = Some(r);
            }
        });
        if !crate::i18n::en() && !text.is_empty() {
            // перевод идёт рядом с картинками, чтобы не задерживать их
            let (tx, ctx, k) = (tx.clone(), ctx.clone(), kind.clone());
            std::thread::spawn(move || {
                let ru = browse::to_russian(&text);
                Main::post(&tx, &ctx, move |m| {
                    if let Some(p) = m.db.open.as_mut().filter(|p| p.rid == rid && p.kind == k) {
                        p.ru = Some(ru);
                    }
                });
            });
        }
        let dir = format!("{}/gbthumb", engine::data());
        let _ = std::fs::create_dir_all(&dir);
        for (i, im) in images.iter().take(6).enumerate() {
            let path = format!("{dir}/page_{kind}_{rid}_{i}.jpg");
            let url = format!("{}/{}", im["_sBaseUrl"].as_str().unwrap_or(""), im["_sFile"].as_str().unwrap_or(""));
            if !std::path::Path::new(&path).is_file() && browse::get(&url).ok().and_then(|b| std::fs::write(&path, b).ok()).is_none() {
                continue;
            }
            let k = kind.clone();
            Main::post(&tx, &ctx, move |m| {
                if let Some(p) = m.db.open.as_mut().filter(|p| p.rid == rid && p.kind == k && !p.images.contains(&path)) {
                    p.images.push(path);
                }
            });
        }
    });
}

fn set_title(m: &mut Main, key: &str, title: &str) {
    let mut changed = false;
    for e in m.eng.items_mut().iter_mut().filter(|e| mods::s(e, "gb") == key && mods::s(e, "title") != title && !title.is_empty()) {
        e["title"] = title.into();
        changed = true;
    }
    if changed {
        m.eng.save();
    }
}

/// У модов, скачанных раньше, названия страницы нет: спрашиваем один раз за запуск.
fn fetch_title(m: &mut Main, key: &str) {
    if !m.db.titled.insert(key.to_string()) {
        return;
    }
    let Some((kind, rid)) = gb_ref(key) else { return };
    let (tx, ctx, key) = (m.tx.clone(), m.ctx.clone(), key.to_string());
    std::thread::spawn(move || {
        if let Ok(v) = browse::profile(&kind, rid) {
            let title = v["_sName"].as_str().unwrap_or_default().to_string();
            Main::post(&tx, &ctx, move |m| set_title(m, &key, &title));
        }
    });
}

/// "Mod/123" -> ("Mod", 123)
fn gb_ref(key: &str) -> Option<(String, i64)> {
    let (k, r) = key.split_once('/')?;
    Some((k.to_string(), r.parse().ok()?))
}

fn stat(ui: &mut Ui, label: &str, value: String) {
    egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.label(t(label, 11.5, MUT));
            ui.label(tb(value, 14.0, TXT));
        });
    });
}

fn description(v: &Value) -> String {
    [v["_sDescription"].as_str(), v["_sText"].as_str()].into_iter().flatten().map(browse::plain).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// Заголовки крупнее, пункты с отступом, абзацы раздельно.
fn rich_text(ui: &mut Ui, text: &str) {
    let line = |s: &str, size: f32| egui::RichText::new(s).font(font(size)).color(TXT).line_height(Some(size * 1.5));
    for l in text.lines() {
        let (mark, body) = browse::mark(l.trim());
        if body.is_empty() {
            ui.add_space(8.0);
        } else if mark == "# " || (mark.is_empty() && body.ends_with(':') && body.chars().count() < 60) {
            ui.add_space(6.0);
            ui.add(egui::Label::new(egui::RichText::new(body).font(bold(21.0)).color(ACCT)).wrap());
        } else if mark == "• " {
            ui.horizontal_top(|ui| {
                ui.add_space(10.0);
                ui.label(egui::RichText::new("•").font(bold(18.0)).color(ACC));
                ui.add(egui::Label::new(line(body, 18.0)).wrap());
            });
        } else {
            ui.add(egui::Label::new(line(body, 18.0)).wrap());
        }
    }
}

fn ago(ts: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    match (now - ts).max(0) / 86400 {
        0 => "сегодня".into(),
        d @ 1..=60 => format!("{d} дн. назад"),
        d @ 61..=730 => format!("{} мес. назад", d / 30),
        d => format!("{} г. назад", d / 365),
    }
}

/// Страница мода на месте списка (между боковым меню и шапкой); прокрутка списка сохраняется.
pub fn page_view(m: &mut Main, ui: &mut Ui) {
    let Some(p) = &m.db.open else { return };
    let (kind, rid, name, info, images) = (p.kind.clone(), p.rid, p.name.clone(), p.info.clone(), p.images.clone());
    let key = format!("{kind}/{rid}");
    let (ru, mut original) = (p.ru.clone(), p.original);
    let mut close = false;
    let mut get = None;
    let mut del: Vec<String> = vec![];
    ui.add_space(10.0);
    let esc = ui.ctx().memory(|x| x.top_modal_layer().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if pill_btn(ui, "← Назад", CARD2, TXT, 14.0, Vec2::new(16.0, 6.0)).clicked() || esc {
        close = true;
    }
    ui.add_space(8.0);
            egui::ScrollArea::vertical().id_salt(rid).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 20.0);
                let title = info.as_ref().and_then(|r| r.as_ref().ok()).and_then(|v| v["_sName"].as_str()).unwrap_or(&name);
                ui.add(egui::Label::new(tb(title, 24.0, TXT)).wrap());
                let mine: Vec<Value> = m.eng.items().iter().filter(|e| mods::s(e, "gb") == key).cloned().collect();
                if !mine.is_empty() {
                    ui.add_space(6.0);
                    ui.label(tb("Установлено у вас", 17.0, TXT));
                    for e in &mine {
                        Frame::new().fill(CARD).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            item_controls(m, ui, e, true);
                        });
                        ui.add_space(4.0);
                    }
                }
                let v = match &info {
                    None => {
                        ui.label(t("Загрузка…", 14.0, MUT));
                        return;
                    }
                    Some(Err(e)) => {
                        if e.to_string().contains("429") {
                            wrap(ui, "Описание пока не загрузить: GameBanana временно ограничил запросы. Откройте мод позже.", 16.0, TXT);
                        } else {
                            wrap(ui, format!("сайт не ответил: {e}"), 14.0, MUT);
                        }
                        return;
                    }
                    Some(Ok(v)) => v,
                };
                if let Some(x) = v["_aCategory"]["_sName"].as_str() {
                    wrap(ui, x, 13.5, MUT);
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(x) = v["_aSubmitter"]["_sName"].as_str() { stat(ui, "Автор", x.to_string()); }
                    for (field, label) in [("_nDownloadCount", "Скачиваний"), ("_nViewCount", "Просмотров"), ("_nLikeCount", "Лайков")] {
                        if let Some(x) = v[field].as_i64() { stat(ui, label, x.to_string()); }
                    }
                    for (field, label) in [("_tsDateAdded", "Опубликован"), ("_tsDateModified", "Изменён")] {
                        if let Some(x) = v[field].as_i64() { stat(ui, label, ago(x)); }
                    }
                });
                ui.add_space(8.0);
                if btn(ui, "На сайте ↗").clicked() {
                    win::open(v["_sProfileUrl"].as_str().unwrap_or("https://gamebanana.com"));
                }
                ui.add_space(12.0);
                ui.label(tb("Файлы", 17.0, TXT));
                let files: Vec<(String, u64, String)> = v["_aFiles"].as_array().into_iter().flatten()
                    .map(|f| (f["_sFile"].as_str().unwrap_or("").to_string(), f["_nFilesize"].as_u64().unwrap_or(0), f["_sDownloadUrl"].as_str().unwrap_or("").to_string()))
                    .collect();
                let supported = |n: &str| [".zip", ".vpk", ".rar", ".7z"].iter().any(|x| n.to_lowercase().ends_with(x));
                let ok: Vec<(String, u64, String)> = files.iter().filter(|f| supported(&f.0)).cloned().collect();
                if let Some(s) = m.db.busy.get(&key) {
                    ui.label(t(s.clone(), 13.0, MUT));
                } else if ok.iter().any(|f| !installed(m, &key, &f.0)) && pill_btn(ui, "Установить", ACC, ONACC, 15.0, Vec2::new(22.0, 6.0)).clicked() {
                    if ok.len() == 1 {
                        get = Some(ok[0].clone());
                    } else {
                        m.db.pick = Some((kind.clone(), rid, title.to_string(), ok.clone(), vec![false; ok.len()]));
                    }
                }
                for file in &files {
                    ui.horizontal(|ui| {
                        if !supported(&file.0) {
                            ui.label(t("формат не поддерживается", 13.0, MUT));
                        } else if installed(m, &key, &file.0) {
                            ui.label(t("Установлено ✓", 13.0, ACCT));
                            if pill_btn(ui, "Удалить", CARD2, TXT, 13.0, Vec2::new(14.0, 4.0)).clicked() {
                                del = installed_ids(m, &key, &file.0);
                            }
                        }
                        ui.label(t(format!("{}  ({:.1} МБ)", file.0, file.1 as f64 / 1048576.0), 13.5, TXT));
                    });
                }
                if !images.is_empty() {
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        for p in &images {
                            shot(ui, p, Vec2::new(336.0, 189.0));
                        }
                    });
                }
                let text = description(v);
                if !text.is_empty() {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.label(tb("Описание", 17.0, TXT));
                        match &ru {
                            Some(Ok(_)) => {
                                if btn(ui, if original { "Показать перевод" } else { "Показать оригинал" }).clicked() {
                                    original = !original;
                                }
                            }
                            Some(Err(_)) => { ui.label(t("перевести не удалось, показан оригинал", 12.5, MUT)); }
                            None if !crate::i18n::en() => { ui.label(t("перевожу…", 12.5, MUT)); }
                            None => {}
                        }
                    });
                    let shown = match &ru {
                        Some(Ok(r)) if !original => r,
                        _ => &text,
                    };
                    egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(12)).inner_margin(16).show(ui, |ui| {
                        ui.set_width(ui.available_width().min(900.0));
                        rich_text(ui, shown);
                    });
                }
            });
    if let Some(p) = &mut m.db.open {
        p.original = original;
    }
    if let Some(f) = get {
        download(m, kind, rid, name, vec![f], vec![]);
    }
    if !del.is_empty() {
        let store = m.eng.store();
        for id in &del {
            store.remove(m.eng.items_mut(), id);
        }
        m.apply_mods();
    }
    pick_window(m, ui.ctx());
    if close {
        m.db.open = None;
    }
}

pub fn tab_db(m: &mut Main, ui: &mut Ui) {
    m.banner(ui, "Моды", "Каталог GameBanana для Deadlock. Выберите тип, категорию и героя, нажмите «Установить»: мод скачается, \
включится в «Мои моды» и попадёт в игру после «Применить».");
    mod_tools(m, ui);
    if !m.db.started {
        m.db.started = true;
        go(m);
    }
    let mut again = false;
    ui.add_space(10.0);
    let panel = egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(14)).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        again |= toolbar(&mut m.db, ui);
    }).response.rect;
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if pill_btn(ui, "⟳ Обновить", CARD2, TXT, 13.0, Vec2::new(12.0, 4.0)).clicked() {
            m.db.thumbs.retain(|_, v| v.is_some()); // не загрузившиеся картинки запросить снова
            again = true;
        }
        ui.label(t(m.db.info.clone(), 13.0, MUT));
    });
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
    if panel.bottom() < ui.clip_rect().top() {
        again |= sticky(m, ui, panel);
    }
    if again {
        go(m);
    }
    pick_window(m, ui.ctx());
}

fn db_card(m: &mut Main, ui: &mut Ui, r: &Value, kind: &str, tile: bool) {
    let rid = r["_idRow"].as_i64().unwrap_or(0);
    let name = r["_sName"].as_str().unwrap_or("?").to_string();
    let key = format!("{kind}/{rid}");
    let pic = thumb(m, r, kind);
    let have = m.eng.items().iter().any(|e| mods::s(e, "gb") == key);
    let tile_resp = ui.scope_builder(egui::UiBuilder::new().id_salt(("card", rid)).sense(Sense::click()), |ui| {
    // выделяемый текст забирал бы щелчок у плитки
    ui.style_mut().interaction.selectable_labels = false;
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
                if pill_btn(ui, &label, fill, ONACC, 14.0, Vec2::new(if tile { 12.0 } else { 18.0 }, 5.0)).clicked() {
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
    }).response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tile_resp.clicked() {
        open_page(m, kind.to_string(), rid, name.clone());
    }
}

/// Окно выбора файлов, если у мода их несколько: можно отметить любые.
fn pick_window(m: &mut Main, ctx: &egui::Context) {
    let Some((kind, rid, name, files, mut on)) = m.db.pick.clone() else { return };
    let key = format!("{kind}/{rid}");
    let have: Vec<bool> = files.iter().map(|f| installed(m, &key, &f.0)).collect();
    let mut open = true;
    let mut go = false;
    egui::Window::new("Какой файл поставить?").collapsible(false).resizable(false).open(&mut open).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        ui.label(tb(format!("В «{name}» несколько файлов. Отметьте нужные:"), 15.0, TXT));
        ui.add_space(6.0);
        for ((f, on), have) in files.iter().zip(&mut on).zip(&have) {
            let mark = if *have { "  ✓" } else { "" };
            let label = t(format!("{}  ({:.1} МБ){mark}", f.0, f.1 as f64 / 1048576.0), 15.0, TXT);
            if ui.add_enabled(!*have, egui::RadioButton::new(*on, label)).clicked() {
                *on = !*on;
            }
        }
        ui.add_space(6.0);
        if pill_btn(ui, "Скачать отмеченные", ACC, ONACC, 14.0, Vec2::new(16.0, 6.0)).clicked() {
            go = on.contains(&true);
        }
    });
    if go {
        m.db.pick = None;
        let chosen = files.into_iter().zip(on).filter(|x| x.1).map(|x| x.0).collect();
        download(m, kind, rid, name, chosen, vec![]);
    } else if !open {
        m.db.pick = None;
    } else if let Some(p) = &mut m.db.pick {
        p.4 = on;
    }
}

// ---- «Установленные» ----

/// Набор VASU+ живёт во вкладке «EMVASU mods» (свои по имени, вшитые чужие по странице GameBanana), остальное в «Мои моды».
const EMVASU: &[&str] = &["EMVASU outlines", "VASU+ Hit Flash"];

fn in_emvasu(e: &Value) -> bool {
    EMVASU.contains(&mods::s(e, "name")) || engine::BUNDLED.iter().any(|b| b.1 == mods::s(e, "gb"))
}

enum Entry {
    Own(&'static str),
    Item(Value),
    Group(String, Vec<Value>),
}

fn group_title(items: &[Value]) -> String {
    let n = mods::s(&items[0], "name");
    n.split(':').next().unwrap_or(n).trim().to_string()
}

fn item_images(e: &Value) -> Vec<String> {
    let lib = engine::lib();
    let mut imgs: Vec<String> = e["images"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(|f| format!("{lib}/modimg/{f}")).filter(|p| std::path::Path::new(p).is_file()).collect()).unwrap_or_default();
    if let Some(sh) = e["shot"].as_str() {
        let p = format!("{}/gbimg/{sh}", engine::data());
        if std::path::Path::new(&p).is_file() {
            imgs.insert(0, p);
        }
    }
    imgs.truncate(3);
    imgs
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n { s.chars().take(n).collect::<String>() + "…" } else { s.to_string() }
}

/// Плитка: картинка, переключатель (если есть), имя, начало описания. Возвращает (открыть, новое значение тумблера).
fn tile(ui: &mut Ui, w: f32, img: Option<&str>, title: &str, text: &str, tag: &str, status: &str, on: Option<bool>, del: bool) -> (bool, Option<bool>, bool) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 268.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(rect, CornerRadius::same(14), if resp.hovered() { hex(0x261e23) } else { CARD });
    let inner = rect.shrink2(Vec2::new(14.0, 12.0));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
    c.set_clip_rect(inner.intersect(ui.clip_rect()));
    match img {
        Some(p) => { c.add(egui::Image::new(format!("file:///{p}")).fit_to_exact_size(Vec2::new(inner.width(), 118.0)).corner_radius(10)); }
        None => {
            let (r, _) = c.allocate_exact_size(Vec2::new(inner.width(), 118.0), Sense::hover());
            c.painter().rect_filled(r, CornerRadius::same(10), CARD2);
            c.painter().text(r.center(), egui::Align2::CENTER_CENTER, icon_for(title), font(34.0), ACCT);
        }
    }
    c.add_space(6.0);
    let (mut newv, mut trash) = (None, false);
    c.horizontal(|ui| {
        let mut v = on.unwrap_or(false);
        if on.is_some() {
            if switch_hint(ui, &mut v, "Включено: после включения мод сразу ставится в игру.\nВыключено: из игры убирается.") {
                newv = Some(v);
            }
        }
        ui.label(tb(status, 12.0, if on == Some(true) || (on.is_none() && !status.starts_with("Выкл")) { ACCT } else { MUT }));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if del {
                trash = pill_btn(ui, "🗑", CARD2, BAD, 13.0, Vec2::new(7.0, 3.0)).on_hover_text(crate::i18n::tr("Удалить мод")).clicked();
            }
            badge(ui, tag, "acc");
        });
    });
    c.add(egui::Label::new(tb(title, 15.0, TXT)).truncate());
    c.add(egui::Label::new(t(short(text, 110), 12.5, MUT)).wrap());
    (resp.clicked() && !trash, newv, trash)
}

/// `emv`: плитки вкладки «EMVASU mods» вместо «Мои моды».
pub fn my_tiles(m: &mut Main, ui: &mut Ui, emv: bool) {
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
    heading(ui, "Моды", "Нажмите на плитку: откроется мод с описанием и настройками. Тумблер на плитке включает мод сразу.");
    let own: &[&str] = if emv { &["vin", "haze", "venator", "violet", "theme", "voice"] } else { &["snow"] };
    let mut entries: Vec<Entry> = own.iter().map(|k| Entry::Own(k)).collect();
    let skip = engine::skipped();
    let mut add: Option<&str> = None;
    for e in m.eng.items().iter().filter(|e| in_emvasu(e) == emv) {
        let gb = mods::s(e, "gb");
        let g = match mods::s(e, "group") {
            "" if !gb.is_empty() => format!("gb:{gb}"),
            g => g.to_string(),
        };
        if !g.is_empty() {
            if let Some(Entry::Group(_, v)) = entries.iter_mut().find(|x| matches!(x, Entry::Group(k, _) if *k == g)) {
                v.push(e.clone());
                continue;
            }
            entries.push(Entry::Group(g, vec![e.clone()]));
        } else {
            entries.push(Entry::Item(e.clone()));
        }
    }
    let cols = ((ui.available_width() / 280.0) as usize).max(1);
    let w = ((ui.available_width() - 12.0 * (cols - 1) as f32 - 4.0) / cols as f32).floor();
    let lib = engine::lib();
    let mut open: Option<String> = None;
    let mut page: Option<(String, String)> = None;
    let mut untitled: Vec<String> = vec![];
    let mut acts: Vec<(String, bool)> = vec![];
    // что просят удалить с плитки: название и id всех файлов
    let mut trash: Option<(String, Vec<String>)> = None;
    egui::Grid::new("mod_tiles").spacing(Vec2::splat(12.0)).show(ui, |ui| {
        for (i, en) in entries.iter().enumerate() {
            match en {
                Entry::Own(k) => {
                    let (title, text, badge, on, img) = match *k {
                        "vin" => ("Виндикта", "Скин Makiatto, винтовка Izanagi's Burden, звуки выстрелов, перезарядки и ульты, прицел.", "Скин + звук + HUD", m.s("vin") != "off", Some(format!("{lib}/modimg/iz_0.jpg"))),
                        "haze" => ("Хейза", "Скин и озвучка Kafka (Honkai Star Rail).", "Скин + звук", m.b("mod.haze") || m.b("mod.haze.voice"), Some(format!("{lib}/modimg/hz_0.jpg"))),
                        "venator" => ("Венатор", "Скин Viscount Quinn, Vampire Venator.", "Скин", m.b("mod.venator"), Some(format!("{lib}/modimg/vn_0.jpg"))),
                        "violet" => ("Виолет", "Tiger Slide Brush: тигр вместо кисти в скольжении.", "Скин", m.b("mod.violet"), Some(format!("{lib}/modimg/vt_0.jpg"))),
                        "snow" => ("No Snowfall", "Убирает падающий снег. Снег на земле остаётся.", "Эффект", m.b("snow.off"), Some(format!("{lib}/modimg/sn_0.jpg"))),
                        "theme" => ("Custom HUD colors", "Свои цвета патронов, дуг стамины и кругов способностей. По умолчанию мягкие розовые.", "HUD", m.b("theme"), Some(format!("{lib}/modimg/theme_1.png"))),
                        _ => ("Голосовые напоминания", "Голос заранее говорит, что скоро появится на карте. Озвучка Deadlock for Dummies.", "Звук", m.b("voice"), None),
                    };
                    let img = img.filter(|p| std::path::Path::new(p).is_file());
                    let missing = skip.iter().any(|s| s == k);
                    let (status, sw) = if missing { ("Не установлен: нажмите", None) } else { (if on { "Включён" } else { "Выключено" }, Some(on)) };
                    let (o, nv, _) = tile(ui, w, img.as_deref(), title, text, badge, status, sw, false);
                    if o && missing { add = Some(k); } else if o { open = Some(format!("own:{k}")); }
                    if let Some(v) = nv { acts.push((format!("own:{k}"), v)); }
                }
                Entry::Item(e) => {
                    let on = mods::enabled(e);
                    let img = item_images(e);
                    let (o, nv, del) = tile(ui, w, img.first().map(|s| s.as_str()), mods::s(e, "name"), mods::s(e, "note"), mods::s(e, "kind"), if on { "Включён" } else { "Выключено" }, Some(on), true);
                    if del { trash = Some((mods::s(e, "name").to_string(), vec![mods::s(e, "id").to_string()])); }
                    if o { open = Some(format!("item:{}", mods::s(e, "id"))); }
                    if let Some(v) = nv { acts.push((format!("item:{}", mods::s(e, "id")), v)); }
                }
                Entry::Group(g, v) if g.starts_with("gb:") => {
                    // одна страница GameBanana: части дополняют друг друга и переключаются вместе
                    let key = &g[3..];
                    let title = match mods::s(&v[0], "title") {
                        "" => {
                            untitled.push(key.to_string());
                            mods::s(&v[0], "name")
                        }
                        x => x,
                    };
                    let on = v.iter().any(mods::enabled);
                    let img = item_images(&v[0]);
                    let kind = if v.len() > 1 { format!("{} файла", v.len()) } else { mods::s(&v[0], "kind").to_string() };
                    let names = v.iter().map(|x| mods::s(x, "name")).collect::<Vec<_>>().join(", ");
                    let (o, nv, del) = tile(ui, w, img.first().map(|s| s.as_str()), title, &names, &kind, if on { "Включён" } else { "Выключено" }, Some(on), true);
                    if del { trash = Some((title.to_string(), v.iter().map(|x| mods::s(x, "id").to_string()).collect())); }
                    if o { page = Some((key.to_string(), title.to_string())); }
                    if let Some(on) = nv { acts.extend(v.iter().map(|x| (format!("item:{}", mods::s(x, "id")), on))); }
                }
                Entry::Group(g, v) => {
                    let title = group_title(v);
                    let act: Vec<&Value> = v.iter().filter(|x| mods::enabled(x)).collect();
                    let status = match act.first() {
                        Some(x) => format!("Включён: {}", mods::s(x, "name").split(':').nth(1).unwrap_or("").trim()),
                        None => "Выключено".to_string(),
                    };
                    let img = item_images(&v[0]);
                    let (o, _, del) = tile(ui, w, img.first().map(|s| s.as_str()), &title, mods::s(&v[0], "note"), &format!("{} варианта", v.len()), &status, None, true);
                    if del { trash = Some((title.clone(), v.iter().map(|x| mods::s(x, "id").to_string()).collect())); }
                    if o { open = Some(format!("grp:{g}")); }
                }
            }
            if i % cols == cols - 1 {
                ui.end_row();
            }
        }
    });
    if let Some((title, ids)) = trash {
        crate::app::ask("Удалить мод", &format!("Удалить «{title}» из приложения? Файл мода сотрётся, из игры он тоже уберётся."), crate::app::Act::Delete(ids));
    }
    if let Some(o) = open {
        m.detail = Some(o);
    }
    if let Some((key, title)) = page {
        if let Some((kind, rid)) = gb_ref(&key) {
            open_page(m, kind, rid, title);
        }
    }
    for key in untitled {
        fetch_title(m, &key);
    }
    if let Some(id) = add.filter(|_| !m.busy) {
        m.busy = true;
        m.status = "Устанавливаю мод…".into();
        let (id, tx, ctx) = (id.to_string(), m.tx.clone(), m.ctx.clone());
        std::thread::spawn(move || {
            let r = engine::add_part(&id);
            Main::post(&tx, &ctx, move |m| {
                m.busy = false;
                m.status.clear();
                if let Err(e) = r {
                    crate::app::msg_err(&format!("Не удалось распаковать моды: {e}"));
                }
            });
        });
    }
    for (k, v) in acts {
        if let Some(id) = k.strip_prefix("item:") {
            set_item(m, id, v);
        } else {
            match k.as_str() {
                "own:vin" => m.set("vin", if v { "burden" } else { "off" }),
                "own:theme" => m.set("theme", v),
                "own:haze" => {
                    m.set("mod.haze", v);
                    m.set("mod.haze.voice", v);
                }
                "own:venator" => m.set("mod.venator", v),
                "own:violet" => m.set("mod.violet", v),
                "own:snow" => m.set("snow.off", v),
                _ => m.set("voice", v),
            }
            m.apply_builtin();
        }
    }
}

/// Включить или выключить мод (в группе включённым остаётся один) и сразу применить.
fn set_item(m: &mut Main, id: &str, on: bool) {
    let group = m.eng.items().iter().find(|o| mods::s(o, "id") == id).map(|o| mods::s(o, "group").to_string()).unwrap_or_default();
    for o in m.eng.items_mut() {
        if mods::s(o, "id") == id {
            o["enabled"] = on.into();
            // все части выключены (осталось от переключения вариантов): включённый мод ничего не поставил бы в игру
            if on && mods::PARTS.iter().all(|(k, _)| !o["parts"][*k].as_bool().unwrap_or(true) || o["counts"][*k].as_i64().unwrap_or(0) == 0) {
                for (k, _) in mods::PARTS {
                    if o["counts"][*k].as_i64().unwrap_or(0) > 0 {
                        o["parts"][*k] = true.into();
                    }
                }
            }
        } else if on && !group.is_empty() && mods::s(o, "group") == group {
            o["enabled"] = false.into();
        }
    }
    m.apply_mods();
}

/// Строка мода в окне: тумблер, части, предупреждения, удаление.
fn item_controls(m: &mut Main, ui: &mut Ui, e: &Value, with_name: bool) {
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
    let (mut on, mut toggled, mut part, mut delete) = (mods::enabled(e), false, None, false);
    ui.horizontal(|ui| {
        toggled = switch_hint(ui, &mut on, "Включён: мод ставится в игру сразу.\nВыключен: мод остаётся в списке, но из игры убирается.");
        ui.label(tb(if on { "Включён" } else { "Выключено" }, 12.0, if on { ACCT } else { MUT }));
        if with_name {
            ui.label(tb(mods::s(e, "name"), 14.0, TXT));
        }
    });
    if !warn.is_empty() {
        ui.add(egui::Label::new(t(&warn, 12.5, WARN)).wrap());
    }
    ui.horizontal_wrapped(|ui| {
        for (k, label) in mods::PARTS {
            let n = e["counts"][*k].as_i64().unwrap_or(0);
            if n > 0 {
                let mut v = e["parts"][*k].as_bool().unwrap_or(true);
                if chip(ui, &format!("{label} · {n}"), &mut v, 0.0) {
                    part = Some((k.to_string(), v));
                }
            }
        }
        ui.label(t(format!("pak{:02}", mods::slot(e)), 12.0, MUT));
        if pill_btn(ui, "Удалить", CARD2, BAD, 13.0, Vec2::new(10.0, 4.0)).clicked() {
            delete = true;
        }
    });
    if toggled {
        set_item(m, &id, on);
    }
    if let Some((k, v)) = part {
        if let Some(o) = m.eng.items_mut().iter_mut().find(|o| mods::s(o, "id") == id) {
            if !o["parts"].is_object() {
                o["parts"] = serde_json::json!({});
            }
            o["parts"][k] = v.into();
        }
        m.apply_mods();
    }
    if delete {
        delete_items(m, &[id]);
    }
}

pub fn delete_items(m: &mut Main, ids: &[String]) {
    let store = m.eng.store();
    for id in ids {
        store.remove(m.eng.items_mut(), id);
    }
    m.detail = None;
    m.apply_mods();
}

/// Свой мод на месте списка: кадры, описание, переключатели.
pub fn detail_view(m: &mut Main, ui: &mut Ui) {
    let Some(key) = m.detail.clone() else { return };
    let mut close = false;
    let (mut title, mut builtin) = (String::new(), false);
    let items: Vec<Value> = if let Some(id) = key.strip_prefix("item:") {
        m.eng.items().iter().filter(|o| mods::s(o, "id") == id).cloned().collect()
    } else if let Some(g) = key.strip_prefix("grp:") {
        m.eng.items().iter().filter(|o| mods::s(o, "group") == g).cloned().collect()
    } else {
        vec![]
    };
    if key.starts_with("own:") {
        builtin = true;
        title = match &key[4..] { "vin" => "Виндикта", "theme" => "Custom HUD colors", "haze" => "Хейза", "venator" => "Венатор", "violet" => "Виолет", "snow" => "No Snowfall", _ => "Голосовые напоминания" }.into();
    } else if let Some(f) = items.first() {
        title = if key.starts_with("grp:") { group_title(&items) } else { mods::s(f, "name").to_string() };
    } else {
        m.detail = None;
        return;
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        // Esc сначала закрывает увеличенный кадр или диалог
        let esc = ui.ctx().memory(|x| x.top_modal_layer().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
        if pill_btn(ui, "← Назад", CARD2, TXT, 14.0, Vec2::new(16.0, 6.0)).clicked() || esc {
            close = true;
        }
        ui.label(tb(&title, 20.0, TXT));
        if builtin && pill_btn(ui, "Применить", ACC, ONACC, 14.0, Vec2::new(16.0, 6.0)).clicked() {
            m.apply_builtin();
        }
    });
    ui.add_space(8.0);
            egui::ScrollArea::vertical().id_salt(&key).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 20.0);
                if builtin {
                    match &key[4..] {
                        "vin" => crate::tabs::vin_cards(m, ui),
                        "theme" => crate::tabs::theme_cards(m, ui),
                        "snow" => crate::tabs::snow_card(m, ui),
                        h @ ("haze" | "venator" | "violet") => crate::tabs::hero_cards(m, ui, h),
                        _ => crate::tabs::voice_cards(m, ui),
                    }
                    return;
                }
                let imgs = item_images(&items[0]);
                if !imgs.is_empty() {
                    m.pictures(ui, imgs);
                    ui.add_space(8.0);
                }
                let note = mods::s(&items[0], "note");
                if !note.is_empty() {
                    ui.add(egui::Label::new(t(note, 13.5, MUT)).wrap());
                    ui.add_space(8.0);
                }
                let grp = key.starts_with("grp:");
                for e in &items {
                    Frame::new().fill(CARD).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        item_controls(m, ui, e, grp);
                    });
                    ui.add_space(4.0);
                }
            });
    if close {
        m.detail = None;
    }
}

fn import_pick(m: &mut Main) {
    let Some(files) = rfd::FileDialog::new().set_title(tr("Мод Deadlock")).add_filter(tr("Моды"), &["vpk", "zip", "rar", "7z"]).add_filter(tr("Все файлы"), &["*"]).pick_files() else { return };
    let (addons, owned, store) = (m.eng.addons.clone(), m.eng.owned(), m.eng.store());
    let mut added: Vec<String> = vec![];
    for f in files {
        let p = f.to_string_lossy().into_owned();
        match store.add_file(m.eng.items_mut(), &p, &addons, &owned) {
            Ok(list) => {
                added.extend(list.iter().map(|e| mods::s(e, "id").to_string()));
                for e in list {
                    m.log(format!("импорт: {} ({}), будет в pak{:02}", mods::s(&e, "name"), mods::s(&e, "kind"), mods::slot(&e)));
                }
            }
            Err(e) => msg_err(&format!("{}: {e}", f.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default())),
        }
    }
    m.mods_changed();
    warn_problems(m, &added);
}

/// Мод с общими файлами ставится как обычно; окно в стиле приложения говорит, что проблема есть и что она чинится сама.
fn warn_problems(m: &mut Main, ids: &[String]) {
    let store = m.eng.store();
    let af = m.eng.autofix();
    let (mut lines, mut twins, mut seen) = (vec![], vec![], std::collections::BTreeSet::new());
    for id in ids {
        let Some(e) = m.eng.items().iter().find(|x| mods::s(x, "id") == id).cloned() else { continue };
        if let Some(x) = store.twin(m.eng.items(), &e) {
            let mut pair = [id.clone(), mods::s(x, "id").to_string()];
            pair.sort();
            if seen.insert(pair) {
                twins.push(format!("• «{}» — это то же самое, что «{}»", mods::s(&e, "name"), mods::s(x, "name")));
            }
            continue;
        }
        let c = store.conflicts(m.eng.items(), &e, &m.eng.addons);
        if let Some((who, n, _)) = c.first() {
            lines.push(format!("• {}: общие файлы с «{who}» ({n} шт.)", mods::s(&e, "name")));
        }
    }
    let mut text = String::new();
    if !twins.is_empty() {
        text = format!("Такой мод у вас уже есть, качать второй смысла нет:\n{}\n\nОни меняют одни и те же файлы, работать будет только один. Лишний удалите в «Моих модах».", twins.join("\n"));
    }
    if lines.is_empty() {
        if !text.is_empty() {
            msg_info(&text);
        }
        return;
    }
    if !text.is_empty() {
        text += "\n\n";
    }
    let fix = if af { "Автоисправление включено: при «Применить» общие файлы уберутся из мода с большим номером, остальное у обоих заработает." } else { "Включите «Автоисправление конфликтов» ниже, и приложение само разведёт общие файлы." };
    msg_info(&format!("{text}Мод установлен, но у него есть проблема: он делит файлы с другими модами.\n{}\n\n{fix}", lines.join("\n")));
}

fn import_adopt(m: &mut Main) {
    if adopt_foreign(m) == 0 {
        msg_info("Чужих модов в addons нет: всё уже в приложении.");
    }
}

/// Все паки в addons, которые поставило не приложение (руками, Deadlock Mod Manager, старые слоты), переносим в приложение:
/// оригинал уходит в резервные, мод появляется в списке с переключателем. Включён, если игра его грузила. Возвращает число перенесённых.
pub fn adopt_foreign(m: &mut Main) -> usize {
    if m.eng.game.is_none() || crate::engine::game_running() {
        return 0;
    }
    let addons = m.eng.addons.clone();
    // имена от Deadlock Mod Manager: файл -> (id на GameBanana, исходное имя)
    let mut dmm: std::collections::HashMap<String, (String, String)> = Default::default();
    if let Some(v) = std::fs::read_to_string(format!("{addons}/.dmm.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        for (id, x) in v["mods"].as_object().into_iter().flatten() {
            let orig: Vec<&str> = x["originalVpkNames"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            for key in ["currentVpks", "disabledVpks"] {
                for (i, f) in x[key].as_array().into_iter().flatten().filter_map(Value::as_str).enumerate() {
                    dmm.insert(f.to_string(), (id.clone(), orig.get(i).copied().unwrap_or(f).to_string()));
                }
            }
        }
    }
    let owned = m.eng.owned();
    let own: HashSet<String> = owned.keys().filter_map(|k| k.parse::<i64>().ok()).map(|k| format!("pak{k:02}_dir.vpk")).collect();
    let live = regex::Regex::new(r"^pak\d\d_dir\.vpk$").unwrap();
    let mut cand: Vec<String> = std::fs::read_dir(&addons).map(|rd| rd.flatten().filter_map(|d| d.file_name().into_string().ok()).collect()).unwrap_or_default();
    cand.retain(|f| f.ends_with("_dir.vpk") && !own.contains(f));
    cand.sort();
    let mut n = 0;
    for f in cand {
        let src = format!("{addons}/{f}");
        // игра грузит только pakNN_dir.vpk: остальные имена (выключенные в DMM) переносим выключенными
        let active = live.is_match(&f);
        let name = match dmm.get(&f) {
            Some((id, orig)) => {
                let o = orig.trim_end_matches(".vpk").trim_end_matches("_dir");
                if id.starts_with("local-") { o.to_string() } else { format!("{o} (GameBanana {id})") }
            }
            None => f[..f.len() - 8].to_string(),
        };
        let store: &Store = m.eng.store();
        let r = store.add_vpk(m.eng.items_mut(), &src, &name, &addons, &owned, active, "Перенесён из addons").and_then(|e| {
            let bak = format!("{}/backup/adopted", engine::data());
            std::fs::create_dir_all(&bak).map_err(|x| x.to_string())?;
            std::fs::rename(&src, format!("{bak}/{f}")).or_else(|_| std::fs::copy(&src, format!("{bak}/{f}")).and_then(|_| std::fs::remove_file(&src))).map_err(|x| x.to_string())?;
            Ok(e)
        });
        match r {
            Ok(e) => {
                m.log(format!("перенёс {f} -> pak{:02}", mods::slot(&e)));
                n += 1;
            }
            Err(x) => msg_err(&format!("{f}: {x}")),
        }
    }
    if n > 0 {
        m.mods_changed();
    }
    n
}
