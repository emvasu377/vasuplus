//! «База модов» (каталог GameBanana) и «Установленные» (свои моды из .vpk/.zip).
use crate::app::{msg_err, msg_info, Main};
use crate::engine;
use crate::mods::{self, Store};
use crate::ui::*;
use crate::{audio, browse, win};
use egui::{Align, CornerRadius, Frame, Layout, Margin, Sense, Ui, Vec2};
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
    pick: Option<(String, i64, String, Vec<browse::ModFile>, Vec<bool>)>,
    /// ждёт согласия скачать ради 3D-просмотра: (название, файл)
    ask3d: Option<(String, browse::ModFile)>,
    /// что установленный мод делает с персонажем (по id); считается один раз
    look: HashMap<String, Option<&'static str>>,
    /// открытая страница мода
    open: Option<ModPage>,
    /// для каких модов уже спрашивали название страницы
    titled: HashSet<String>,
    /// фильтры и текст последнего запроса
    asked: (String, String),
    /// список без поиска, чтобы вернуть его после очистки строки: (фильтры, записи, всего, страница, подпись)
    home: Option<(String, Vec<(Value, String)>, i64, i64, String)>,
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
    /// Запоминает список при входе в поиск; true — строку очистили и прежний список возвращён.
    fn home_back(&mut self) -> bool {
        let now = (format!("{}|{}|{:?}|{}|{}", self.kind, self.cat, self.heroes, self.sort, self.adult), self.q.trim().to_string());
        let was = std::mem::replace(&mut self.asked, now);
        if was.1.is_empty() && !self.asked.1.is_empty() {
            self.home = (!self.recs.is_empty() && self.info != "Загрузка…").then(|| (was.0, std::mem::take(&mut self.recs), self.total, self.page, self.info.clone()));
        } else if !was.1.is_empty() && self.asked.1.is_empty() {
            if let Some((_, recs, total, page, info)) = self.home.take().filter(|h| h.0 == self.asked.0) {
                (self.recs, self.total, self.page, self.info) = (recs, total, page, info);
                return true;
            }
        }
        false
    }

    pub fn page_open(&self, tab: usize) -> bool {
        self.open.as_ref().is_some_and(|p| p.tab == tab)
    }
}

impl Default for Db {
    fn default() -> Db {
        // превью каталога каждый запуск заново, чтобы папка не росла
        let _ = std::fs::remove_dir_all(format!("{}/gbthumb", engine::data()));
        // остатки 3D-просмотра, если программу закрыли аварийно
        let _ = std::fs::remove_dir_all(format!("{}/preview", engine::data()));
        Db { kind: "Mod".into(), cat: "0".into(), heroes: BTreeSet::new(), sort: browse::SORTS[0].0.into(), q: String::new(), adult: false, view: "tiles".into(),
            page: 0, gen: 0, recs: vec![], total: 0, info: String::new(), started: false, thumbs: HashMap::new(), busy: HashMap::new(), pick: None, ask3d: None, look: HashMap::new(), open: None, titled: HashSet::new(), asked: Default::default(), home: None }
    }
}

fn go(m: &mut Main) {
    let d = &mut m.db;
    d.gen += 1;
    if d.home_back() {
        return;
    }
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
fn download(m: &mut Main, kind: String, rid: i64, name: String, mut rest: Vec<browse::ModFile>, mut done: Vec<String>) {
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
                    // просмотр скачанного сменится на установленный мод
                    if m.view3d.as_ref().is_some_and(|v| v.page == key) {
                        m.view3d = None;
                    }
                    if !rest.is_empty() {
                        download(m, kind, rid, name, rest, done);
                    } else {
                        let own = done.iter().fold(false, |own, id| crate::solo::item_on(m, id, None) || own);
                        warn_problems(m, &done);
                        crate::solo::apply(m, own);
                    }
                }
            }
        });
    });
}

/// Добавление мода файлом, забор из addons и автоисправление конфликтов.
fn mod_tools(m: &mut Main, ui: &mut Ui) {
    let mut af = m.eng.autofix();
    let mut flip = false;
    ui.horizontal_wrapped(|ui| {
        if add_flat(ui, flat("+ Добавить мод…", false)).on_hover_text(crate::i18n::tr("Добавьте .vpk, .zip, .rar или .7z: приложение определит, что это (скин, звук, HUD), найдёт героя, даст включать части по отдельности и разведёт конфликты файлов. Скачанные из библиотеки попадают в «Мои моды».")).clicked() {
            import_pick(m);
        }
        if add_flat(ui, flat("Забрать из addons…", false)).clicked() {
            sync_addons(m, true, true);
        }
        if add_flat(ui, flat("Проверить конфликты", false)).clicked() {
            m.mods_ver += 1;
        }
        ui.add_space(8.0);
        flip = switch_hint(ui, &mut af, "Если два мода кладут один и тот же файл, игра берёт файл из мода с меньшим номером pak, а второй мод ломается наполовину. \
Автофикс убирает общие файлы из мода с большим номером, чтобы побеждал один мод, а остальное у обоих работало. Выключено: моды ставятся как есть.");
        ui.label(t("Автоисправление конфликтов", 13.0, MUT));
    });
    if flip {
        m.eng.state["autofix"] = af.into();
        m.apply_mods();
    }
}

/// Спокойная кнопка панели каталога: тонкая рамка, без заливки; выбранное подсвечено.
fn flat<'a>(text: &str, on: bool) -> egui::Button<'a> {
    egui::Button::new(t(text, 13.0, if on { ACCT } else { TXT }))
        .fill(if on { CARD2 } else { BG })
        .stroke(egui::Stroke::new(1.0, if on { ACC } else { LINE }))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(0.0, 32.0))
}
fn add_flat(ui: &mut Ui, b: egui::Button<'_>) -> egui::Response {
    let r = ui.add(b);
    glow(ui, &r);
    r
}

/// Кнопка с выпадающим списком; список закрывается щелчком мимо.
fn dropdown(ui: &mut Ui, label: egui::Button<'_>, width: f32, body: impl FnOnce(&mut Ui)) {
    let r = add_flat(ui, label);
    egui::Popup::from_toggle_button_response(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_width(width);
        body(ui);
    });
}

fn pick_label<'a>(text: &str, active: bool) -> egui::Button<'a> {
    flat(&format!("{}  ⏷", crate::i18n::tr(text)), active)
}

fn hero_icon(hid: i64) -> egui::Image<'static> {
    egui::Image::new(format!("file:///{}/heroes/{hid}.png", engine::lib())).fit_to_exact_size(Vec2::splat(20.0))
}

fn hero_cell(ui: &mut Ui, hid: i64, name: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(64.0, 74.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r.shrink(1.0), CornerRadius::same(4), if on { ACC } else { CARD2 });
    let ic = format!("{}/heroes/{hid}.png", engine::lib());
    let img = egui::Rect::from_center_size(egui::pos2(r.center().x, r.top() + 5.0 + 21.5), Vec2::splat(43.0));
    egui::Image::new(format!("file:///{ic}")).paint_at(ui, img);
    let size = if name.chars().count() > 9 { 9.5 } else { 11.0 };
    ui.painter().text(egui::pos2(r.center().x, r.top() + 64.0), egui::Align2::CENTER_CENTER, name, if on { bold(size) } else { font(size) }, if on { ONACC } else { TXT });
    glow(ui, &resp);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Строка фильтров: поиск, тип, герои, категория, прочее, сортировка. Возвращает «искать заново».
fn toolbar(d: &mut Db, ui: &mut Ui) -> bool {
    let mut again = false;
    ui.horizontal_wrapped(|ui| {
        // поле поиска и списки одной формы
        let v = ui.visuals_mut();
        v.extreme_bg_color = BG;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.corner_radius = CornerRadius::same(4);
            w.bg_stroke = egui::Stroke::new(1.0, LINE);
        }
        ui.spacing_mut().button_padding = Vec2::new(12.0, 5.0);
        let r = ui.add(egui::TextEdit::singleline(&mut d.q).hint_text(t("Поиск модов…", 13.5, MUT)).desired_width(220.0).font(font(14.0)).margin(egui::Margin::symmetric(8, 7)));
        if (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || (r.changed() && d.q.trim().is_empty() && !d.asked.1.is_empty()) {
            again = true;
        }
        for (id, name) in [("Mod", "Моды и скины"), ("Sound", "Звуки")] {
            if add_flat(ui, flat(name, d.kind == id)).clicked() && d.kind != id {
                d.kind = id.to_string();
                d.cat = "0".into();
                again = true;
            }
        }

        let chosen: Vec<(i64, &str)> = browse::HEROES.iter().filter(|h| d.heroes.contains(&h.0)).map(|h| (h.0, h.1)).collect();
        let label = match chosen.as_slice() {
            [] => pick_label("Все герои", false),
            [(hid, name), rest @ ..] => {
                let more = if rest.is_empty() { String::new() } else { format!(" +{}", rest.len()) };
                egui::Button::new((hero_icon(*hid), t(format!("{name}{more}  ⏷"), 13.0, ACCT))).fill(CARD2).stroke(egui::Stroke::new(1.0, ACC)).corner_radius(CornerRadius::same(4)).min_size(Vec2::new(0.0, 32.0))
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
        if add_flat(ui, flat("⟳", false)).on_hover_text(crate::i18n::tr("Обновить")).clicked() {
            d.thumbs.retain(|_, v| v.is_some()); // не загрузившиеся картинки запросить снова
            again = true;
        }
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
    let used = egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(0, 8)).show(&mut c, |ui| {
        ui.set_width(ui.available_width());
        again |= toolbar(&mut m.db, ui);
    }).response.rect.height();
    ui.ctx().data_mut(|d| d.insert_temp(id, used));
    again
}

pub fn open_page(m: &mut Main, kind: String, rid: i64, name: String) {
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
            let (tx, ctx, k, text) = (tx.clone(), ctx.clone(), kind.clone(), text.clone());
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
        // картинки из описания: докачиваются по одной, окно перерисовывается после каждой
        for url in text.lines().filter_map(|l| l.strip_prefix("! ")).take(12) {
            let path = desc_image(url);
            let part = format!("{path}.part");
            // сначала в сторону: недописанный файл окно не должно увидеть
            if !std::path::Path::new(&path).is_file() && browse::get(url).ok().and_then(|b| std::fs::write(&part, b).ok()).is_some() && std::fs::rename(&part, &path).is_ok() {
                Main::post(&tx, &ctx, |_| {});
            }
        }
        for (i, im) in images.iter().take(12).enumerate() {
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
            // у перенесённых модов нет и картинки для плитки
            let d = format!("{}/gbimg", engine::data());
            let _ = std::fs::create_dir_all(&d);
            let fname = format!("{kind}_{rid}.jpg");
            let shot = browse::shot(&kind, rid, &format!("{d}/{fname}")).ok().map(|_| fname);
            Main::post(&tx, &ctx, move |m| {
                if let Some(sh) = shot {
                    for e in m.eng.items_mut().iter_mut().filter(|e| mods::s(e, "gb") == key && mods::s(e, "shot").is_empty()) {
                        e["shot"] = sh.clone().into();
                    }
                }
                set_title(m, &key, &title);
            });
        }
    });
}

/// "Mod/123" -> ("Mod", 123)
fn gb_ref(key: &str) -> Option<(String, i64)> {
    let (k, r) = key.split_once('/')?;
    Some((k.to_string(), r.parse().ok()?))
}

fn description(v: &Value) -> String {
    [v["_sDescription"].as_str(), v["_sText"].as_str()].into_iter().flatten().map(browse::plain).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// Куда ложится картинка из описания мода.
fn desc_image(url: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    let ext = url.split('?').next().and_then(|u| u.rsplit('.').next()).map(str::to_lowercase)
        .filter(|e| ["png", "jpg", "jpeg", "gif", "webp"].contains(&e.as_str())).unwrap_or("png".into());
    format!("{}/gbthumb/desc_{:x}.{ext}", engine::data(), h.finish())
}

/// Заголовки крупнее, пункты с отступом, абзацы раздельно.
fn rich_text(ui: &mut Ui, text: &str) {
    let line = |s: &str, size: f32| egui::RichText::new(s).font(font(size)).color(TXT).line_height(Some(size * 1.5));
    for l in text.lines() {
        let (mark, body) = browse::mark(l.trim());
        if body.is_empty() {
            ui.add_space(8.0);
        } else if mark == "! " {
            let path = desc_image(body);
            if std::path::Path::new(&path).is_file() {
                ui.add_space(4.0);
                let img = egui::Image::new(format!("file:///{path}")).fit_to_original_size(1.0).max_width(ui.available_width()).corner_radius(4).sense(Sense::click());
                // по центру: узкая картинка не должна оставлять пустоту только справа
                if ui.vertical_centered(|ui| ui.add(img)).inner.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked() {
                    zoom(ui.ctx(), &path);
                }
            }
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

/// Шапка открытого мода: картинка во всю ширину, поверх неё имя и подпись.
fn hero(ui: &mut Ui, img: Option<&str>, title: &str, sub: &str) {
    let w = ui.available_width();
    let (rc, _) = ui.allocate_exact_size(Vec2::new(w, (w * 0.28).clamp(170.0, 260.0)), Sense::hover());
    ui.painter().rect_filled(rc, CornerRadius::same(6), CARD2);
    if let Some(p) = img {
        paint_cover(ui, rc, p, CornerRadius::same(6));
    }
    // затемнение снизу, чтобы подпись читалась на любой картинке
    let mut g = egui::Mesh::default();
    let dark = egui::Color32::from_black_alpha(230);
    let mid = egui::pos2(rc.left(), rc.top() + rc.height() * 0.35);
    for (at, c) in [(mid, egui::Color32::TRANSPARENT), (egui::pos2(rc.right(), mid.y), egui::Color32::TRANSPARENT), (rc.left_bottom(), dark), (rc.right_bottom(), dark)] {
        g.colored_vertex(at, c);
    }
    g.add_triangle(0, 1, 2);
    g.add_triangle(1, 3, 2);
    ui.painter().add(g);
    let area = egui::Rect::from_min_max(egui::pos2(rc.left() + 18.0, rc.bottom() - 66.0), rc.right_bottom() - Vec2::new(18.0, 10.0));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Min)));
    c.add(egui::Label::new(tb(title, 26.0, ONACC)).truncate());
    c.add(egui::Label::new(t(sub, 13.0, TXT)).truncate());
}

/// Равные плитки на всю ширину; картинка целиком, по щелчку крупно.
fn gallery(ui: &mut Ui, images: &[String]) {
    let w = ui.available_width();
    let n = ((w / 260.0) as usize).max(1);
    let cw = (w - ui.spacing().item_spacing.x * (n - 1) as f32) / n as f32;
    for row in images.chunks(n) {
        ui.horizontal(|ui| {
            // неполный ряд — по центру
            let used = row.len() as f32 * cw + (row.len() - 1) as f32 * ui.spacing().item_spacing.x;
            ui.add_space(((w - used) / 2.0).max(0.0));
            for p in row {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, cw * 9.0 / 16.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(4), BG);
                ui.put(r, egui::Image::new(format!("file:///{p}")).max_size(r.size()).corner_radius(4));
                if resp.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked() {
                    zoom(ui.ctx(), p);
                }
            }
        });
    }
}

/// Ряд рамок «подпись и значение».
fn info_boxes(ui: &mut Ui, boxes: &[(&str, String)]) {
    if boxes.is_empty() {
        return;
    }
    ui.columns(boxes.len(), |cols| {
        for (ui, (label, value)) in cols.iter_mut().zip(boxes) {
            Frame::new().stroke(egui::Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(4)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let icon = match *label {
                    "Автор" => "👤",
                    "Скачиваний" => "📥",
                    "Просмотров" => "👁",
                    "Лайков" => "♥",
                    "Опубликован" => "📅",
                    _ => "✏",
                };
                ui.horizontal(|ui| {
                    ui.label(t(icon, 13.0, ACCT));
                    ui.add(egui::Label::new(t(*label, 12.0, MUT)).truncate());
                });
                ui.add(egui::Label::new(tb(value.as_str(), 16.0, TXT)).truncate());
            });
        }
    });
}

/// Страница мода на месте списка (между боковым меню и шапкой); прокрутка списка сохраняется.
fn supported(n: &str) -> bool {
    [".zip", ".vpk", ".rar", ".7z"].iter().any(|x| n.to_lowercase().ends_with(x))
}

/// Кнопки открытой страницы мода: живут в нижней полосе, поэтому видны при любой прокрутке.
/// Окно перед 3D-просмотром: модель лежит внутри файла мода, поэтому его сначала надо скачать.
fn ask3d_window(m: &mut Main, ctx: &egui::Context) {
    let Some((title, file)) = m.db.ask3d.clone() else { return };
    let (mut go, mut close) = (false, false);
    let frame = Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(6)).inner_margin(20);
    let shown = egui::Modal::new(egui::Id::new("vasu_ask3d")).backdrop_color(egui::Color32::from_black_alpha(190)).frame(frame).show(ctx, |ui| {
        ui.set_width(430.0);
        ui.label(tb("Нужно скачать мод", 20.0, TXT));
        ui.add_space(4.0);
        ui.add(egui::Label::new(t(format!("Чтобы посмотреть модель, надо скачать файл «{}» ({:.1} МБ).", file.0, file.1 as f64 / 1048576.0), 13.5, TXT)).wrap());
        ui.add(egui::Label::new(t("В игру ничего не установится, после просмотра файл удалится.", 13.0, MUT)).wrap());
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let size = Vec2::new(200.0, 36.0);
            go = ui.add(egui::Button::new(t("Скачать и посмотреть", 14.0, ONACC)).fill(ACC).corner_radius(CornerRadius::same(4)).min_size(size)).clicked();
            close = add_flat(ui, flat("Отмена", false).min_size(size)).clicked();
        });
    });
    if go {
        m.db.ask3d = None;
        preview(m, ctx, &title, &file);
    } else if close || shown.should_close() {
        m.db.ask3d = None;
    }
}

/// 3D-просмотр файла мода без установки.
fn preview(m: &mut Main, ctx: &egui::Context, title: &str, file: &browse::ModFile) {
    let root = format!("{}/preview", engine::data());
    // прошлое окно и остатки прошлых запусков
    m.view3d = None;
    let _ = std::fs::remove_dir_all(&root);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let game = format!("{}/pak01_dir.vpk", m.eng.citadel);
    let mut v = crate::view3d::View::download(title.to_string(), file.2.clone(), format!("{root}/{stamp}"), game, ctx);
    v.page = m.db.open.as_ref().map(|p| format!("{}/{}", p.kind, p.rid)).unwrap_or_default();
    v.reveal = true;
    m.view3d = Some(v);
}

/// 3D установленного мода на странице page.
fn item_view(m: &Main, ctx: &egui::Context, page: &str, e: &Value) -> crate::view3d::View {
    let store = m.eng.store();
    let (vpk, paths) = (store.path(e), store.paths(e));
    let game = format!("{}/pak01_dir.vpk", m.eng.citadel);
    let list = crate::view3d::models(&vpk, &paths, &game);
    let mut v = crate::view3d::View::open(mods::s(e, "name").to_string(), vpk, game, list, ctx);
    (v.page, v.item) = (page.to_string(), mods::s(e, "id").to_string());
    v
}

/// Файл вшитого скина EMVASU: модель берётся из него, скачивать и включать мод не нужно.
fn own_model(m: &Main, hero: &str) -> Option<(&'static str, &'static str)> {
    Some(match hero {
        "haze" => ("Хейза", "haze_model.vpk"),
        "venator" => ("Венатор", "venator.vpk"),
        "vin" if m.s("vin") == "old" => ("Виндикта", "vin_old.vpk"),
        "vin" => ("Виндикта", "vin_core.vpk"),
        _ => return None,
    })
}

fn open_own(m: &mut Main, ctx: &egui::Context, hero: &str, title: &str, file: &str, reveal: bool) {
    let game = format!("{}/pak01_dir.vpk", m.eng.citadel);
    let mut v = crate::view3d::View::open_file(title.to_string(), format!("{}/{file}", engine::lib()), game, ctx);
    (v.page, v.item, v.reveal) = (format!("own:{hero}"), file.to_string(), reveal);
    m.view3d = Some(v);
}

/// Окно 3D под карточкой вшитого скина.
pub fn own_block(m: &mut Main, ui: &mut Ui, hero: &str) {
    if !query(ui).is_empty() {
        return;
    }
    let Some((title, file)) = own_model(m, hero) else { return };
    let page = format!("own:{hero}");
    // переключили вариант скина при открытом окне — сразу показываем новый
    if m.view3d.as_ref().is_some_and(|v| v.page == page && v.item != file) {
        open_own(m, ui.ctx(), hero, title, file, false);
    }
    view_block(m, ui, &page);
    ui.add_space(6.0);
}

/// Окно 3D на странице page, если оно открыто.
fn view_block(m: &mut Main, ui: &mut Ui, page: &str) {
    // удалённый мод больше не показываем
    if m.view3d.as_ref().is_some_and(|v| !v.page.starts_with("own:") && !v.item.is_empty() && !m.eng.items().iter().any(|e| mods::s(e, "id") == v.item)) {
        m.view3d = None;
    }
    if let Some(v) = m.view3d.as_mut().filter(|v| v.page == page) {
        if !crate::view3d::panel(v, ui) {
            m.view3d = None;
        }
    }
}

/// Что установленный мод делает с персонажем; считается один раз на мод.
fn look_of(m: &mut Main, e: &Value) -> Option<&'static str> {
    let store = m.eng.store();
    *m.db.look.entry(mods::s(e, "id").to_string()).or_insert_with(|| {
        let paths = store.paths(e);
        if !crate::view3d::has_hero(&paths) {
            return None;
        }
        let game = format!("{}/pak01_dir.vpk", m.eng.citadel);
        crate::view3d::look(&crate::view3d::models(&store.path(e), &paths, &game), &paths)
    })
}

/// «3D-модель» слева в нижней полосе — только когда у открытого мода есть что показать.
fn bar_3d(m: &mut Main, ui: &mut Ui) {
    enum Src {
        Item(Value),
        Own(&'static str, &'static str),
        Download(String, browse::ModFile),
    }
    // из нескольких частей берём включённую с моделью
    let pick = |m: &mut Main, mut list: Vec<Value>| {
        list.retain(|e| look_of(m, e).is_some());
        let i = list.iter().position(|e| mods::enabled(e)).unwrap_or(0);
        (!list.is_empty()).then(|| Src::Item(list.swap_remove(i)))
    };
    let (page, src) = if m.db.page_open(m.tab) {
        let Some(p) = &m.db.open else { return };
        let (page, info) = (format!("{}/{}", p.kind, p.rid), p.info.clone());
        let mine: Vec<Value> = m.eng.items().iter().filter(|e| mods::s(e, "gb") == page).cloned().collect();
        let src = if !mine.is_empty() {
            pick(m, mine)
        } else {
            // файл ещё не скачан — судим по разделу GameBanana
            info.and_then(|r| r.ok()).filter(model_category).and_then(|v| {
                let ok: Vec<browse::ModFile> = v["_aFiles"].as_array().into_iter().flatten().map(browse::mod_file).filter(|f| supported(&f.0)).collect();
                // у мода с вариантами первым бывает мелкий файл без модели, поэтому берём «default», а иначе самый большой
                let main = ok.iter().find(|f| f.0.to_lowercase().contains("default")).or_else(|| ok.iter().max_by_key(|f| f.1))?;
                Some(Src::Download(v["_sName"].as_str().unwrap_or("").to_string(), main.clone()))
            })
        };
        (page, src)
    } else {
        let Some(key) = m.detail.clone().filter(|_| m.tab == 1 || m.tab == 2) else { return };
        let src = if let Some(hero) = key.strip_prefix("own:") {
            own_model(m, hero).map(|(t, f)| Src::Own(t, f))
        } else {
            let list = m.eng.items().iter().filter(|e| key.strip_prefix("item:") == Some(mods::s(e, "id")) || key.strip_prefix("grp:") == Some(mods::s(e, "group"))).cloned().collect();
            pick(m, list)
        };
        (key, src)
    };
    let Some(src) = src else { return };
    let open = m.view3d.as_ref().is_some_and(|v| v.page == page);
    let (fill, fg) = if open { (CARD2, ACCT) } else { (ACC, ONACC) };
    if !pill_btn(ui, "3D-модель", fill, fg, 15.0, Vec2::new(22.0, 6.0)).clicked() {
        return;
    }
    // повторное нажатие закрывает
    if open {
        m.view3d = None;
        return;
    }
    match src {
        Src::Item(e) => {
            let mut v = item_view(m, ui.ctx(), &page, &e);
            v.reveal = true;
            m.view3d = Some(v);
        }
        Src::Own(title, file) => open_own(m, ui.ctx(), &page[4..], title, file, true),
        Src::Download(title, file) => m.db.ask3d = Some((title, file)),
    }
}

/// Разделы GameBanana, где мод может менять модель.
fn model_category(v: &Value) -> bool {
    ["_aCategory", "_aSuperCategory"].iter().any(|k| matches!(v[*k]["_sName"].as_str(), Some("Skins" | "Model Replacement")))
}

pub fn page_bar(m: &mut Main, ui: &mut Ui) {
    bar_3d(m, ui);
    if !m.db.page_open(m.tab) {
        return;
    }
    let Some(p) = &m.db.open else { return };
    let Some(Ok(v)) = &p.info else { return };
    let (kind, rid, key) = (p.kind.clone(), p.rid, format!("{}/{}", p.kind, p.rid));
    let title = v["_sName"].as_str().unwrap_or(&p.name).to_string();
    let url = v["_sProfileUrl"].as_str().unwrap_or("https://gamebanana.com").to_string();
    let ok: Vec<browse::ModFile> = v["_aFiles"].as_array().into_iter().flatten().map(browse::mod_file).filter(|f| supported(&f.0)).collect();
    if let Some(s) = m.db.busy.get(&key) {
        ui.label(t(s.clone(), 13.0, MUT));
    } else if ok.iter().any(|f| !installed(m, &key, &f.0)) {
        if pill_btn(ui, "Установить", ACC, ONACC, 15.0, Vec2::new(22.0, 6.0)).clicked() {
            if ok.len() == 1 {
                download(m, kind, rid, title, ok, vec![]);
            } else {
                m.db.pick = Some((kind, rid, title, ok.clone(), vec![false; ok.len()]));
            }
        }
    } else if !ok.is_empty() {
        ui.label(t("Установлено ✓", 14.0, ACCT));
    }
    if add_flat(ui, flat("На сайте ↗", false)).clicked() {
        win::open(&url);
    }
}

pub fn page_view(m: &mut Main, ui: &mut Ui) {
    let Some(p) = &m.db.open else { return };
    let (kind, rid, name, info, images) = (p.kind.clone(), p.rid, p.name.clone(), p.info.clone(), p.images.clone());
    let key = format!("{kind}/{rid}");
    let (ru, mut original) = (p.ru.clone(), p.original);
    let mut close = false;
    let mut del: Vec<String> = vec![];
    let mut show: Option<browse::ModFile> = None;
    ui.add_space(10.0);
    let esc = ui.ctx().memory(|x| x.top_modal_layer().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if pill_btn(ui, "← Назад", CARD2, TXT, 14.0, Vec2::new(16.0, 6.0)).clicked() || esc {
        close = true;
    }
    ui.add_space(8.0);
            egui::ScrollArea::vertical().id_salt(rid).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 20.0);
                let title = info.as_ref().and_then(|r| r.as_ref().ok()).and_then(|v| v["_sName"].as_str()).unwrap_or(&name);
                let cat = info.as_ref().and_then(|r| r.as_ref().ok()).and_then(|v| v["_aCategory"]["_sName"].as_str()).unwrap_or("");
                hero(ui, images.first().map(|s| s.as_str()), title, cat);
                ui.add_space(8.0);
                let mine: Vec<Value> = m.eng.items().iter().filter(|e| mods::s(e, "gb") == key).cloned().collect();
                if !mine.is_empty() {
                    ui.add_space(6.0);
                    ui.label(tb("Установлено у вас", 17.0, TXT));
                    for e in &mine {
                        Frame::new().fill(CARD).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            item_controls(m, ui, e, true);
                        });
                        ui.add_space(4.0);
                    }
                }
                if m.tab == 6 {
                }
                view_block(m, ui, &key);
                ui.add_space(8.0);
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
                let n = |f: &str| v[f].as_i64();
                let mut top: Vec<(&str, String)> = v["_aSubmitter"]["_sName"].as_str().map(|x| ("Автор", x.to_string())).into_iter().collect();
                top.extend([("_nDownloadCount", "Скачиваний"), ("_nViewCount", "Просмотров"), ("_nLikeCount", "Лайков")].iter().filter_map(|(f, l)| n(f).map(|x| (*l, x.to_string()))));
                info_boxes(ui, &top);
                ui.add_space(6.0);
                let dates: Vec<(&str, String)> = [("_tsDateAdded", "Опубликован"), ("_tsDateModified", "Изменён")].iter().filter_map(|(f, l)| n(f).map(|x| (*l, ago(x)))).collect();
                info_boxes(ui, &dates);
                ui.add_space(8.0);
                ui.add_space(12.0);
                ui.label(tb("Файлы", 17.0, TXT));
                let files: Vec<browse::ModFile> = v["_aFiles"].as_array().into_iter().flatten()
                    .map(browse::mod_file)
                    .collect();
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
                        // у мода с вариантами каждый файл можно посмотреть отдельно
                        if files.len() > 1 && model_category(v) && supported(&file.0) && btn(ui, "3D").clicked() {
                            show = Some(file.clone());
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
                    egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(6)).inner_margin(16).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        rich_text(ui, shown);
                    });
                }
                if !images.is_empty() {
                    ui.add_space(12.0);
                    ui.label(tb("Галерея", 17.0, TXT));
                    egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(6)).inner_margin(12).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        gallery(ui, &images);
                    });
                }
            });
    if let Some(p) = &mut m.db.open {
        p.original = original;
    }
    if let Some(f) = show {
        m.db.ask3d = Some((name.clone(), f));
    }
    if !del.is_empty() {
        let store = m.eng.store();
        for id in &del {
            store.remove(m.eng.items_mut(), id);
        }
        m.apply_mods();
    }
    pick_window(m, ui.ctx());
    ask3d_window(m, ui.ctx());
    if close {
        m.db.open = None;
        if m.view3d.as_ref().is_some_and(|v| v.item.is_empty()) {
            m.view3d = None;
        }
    }
}

pub fn tab_db(m: &mut Main, ui: &mut Ui) {
    m.banner(ui, "Моды", "Каталог GameBanana для Deadlock.");
    mod_tools(m, ui);
    if !m.db.started {
        m.db.started = true;
        go(m);
    }
    let mut again = false;
    ui.add_space(10.0);
    let panel = ui.scope(|ui| again |= toolbar(&mut m.db, ui)).response.rect;
    ui.add_space(4.0);
    ui.label(t(m.db.info.clone(), 12.5, MUT));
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
            // подгрузка сама, когда кнопка показалась на экране; после ошибки только вручную, чтобы не бить по серверу
            let auto = m.db.info.starts_with("Найдено");
            let r = pill_btn(ui, if m.db.info == "Загрузка…" { "Загрузка…" } else { "Показать ещё" }, CARD2, TXT, 15.0, Vec2::new(20.0, 7.0));
            if r.clicked() || auto && ui.clip_rect().intersects(r.rect) {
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
    egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(6)).inner_margin(if tile { 0 } else { 12 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if tile {
            return tile_card(m, ui, r, kind, rid, &name, &key, have, pic.as_deref());
        }
        let body = |ui: &mut Ui| {
            let size = Vec2::new(230.0, 130.0);
            match &pic {
                Some(p) => { ui.add(egui::Image::new(format!("file:///{p}")).fit_to_exact_size(size).corner_radius(6)); }
                None => {
                    let (rc, _) = ui.allocate_exact_size(size, Sense::hover());
                    ui.painter().rect_filled(rc, CornerRadius::same(6), CARD2);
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
                if pill_btn(ui, &label, fill, ONACC, 14.0, Vec2::new(18.0, 5.0)).clicked() {
                    install(m, kind.to_string(), rid, name.clone());
                }
                if let Some(au) = r["_aPreviewMedia"]["_aMetadata"]["_sAudioUrl"].as_str() {
                    if pill_btn(ui, "▶ Послушать", CARD2, TXT, 14.0, Vec2::new(10.0, 5.0)).clicked() {
                        listen_url(m, au.to_string());
                    }
                }
                if pill_btn(ui, "На сайте", CARD2, TXT, 14.0, Vec2::new(10.0, 5.0)).clicked() {
                    win::open(r["_sProfileUrl"].as_str().unwrap_or("https://gamebanana.com"));
                }
            });
        };
        ui.horizontal_top(|ui| {
            body(ui);
            ui.add_space(14.0);
            ui.vertical(|ui| text(m, ui));
        });
    });
    }).response.on_hover_cursor(egui::CursorIcon::PointingHand);
    glow(ui, &tile_resp);
    if tile_resp.clicked() {
        open_page(m, kind.to_string(), rid, name.clone());
    }
}

/// Часть картинки, которая заполняет рамку целиком: лишнее по краям обрезается поровну.
fn cover_uv(img: Vec2, frame: Vec2) -> egui::Rect {
    let k = (frame.x / frame.y) / (img.x / img.y);
    let shown = if k < 1.0 { Vec2::new(k, 1.0) } else { Vec2::new(1.0, 1.0 / k) };
    egui::Rect::from_center_size(egui::pos2(0.5, 0.5), shown)
}

/// Картинка во всю рамку со скруглёнными верхними углами.
fn paint_cover(ui: &Ui, rc: egui::Rect, path: &str, r: CornerRadius) {
    let mut img = egui::Image::new(format!("file:///{path}")).corner_radius(r);
    if let Some(s) = img.load_for_size(ui.ctx(), rc.size()).ok().and_then(|x| x.size()) {
        img = img.uv(cover_uv(s, rc.size()));
    }
    img.paint_at(ui, rc);
}

#[derive(Clone, Copy)]
enum Icon { Download, Done, Link, Play }

/// Квадратная кнопка с нарисованным значком: все одного размера, толщины линий и рамки.
fn icon_btn(ui: &mut Ui, icon: Icon, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(crate::i18n::tr(tip));
    let p = ui.painter();
    p.rect(r, CornerRadius::same(4), if resp.hovered() { CARD2 } else { egui::Color32::TRANSPARENT }, egui::Stroke::new(1.0, if resp.hovered() { GLOW } else { LINE }), egui::StrokeKind::Inside);
    let pen = egui::Stroke::new(1.6, if matches!(icon, Icon::Done) { ACCT } else { TXT });
    let at = |x: f32, y: f32| r.center() + Vec2::new(x, y);
    let line = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), pen));
    };
    match icon {
        Icon::Download => {
            line(&[(0.0, -7.0), (0.0, 2.0)]);
            line(&[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)]);
            line(&[(-7.0, 3.0), (-7.0, 7.0), (7.0, 7.0), (7.0, 3.0)]);
        }
        Icon::Done => line(&[(-6.0, 0.0), (-2.0, 5.0), (7.0, -5.0)]),
        Icon::Link => {
            line(&[(-2.0, -5.0), (-6.0, -5.0), (-6.0, 6.0), (5.0, 6.0), (5.0, 2.0)]);
            line(&[(1.0, -6.0), (6.0, -6.0), (6.0, -1.0)]);
            line(&[(6.0, -6.0), (-1.0, 1.0)]);
        }
        Icon::Play => line(&[(-4.0, -6.0), (6.0, 0.0), (-4.0, 6.0), (-4.0, -6.0)]),
    }
    resp
}

/// Карточка каталога плиткой, как в Deadlock Mod Manager: картинка во всю ширину, имя, автор, цифры, кнопки справа снизу.
fn tile_card(m: &mut Main, ui: &mut Ui, r: &Value, kind: &str, rid: i64, name: &str, key: &str, have: bool, pic: Option<&str>) {
    let w = ui.available_width();
    let (rc, _) = ui.allocate_exact_size(Vec2::new(w, w * 0.82), Sense::hover());
    let top = CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 };
    ui.painter().rect_filled(rc, top, CARD2);
    if let Some(p) = pic {
        paint_cover(ui, rc, p, top);
    }
    if r["_bIsObsolete"].as_bool() == Some(true) {
        let g = ui.painter().layout_no_wrap(crate::i18n::tr("Устарел"), font(12.0), BAD);
        let at = rc.right_bottom() - g.size() - Vec2::new(12.0, 10.0);
        ui.painter().rect_filled(egui::Rect::from_min_size(at, g.size()).expand2(Vec2::new(6.0, 3.0)), CornerRadius::same(4), CARD);
        ui.painter().galley(at, g, BAD);
    }
    egui::Frame::new().inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(tb(name, 16.0, TXT)).truncate());
        let by = r["_aSubmitter"]["_sName"].as_str().unwrap_or("");
        ui.add(egui::Label::new(t(format!("автор {by}"), 13.0, MUT)).truncate());
        ui.add_space(6.0);
        let n = |f: &str| r[f].as_i64().unwrap_or(0);
        ui.label(t(format!("👁 {}    ♥ {}", n("_nViewCount"), n("_nLikeCount")), 12.5, MUT));
        ui.horizontal(|ui| {
            let busy = m.db.busy.get(key).cloned();
            match &busy {
                Some(s) => ui.add(egui::Label::new(t(s.clone(), 12.5, ACCT)).truncate()),
                None => ui.label(t(format!("📅 {}", ago(n("_tsDateAdded"))), 12.5, MUT)),
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tip = if have { "Установлено ✓" } else { "Установить" };
                if icon_btn(ui, if have { Icon::Done } else { Icon::Download }, tip).clicked() && busy.is_none() {
                    install(m, kind.to_string(), rid, name.to_string());
                }
                if icon_btn(ui, Icon::Link, "На сайте").clicked() {
                    win::open(r["_sProfileUrl"].as_str().unwrap_or("https://gamebanana.com"));
                }
                if let Some(au) = r["_aPreviewMedia"]["_aMetadata"]["_sAudioUrl"].as_str() {
                    if icon_btn(ui, Icon::Play, "▶ Послушать").clicked() {
                        listen_url(m, au.to_string());
                    }
                }
            });
        });
    });
}

#[test]
fn cover_uv_crops_evenly() {
    let wide = cover_uv(Vec2::new(200.0, 100.0), Vec2::new(100.0, 100.0));
    assert_eq!((wide.min.x, wide.max.x, wide.min.y, wide.max.y), (0.25, 0.75, 0.0, 1.0));
    let tall = cover_uv(Vec2::new(100.0, 200.0), Vec2::new(100.0, 100.0));
    assert_eq!((tall.min.x, tall.max.x, tall.min.y, tall.max.y), (0.0, 1.0, 0.25, 0.75));
}

/// Крупная галочка: стандартную на тёмной карточке не видно.
fn tick(ui: &mut Ui, on: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
    let p = ui.painter();
    p.rect(r, CornerRadius::same(4), if on { ACC } else { BG }, egui::Stroke::new(1.5, if on { ACCT } else { MUT }), egui::StrokeKind::Inside);
    if on {
        let c = r.center();
        p.add(egui::Shape::line(vec![c + Vec2::new(-6.0, 0.0), c + Vec2::new(-2.0, 4.5), c + Vec2::new(6.0, -4.5)], egui::Stroke::new(2.4, ONACC)));
    }
}

/// Окно выбора файлов, если у мода их несколько: можно отметить любые.
fn pick_window(m: &mut Main, ctx: &egui::Context) {
    let Some((kind, rid, name, files, mut on)) = m.db.pick.clone() else { return };
    let key = format!("{kind}/{rid}");
    let have: Vec<bool> = files.iter().map(|f| installed(m, &key, &f.0)).collect();
    let mb = |b: u64| format!("{:.1} {}", b as f64 / 1048576.0, crate::i18n::tr("МБ"));
    let (mut go, mut close) = (false, false);
    let frame = Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(6)).inner_margin(20);
    let shown = egui::Modal::new(egui::Id::new("vasu_pick")).backdrop_color(egui::Color32::from_black_alpha(190)).frame(frame).show(ctx, |ui| {
        ui.set_width(560.0);
        // клик по тексту должен отмечать строку, а не выделять буквы
        ui.style_mut().interaction.selectable_labels = false;
        ui.label(tb("Выберите файлы", 20.0, TXT));
        ui.add(egui::Label::new(t(format!("«{name}»: файлов {}. Отметьте, какие поставить.", files.len()), 13.0, MUT)).wrap());
        ui.add_space(10.0);
        Frame::new().stroke(egui::Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(4)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let free = have.iter().filter(|h| !**h).count();
            let marked = on.iter().filter(|x| **x).count();
            let all = free > 0 && marked == free;
            let head = ui.horizontal(|ui| {
                ui.set_width(ui.available_width());
                tick(ui, all);
                ui.label(tb("Выбрать всё", 14.0, TXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(t(format!("{marked}/{free}"), 13.0, MUT)));
            }).response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if head.clicked() {
                for (o, h) in on.iter_mut().zip(&have) {
                    *o = !all && !*h;
                }
            }
            egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for ((f, on), have) in files.iter().zip(&mut on).zip(&have) {
                    ui.separator();
                    // нажимается вся строка: по маленькой галочке попадать неудобно
                    let row = ui.horizontal(|ui| {
                        ui.set_width(ui.available_width());
                        tick(ui, *on || *have);
                        ui.vertical(|ui| {
                            ui.add(egui::Label::new(tb(&f.0, 13.5, TXT)).truncate());
                            if !f.3.is_empty() {
                                ui.add(egui::Label::new(t(f.3.as_str(), 12.5, MUT)).wrap());
                            }
                            let mut info = vec![mb(f.1)];
                            if f.4 > 0 { info.push(format!("Обновлён {}", ago(f.4))); }
                            if *have { info.push("Установлено ✓".into()); }
                            ui.label(t(info.join("   "), 12.0, MUT));
                        });
                    }).response;
                    if !*have {
                        glow(ui, &row);
                    }
                    if !*have && row.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on = !*on;
                    }
                }
            });
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let total: u64 = files.iter().zip(&on).filter(|x| *x.1).map(|x| x.0 .1).sum();
            ui.label(t(format!("Всего: {}", mb(total)), 13.0, MUT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let any = on.contains(&true);
                // обе кнопки одного размера
                let size = Vec2::new(200.0, 36.0);
                ui.add_enabled_ui(any, |ui| go = ui.add(egui::Button::new(t("Скачать отмеченные", 14.0, ONACC)).fill(ACC).corner_radius(CornerRadius::same(4)).min_size(size)).clicked());
                close = add_flat(ui, flat("Отмена", false).min_size(size)).clicked();
            });
        });
    });
    if go {
        m.db.pick = None;
        let chosen = files.into_iter().zip(on).filter(|x| x.1).map(|x| x.0).collect();
        download(m, kind, rid, name, chosen, vec![]);
    } else if close || shown.should_close() {
        m.db.pick = None;
    } else if let Some(p) = &mut m.db.pick {
        p.4 = on;
    }
}
// ---- «Установленные» ----

/// Набор VASU+ живёт во вкладке «EMVASU mods» (свои по имени, вшитые чужие по странице GameBanana), остальное в «Мои моды».
const EMVASU: &[&str] = &["EMVASU outlines", "VASU+ Hit Flash"];

fn in_emvasu(e: &Value) -> bool {
    mods::is_akella(e) || EMVASU.contains(&mods::s(e, "name")) || engine::BUNDLED.iter().any(|b| b.1 == mods::s(e, "gb"))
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
    if mods::is_akella(e) {
        return vec![format!("{}/vin_akella/Cover.jpg",engine::lib())];
    }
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

/// Плитка того же вида, что в каталоге: картинка во всю ширину, имя, строка описания, внизу тумблер и метка.
/// Возвращает (открыть, новое значение тумблера, удалить).
fn tile(ui: &mut Ui, w: f32, img: Option<&str>, title: &str, text: &str, tag: &str, status: &str, on: Option<bool>, del: bool) -> (bool, Option<bool>, bool) {
    let h = (w * 0.5).round();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h + 98.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(rect, CornerRadius::same(6), if resp.hovered() { hex(0x261e23) } else { CARD });
    // рамка снаружи, чтобы картинка её не закрывала
    if resp.contains_pointer() {
        ui.painter().rect_stroke(rect, CornerRadius::same(6), egui::Stroke::new(1.5, GLOW), egui::StrokeKind::Outside);
    }
    let pic = egui::Rect::from_min_size(rect.min, Vec2::new(w, h));
    let top = CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 };
    ui.painter().rect_filled(pic, top, CARD2);
    match img {
        Some(p) => paint_cover(ui, pic, p, top),
        None => { ui.painter().text(pic.center(), egui::Align2::CENTER_CENTER, icon_for(title), font(30.0), ACCT); }
    }
    let inner = egui::Rect::from_min_max(pic.left_bottom(), rect.max).shrink2(Vec2::new(10.0, 6.0));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
    c.set_clip_rect(inner.intersect(ui.clip_rect()));
    let (mut newv, mut trash) = (None, false);
    c.add(egui::Label::new(tb(title, 15.0, TXT)).truncate());
    c.add(egui::Label::new(t(text.replace('\n', " "), 12.5, MUT)).truncate());
    c.add_space(4.0);
    c.horizontal(|ui| {
        let mut v = on.unwrap_or(false);
        if on.is_some() && switch_hint(ui, &mut v, "Включено: после включения мод сразу ставится в игру.\nВыключено: из игры убирается.") {
            newv = Some(v);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if del {
                trash = pill_btn(ui, "🗑", CARD2, BAD, 13.0, Vec2::new(7.0, 3.0)).on_hover_text(crate::i18n::tr("Удалить мод")).clicked();
            }
            // длинная метка в строку не влезает: её видно внутри, на странице мода
            let text = egui::WidgetText::from(tb(tag, 12.0, TXT)).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::FontSelection::Default);
            if text.size().x + 16.0 <= ui.available_width() {
                badge(ui, tag, "acc");
            }
            // остаток строки: длинный статус обрезается, а не наезжает на метку
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // «включён/выключено» уже показывает тумблер: словами только то, чего по нему не видно
                if on.is_none() || status.starts_with("Включён: ") {
                    ui.add(egui::Label::new(tb(status, 12.0, if status.starts_with("Выкл") { MUT } else { ACCT })).truncate());
                }
            });
        });
    });
    (resp.clicked() && !trash, newv, trash)
}
/// Встроенный мод: название, что он делает, что меняет.
fn own_info(k: &str) -> (&'static str, &'static str, &'static str) {
    match k {
        "vin" => ("Виндикта", "Скин Makiatto, винтовка Izanagi's Burden, звуки выстрелов, перезарядки и ульты, прицел.", "Скин + звук + HUD"),
        "haze" => ("Хейза", "Скин и озвучка Kafka (Honkai Star Rail).", "Скин + звук"),
        "venator" => ("Венатор", "Скин Viscount Quinn, Vampire Venator.", "Скин"),
        "violet" => ("Виолет", "Tiger Slide Brush: тигр вместо кисти в скольжении.", "Скин"),
        "snow" => ("No Snowfall", "Убирает падающий снег. Снег на земле остаётся.", "Эффект"),
        "theme" => ("Custom HUD colors", "Свои цвета патронов, дуг стамины и кругов способностей. По умолчанию мягкие розовые.", "HUD"),
        _ => ("Голосовые напоминания", "Голос заранее говорит, что скоро появится на карте. Озвучка Deadlock for Dummies.", "Звук"),
    }
}

fn own_image(k: &str) -> Option<String> {
    let f = match k { "vin" => "iz_0.jpg", "haze" => "hz_0.jpg", "venator" => "vn_0.jpg", "violet" => "vt_0.jpg", "snow" => "sn_0.jpg", "theme" => "theme_1.png", _ => return None };
    Some(format!("{}/modimg/{f}", engine::lib())).filter(|p| std::path::Path::new(p).is_file())
}

/// `emv`: плитки вкладки «EMVASU mods» вместо «Мои моды».
pub fn my_tiles(m: &mut Main, ui: &mut Ui, emv: bool) {
    if m.conf_ver != m.mods_ver {
        m.conf_ver = m.mods_ver;
        m.conf.clear();
        // сверка файлов читает списки всех модов и чужие паки в addons: в потоке, иначе окно замирает при открытии вкладки
        if m.eng.game.is_some() {
            let (ver, items, addons, store) = (m.mods_ver, m.eng.items().to_vec(), m.eng.addons.clone(), m.eng.store());
            let (tx, ctx) = (m.tx.clone(), m.ctx.clone());
            std::thread::spawn(move || {
                let res: std::collections::HashMap<_, _> = items.iter().filter(|e| mods::enabled(e)).map(|e| (mods::s(e, "id").to_string(), store.conflicts(&items, e, &addons))).collect();
                // если моды успели измениться, результат устарел: на следующем кадре сверка пойдёт заново
                Main::post(&tx, &ctx, move |m| if m.mods_ver == ver { m.conf = res });
            });
        }
    }
    heading(ui, "Моды", "Нажмите на плитку: откроется мод с описанием и настройками. Тумблер на плитке включает мод сразу.");
    let own: &[&str] = if emv { &["vin", "haze", "venator", "violet", "theme", "voice"] } else { &["snow"] };
    let mut entries: Vec<Entry> = own.iter().copied()
        .filter(|&k| k != "theme" || !m.hud_enabled())
        .map(Entry::Own).collect();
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
            if mods::is_akella(e) {entries.insert(0,Entry::Item(e.clone()));} else {entries.push(Entry::Item(e.clone()));}
        }
    }
    let cols = ((ui.available_width() / 220.0) as usize).max(1);
    let w = ((ui.available_width() - 12.0 * (cols - 1) as f32 - 4.0) / cols as f32).floor();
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
                    let (title, text, badge) = own_info(k);
                    let on = match *k {
                        "vin" => m.s("vin") != "off",
                        "haze" => m.b("mod.haze") || m.b("mod.haze.voice"),
                        "venator" => m.b("mod.venator"),
                        "violet" => m.b("mod.violet"),
                        "snow" => m.b("snow.off"),
                        "theme" => m.b("theme"),
                        _ => m.b("voice"),
                    };
                    let img = own_image(k);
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
    if m.eng.items().iter().any(|e| mods::is_akella(e) && mods::s(e,"id")==id) {
        crate::akella::update(m,on,None);
        return;
    }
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
    let own = on && crate::solo::item_on(m, id, None);
    crate::solo::apply(m, own);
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
    let look = look_of(m, e);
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
        if let Some(look) = look {
            ui.label(t(look, 12.0, ACCT));
        }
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
            o["parts"][k.as_str()] = v.into();
        }
        let own = v && crate::solo::item_on(m, &id, Some(&k));
        crate::solo::apply(m, own);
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
    // HUD могли сменить через поиск, пока была открыта страница темы.
    if key == "own:theme" && m.hud_enabled() {
        m.detail = None;
        return;
    }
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
        title = own_info(&key[4..]).0.into();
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
    });
    ui.add_space(8.0);
            egui::ScrollArea::vertical().id_salt(&key).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 20.0);
                let cover = if builtin { own_image(&key[4..]) } else { item_images(&items[0]).into_iter().next() };
                let (note, sub) = if builtin { let i = own_info(&key[4..]); (i.1, i.2) } else { (mods::s(&items[0], "note"), mods::s(&items[0], "kind")) };
                hero(ui, cover.as_deref(), &title, sub);
                ui.add_space(8.0);
                if !note.is_empty() {
                    ui.add(egui::Label::new(t(note, 14.0, TXT)).wrap());
                    ui.add_space(8.0);
                }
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
                if mods::is_akella(&items[0]) {
                    crate::akella::page(m,ui,&items[0]);
                    return;
                }
                let imgs = item_images(&items[0]);
                if !imgs.is_empty() {
                    m.pictures(ui, imgs);
                    ui.add_space(8.0);
                }
                let grp = key.starts_with("grp:");
                for e in &items {
                    Frame::new().fill(CARD).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        item_controls(m, ui, e, grp);
                    });
                    ui.add_space(4.0);
                }
                view_block(m, ui, &key);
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

/// Кнопка переноса нужна, только пока стоит Deadlock Mod Manager и в addons лежит то, что ещё не перенесено.
pub fn can_import(m: &Main) -> bool {
    // сам менеджер на компьютере или его список в addons
    let installed = std::env::var("APPDATA").is_ok_and(|a| std::path::Path::new(&a).join("dev.stormix.deadlock-mod-manager").exists());
    m.eng.game.is_some() && (installed || std::path::Path::new(&format!("{}/.dmm.json", m.eng.addons)).exists()) && !foreign(m).is_empty()
}

/// Файлы модов в addons, которые поставило не приложение.
fn foreign(m: &Main) -> Vec<String> {
    let own: HashSet<String> = m.eng.owned().keys().filter_map(|k| k.parse::<i64>().ok()).map(|k| format!("pak{k:02}_dir.vpk")).collect();
    let mut cand: Vec<String> = std::fs::read_dir(&m.eng.addons).map(|rd| rd.flatten().filter_map(|d| d.file_name().into_string().ok()).collect()).unwrap_or_default();
    cand.retain(|f| f.ends_with("_dir.vpk") && !own.contains(f));
    cand.sort();
    cand
}
/// Моды из addons сами появляются в «Моих модах» и возвращаются в игру; если есть общие файлы — говорим и чиним.
/// loud: нажали кнопку, отвечаем всегда. check_all: искать проблемы, даже когда нового не нашлось.
pub fn sync_addons(m: &mut Main, loud: bool, check_all: bool) {
    // в песочнице разработки сами ничего не трогаем
    if !loud && std::env::var("MYLOCK_DATA").is_ok() {
        return;
    }
    if m.eng.game.is_none() || crate::engine::game_running() {
        if loud {
            msg_err(if m.eng.game.is_none() { "Папка Deadlock не найдена. Нажмите на надпись под логотипом, чтобы указать её." } else { "Deadlock запущен. Закройте игру и нажмите кнопку снова." });
        }
        return;
    }
    // настройки слетели: перенос модов применил бы всё сам, а это решает пользователь
    if !loud && m.eng.lost() {
        return;
    }
    let before: HashSet<String> = m.eng.items().iter().map(|e| mods::s(e, "id").to_string()).collect();
    let n = adopt_foreign(m);
    if loud {
        // после переноса сразу показываем, что получилось
        m.tab = 2;
        m.detail = None;
    }
    // оригиналы уехали в резервные — моды сразу кладём обратно уже под приложением
    if n > 0 {
        m.apply_mods();
    }
    // свой HUD-мод поверх HUD++ смешивается с ним (белые пятна на карте): спрашиваем, что оставить
    if m.hud_enabled() && !m.b("customlock") && !crate::app::dlg_open() {
        let store = m.eng.store();
        let huds: Vec<String> = m.eng.items().iter()
            .filter(|e| !before.contains(mods::s(e, "id")) && mods::enabled(e) && is_hud(&store.paths(e)))
            .map(|e| mods::s(e, "id").to_string())
            .collect();
        if !huds.is_empty() {
            crate::app::ask("Два HUD сразу", "Вы перенесли свой HUD-мод, а в VASU+ выбран HUD++. Вместе они смешиваются: на карте бывают белые пятна, интерфейс ломается. Что оставить?", crate::app::Act::ImportHud(huds));
            return;
        }
    }
    let auto = m.eng.autofix();
    // окно с ошибкой переноса не затираем
    if crate::app::dlg_open() || (n == 0 && !loud && (!check_all || auto)) {
        return;
    }
    let store = m.eng.store();
    let (mut seen, mut lines) = (std::collections::BTreeSet::new(), vec![]);
    for e in m.eng.items().iter().filter(|e| mods::enabled(e)) {
        let name = mods::s(e, "name").to_string();
        for (who, files, _) in store.conflicts(m.eng.items(), e, &m.eng.addons) {
            let mut pair = [name.clone(), who.clone()];
            pair.sort();
            if seen.insert(pair) {
                lines.push(format!("• «{name}» и «{who}»: общих файлов {files}"));
            }
        }
    }
    let head = if n > 0 { format!("Перенесено модов: {n}. Они в «Моих модах».") } else { "Все моды уже в «Моих модах».".to_string() };
    if lines.len() > 8 {
        let rest = lines.len() - 8;
        lines.truncate(8);
        lines.push(format!("…и ещё {rest}"));
    }
    if lines.is_empty() {
        msg_info(&format!("{head}\n\nПроблем не найдено."));
    } else if auto {
        msg_info(&format!("{head}\n\nУ модов были общие файлы, автоисправление их уберёт:\n{}", lines.join("\n")));
    } else {
        crate::app::ask("Нужен фикс", &format!("{head}\n\nМоды мешают друг другу:\n{}\n\nИсправить сейчас?", lines.join("\n")), crate::app::Act::FixConflicts);
    }
}
/// Мод меняет сам интерфейс (макеты, стили, скрипты), а не только картинки и значки.
fn is_hud(paths: &[String]) -> bool {
    paths.iter().any(|p| ["panorama/layout/", "panorama/styles/", "panorama/scripts/"].iter().any(|d| p.starts_with(d)))
}

/// Номер мода на GameBanana из имени перенесённого мода: «562166_pak20» или «… (GameBanana 562166)».
fn dmm_page(name: &str) -> Option<String> {
    let id = match name.rsplit_once(" (GameBanana ") {
        Some((_, t)) => t.strip_suffix(')')?,
        None => name.split_once('_')?.0,
    };
    // shortcut: DMM не пишет раздел, считаем страницу «Mod»; для раздела Sound понадобится его тип
    ((4..=8).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())).then(|| format!("Mod/{id}"))
}

/// Перенесённые из Deadlock Mod Manager моды привязываем к их странице: тогда у них описание и скриншоты.
fn link_dmm(m: &mut Main) {
    let mut changed = false;
    for e in m.eng.items_mut() {
        if mods::s(e, "gb").is_empty() && mods::s(e, "note") == "Перенесён из addons" {
            if let Some(key) = dmm_page(mods::s(e, "name")) {
                e["gb"] = key.into();
                changed = true;
            }
        }
    }
    if changed {
        m.eng.save();
    }
}

#[cfg(test)]
#[test]
fn clearing_search_restores_list() {
    // без Db::default(): тот обращается к папке данных
    let mut d = Db { kind: "Mod".into(), cat: "0".into(), heroes: BTreeSet::new(), sort: String::new(), q: String::new(), adult: false, view: String::new(),
        page: 0, gen: 0, recs: vec![], total: 0, info: String::new(), started: false, thumbs: HashMap::new(), busy: HashMap::new(), pick: None, ask3d: None, look: HashMap::new(), open: None, titled: HashSet::new(), asked: Default::default(), home: None };
    assert!(!d.home_back());
    (d.recs, d.total, d.page) = (vec![(Value::from(1), "Mod".into())], 99, 3);
    d.q = "haze".into();
    assert!(!d.home_back());
    d.recs = vec![(Value::from(2), "Mod".into())];
    d.q = "haze 2".into();
    assert!(!d.home_back());
    d.q.clear();
    assert!(d.home_back());
    assert_eq!((d.recs[0].0.clone(), d.total, d.page), (Value::from(1), 99, 3));
    // фильтр сменили во время поиска: старый список не подходит
    d.q = "haze".into();
    assert!(!d.home_back());
    d.adult = true;
    d.q.clear();
    assert!(!d.home_back());
}

#[test]
fn hud_mods() {
    assert!(is_hud(&["panorama/styles/hud_minimap.vcss_c".into()]));
    assert!(!is_hud(&["panorama/images/icon.vtex_c".into(), "sounds/a.vsnd_c".into()]));
}

#[test]
fn dmm_names() {
    assert_eq!(dmm_page("562166_pak20").as_deref(), Some("Mod/562166"));
    assert_eq!(dmm_page("echo (GameBanana 727670)").as_deref(), Some("Mod/727670"));
    assert_eq!(dmm_page("pak08"), None);
    assert_eq!(dmm_page("2_hair_red"), None);
}

/// Все паки в addons, которые поставило не приложение (руками, Deadlock Mod Manager, старые слоты), переносим в приложение:
/// оригинал уходит в резервные, мод появляется в списке с переключателем. Включён, если игра его грузила. Возвращает число перенесённых.
pub fn adopt_foreign(m: &mut Main) -> usize {
    link_dmm(m);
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
    let cand = foreign(m);
    let owned = m.eng.owned();
    let live = regex::Regex::new(r"^pak\d\d_dir\.vpk$").unwrap();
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
        link_dmm(m);
        m.mods_changed();
    }
    n
}
