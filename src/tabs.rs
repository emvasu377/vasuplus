//! Вкладки «Оптимизация», «Мои моды», «Графика» и «Урон».
use crate::app::{Main, Msg};
use crate::engine::{self, arr, vs};
use crate::ui::*;
use crate::catalog;
use egui::{Align, Color32, CornerRadius, Layout, Sense, Stroke, Ui, Vec2};
use serde_json::Value;

fn find(list: &[Value], id: &str) -> Value {
    list.iter().find(|x| vs(x, "id") == id).cloned().unwrap_or(Value::Null)
}

impl Main {
    /// Карточка: key даёт переключатель справа, f дорисовывает правую часть (true) и низ (false).
    pub fn card(&mut self, ui: &mut Ui, c: Card, key: Option<&str>, mut f: impl FnMut(&mut Main, &mut Ui, bool)) {
        c.show(ui, |ui, right| {
            if right {
                if let Some(k) = key {
                    self.sw(ui, k);
                    ui.add_space(12.0);
                }
            } else if let Some(k) = key {
                let (text, color) = self.state_line(k);
                ui.label(tb(text, 12.0, color));
                self.was_line(ui, k);
            }
            f(self, ui, right);
        });
    }
    /// Пока стоит чужой конфиг: что задано в нём и что было у вас. Отличия цветом: включил зелёным, выключил жёлтым.
    fn was_line(&self, ui: &mut Ui, k: &str) {
        let tr = crate::i18n::tr;
        let word = |on: bool| tr(if on { "включено" } else { "выключено" });
        let num = |v: &Value| v.as_f64().map_or_else(|| v.to_string(), |x| format!("{}", (x * 100.0).round() / 100.0));
        let slider = k == "view.dist" || k == "fov.auto";
        let was = if slider { self.eng.cfg_old(k).map(|v| num(&v)) } else { self.eng.cfg_was(k).map(word) };
        let Some(was) = was else { return };
        let says = self.eng.cfg_says(k).map(|v| v.as_bool().map_or_else(|| (num(&v), true), |on| (word(on), on)));
        if let (Some((v, on)), Some(n)) = (says, self.eng.cfg_who()) {
            let c = if v == was { MUT } else if on { GOOD } else { WARN };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(tb("В конфиге", 12.0, c));
                // ник крупнее и на плашке, чтобы было видно, чей конфиг
                ui.label(egui::RichText::new(format!(" {n} ")).font(crate::ui::bold(14.0)).color(Color32::WHITE).background_color(ACC));
                ui.label(egui::RichText::new(v).font(crate::ui::bold(13.0)).color(c));
            });
        }
        ui.label(tb(format!("{}: {was}", tr("У вас было")), 11.0, MUT));
    }
    /// Что сейчас с пунктом: стоит он в игре или нет, и ждёт ли переключение «Применить».
    fn state_line(&self, k: &str) -> (&'static str, Color32) {
        let on = self.b(k);
        if k.starts_with("tab.") {
            return if on { ("● Вкладка включена", ACCT) } else { ("○ Вкладка выключена", MUT) };
        }
        if k == "mod.hitflash" {
            return if on { ("● Включено", ACCT) } else { ("○ Выключено", MUT) };
        }
        let live = self.eng.state.get("applied").and_then(|a| a.get(k)).and_then(Value::as_bool).unwrap_or(false);
        let fps = ["opt.", "fps.", "part.", "eng.", "fog.off", "phys."].iter().any(|p| k.starts_with(p));
        match (on, live) {
            (true, true) if fps => ("● Применено: даёт FPS", ACCT),
            (true, true) => ("● Применено", ACCT),
            (true, false) => ("◌ Включено, но ещё не в игре: нажмите «Применить»", WARN),
            (false, true) => ("◌ Выключено, но ещё стоит в игре: нажмите «Применить»", WARN),
            (false, false) if fps => ("○ Не применено: в игре как обычно, без прибавки FPS", MUT),
            (false, false) => ("○ Не применено: в игре как обычно", MUT),
        }
    }
    /// Компактная плитка: название и тумблер, одно предложение, состояние. Полный текст в подсказке.
    fn tile(&mut self, ui: &mut Ui, c: Card, key: &str) {
        let full = ui.data(|d| d.get_temp::<f32>(egui::Id::new("vasu_tilew"))).unwrap_or(ui.available_width());
        let cols = (((full + 8.0) / 300.0) as usize).max(1);
        let w = (((full - 8.0 * (cols - 1) as f32) / cols as f32).floor() - 1.0).max(200.0);
        // wrapped-раскладка решает перенос до того, как плитка задала ширину: ряды разрываем сами
        let nid = egui::Id::new("vasu_tilen");
        let n = ui.data(|d| d.get_temp::<usize>(nid)).unwrap_or(0);
        if n > 0 && n % cols == 0 {
            ui.end_row();
        }
        ui.data_mut(|d| d.insert_temp(nid, n + 1));
        // все плитки ряда одной высоты: берём наибольшую, измеренную раньше (первый кадр подгоняется сам)
        let tid = ui.data(|d| d.get_temp::<egui::Id>(egui::Id::new("vasu_tilesid"))).unwrap_or(egui::Id::NULL);
        let rid = tid.with((n / cols, full as i32));
        let rowh = ui.data(|d| d.get_temp::<f32>(rid)).unwrap_or(0.0);
        // rowh: наибольшая «естественная» высота содержимого в ряду (без добавленного запаса), поэтому рост не накапливается
        let inner_h = rowh.max(84.0);
        let mut natural = 0.0f32;
        let (state, color) = self.state_line(key);
        let on = self.b(key);
        let all = if c.warn.is_empty() { tr(c.text) } else { format!("{}\n⚠ {}", tr(c.text), tr(c.warn)) };
        let r = egui::Frame::new().fill(if on { hex(0x2a1422) } else { CARD }).stroke(Stroke::new(1.0, if on { ACC } else { CARD2 }))
            .corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                ui.set_width(w - 22.0);
                ui.set_min_height(inner_h);
                // родитель переносит по горизонтали: содержимое плитки явно сверху вниз
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(tb(c.title, 14.0, TXT)).wrap());
                    if !c.badges.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for (b, k) in c.badges.iter().take(2) {
                                badge(ui, b, k);
                            }
                        });
                    }
                    // кадр из игры, если он есть: lib/prev_f_<ключ>.png; щелчок открывает крупно
                    let fp = format!("{}/prev_f_{}.png", engine::lib(), key.trim_start_matches("hud."));
                    if std::path::Path::new(&fp).is_file() {
                        let iw = w - 26.0;
                        ui.add_space(2.0);
                        crate::ui::shot(ui, &fp, Vec2::new(iw, (iw * 9.0 / 16.0).round()));
                    }
                    ui.add(egui::Label::new(rich(&short(&tr(c.text)), 12.5, hex(0xc4b8bf))).wrap());
                    if !c.warn.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(format!("⚠ {}", short(&tr(c.warn)))).font(crate::ui::bold(11.5)).color(WARN)).wrap());
                    }
                    self.was_line(ui, key);
                    // статус и тумблер прижаты к низу плитки, у всех плиток ряда на одной линии
                    let before = ui.min_rect().height();
                    ui.add_space((inner_h - before - 28.0).max(4.0));
                    // как в Merno: слева статус, справа переключатель внизу плитки
                    let bottom = ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // галочка вместо переключателя: плитка целиком нажимается
                            let (rc, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                            ui.painter().rect_filled(rc, CornerRadius::same(5), if on { ACC } else { CARD2 });
                            ui.painter().rect_stroke(rc, CornerRadius::same(5), Stroke::new(1.5, if on { ACC } else { MUT }), egui::StrokeKind::Inside);
                            if on {
                                ui.painter().text(rc.center(), egui::Align2::CENTER_CENTER, "✓", font(16.0), Color32::WHITE);
                            }
                            ui.add(egui::Label::new(tb(state, 11.5, color)).wrap());
                        });
                    }).response.rect.height();
                    natural = before + 4.0 + bottom;
                });
            });
        if natural > rowh + 0.5 {
            ui.data_mut(|d| d.insert_temp(rid, natural));
            ui.ctx().request_repaint();
        }
        let resp = r.response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(all);
        if resp.clicked() {
            if key == "mod.hitflash" {
                self.set_hitflash(!on);
            } else {
                self.set(key, !on);
            }
        }
    }
    fn seg_card(&mut self, ui: &mut Ui, c: Card, key: &str, opts: &[(&str, &str)]) {
        self.card(ui, c, None, |m, ui, r| if r { m.seg_key(ui, key, opts) });
    }

    /// Ряд кадров lib/prev_<prefix><k>.png, выбранный обведён; возвращает нажатый вариант.
    fn preview(&self, ui: &mut Ui, opts: &[(&str, &str)], cur: &str, prefix: &str) -> Option<String> {
        let mut out = None;
        // кадры есть не у всех вариантов (или нет вовсе): без картинки плитку не рисуем, выбор остаётся на кнопках
        let shots: Vec<_> = opts.iter().map(|(k, l)| (k, l, format!("{}/prev_{prefix}{k}.png", engine::lib()))).filter(|x| std::path::Path::new(&x.2).is_file()).collect();
        if shots.is_empty() {
            // кадров нет: варианты списком друг под другом, компактные строки по ширине текста
            ui.add_space(6.0);
            for (k, label) in opts {
                let on = *k == cur;
                let r = egui::Frame::new().fill(if on { hex(0x3a1a2c) } else { CARD2 }).stroke(Stroke::new(1.0, if on { ACC } else { CARD2 }))
                    .corner_radius(CornerRadius::same(4)).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
                        ui.label(t(format!("{}  {label}", if on { "●" } else { "○" }), 13.0, if on { ACCT } else { TXT }));
                    }).response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                glow(ui, &r);
                if r.clicked() && !on {
                    out = Some(k.to_string());
                }
                ui.add_space(2.0);
            }
            return out;
        }
        ui.add_space(8.0);
        // четыре кадра ставим 2×2
        let (cols, w) = crate::app::grid(ui, shots.len(), 328.0);
        let img = Vec2::new(w - 8.0, ((w - 8.0) * 9.0 / 16.0).round());
        for row in shots.chunks(cols) {
        ui.horizontal(|ui| {
            for (k, label, fp) in row {
                let on = **k == cur;
                // кнопка вне карточки: клик по всей карточке иначе перехватывает её нажатие
                ui.allocate_ui_with_layout(Vec2::new(w, img.y + 82.0), Layout::top_down(Align::Center), |ui| {
                    let r = egui::Frame::new().stroke(Stroke::new(2.0, if on { ACC } else { CARD })).corner_radius(CornerRadius::same(6)).inner_margin(2).show(ui, |ui| {
                        ui.allocate_ui_with_layout(Vec2::new(img.x, 0.0), Layout::top_down(Align::Center), |ui| {
                            ui.add(egui::Image::new(format!("file:///{fp}")).fit_to_exact_size(img).corner_radius(6));
                            ui.label(t(**label, 12.0, MUT));
                        });
                    }).response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    glow(ui, &r);
                    if r.clicked() {
                        out = Some(k.to_string());
                    }
                    if btn(ui, "🔍 Открыть").clicked() {
                        zoom(ui.ctx(), fp);
                    }
                });
            }
        });
        }
        out
    }

    /// Быстрые значения отдельным рядом, подписи кнопок не переносятся.
    fn quick(&mut self, ui: &mut Ui, vals: &[f64], key: &str, std_key: &str) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.label(t("Быстро:", 13.0, MUT));
            for v in vals {
                if btn(ui, &format!("{v:.2}")).clicked() {
                    self.sel.insert(std_key.into(), false.into());
                    self.set(key, *v);
                }
            }
        });
    }
}

/// Сворачиваемая группа пунктов: заголовок-кнопка в рамке, видно, что на неё можно нажать.
fn group(ui: &mut Ui, title: &str, sub: &str, open: bool, f: impl FnOnce(&mut Ui)) {
    ui.add_space(6.0);
    let id = egui::Id::new(("vasu_group", title));
    let mut on = ui.data_mut(|d| *d.get_persisted_mut_or(id, open));
    let r = egui::Frame::new().fill(if on { hex(0x2a1422) } else { CARD }).stroke(Stroke::new(1.0, if on { ACC } else { CARD2 }))
        .corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.style_mut().interaction.selectable_labels = false;
            ui.horizontal(|ui| {
                ui.label(tb(if on { "▾" } else { "▸" }, 16.0, ACCT));
                ui.label(tb(title, 16.0, TXT));
                if !sub.is_empty() {
                    ui.add(egui::Label::new(t(sub, 12.0, MUT)).truncate());
                }
            });
        }).response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.clicked() {
        on = !on;
        ui.data_mut(|d| d.insert_persisted(id, on));
    }
    // переход из «Конфигов»: прокрутить к группе
    if ui.data(|d| d.get_temp::<String>(egui::Id::new("vasu_goto"))).as_deref() == Some(title) {
        ui.data_mut(|d| d.remove_temp::<String>(egui::Id::new("vasu_goto")));
        r.scroll_to_me(Some(Align::TOP));
    }
    if on {
        ui.add_space(4.0);
        ui.indent(id, |ui| f(ui));
    }
}

/// Кнопка раскрытия вложенного списка внутри карточки.
fn fold(ui: &mut Ui, id: &str, label: &str, f: impl FnOnce(&mut Ui)) {
    let id = egui::Id::new(("vasu_fold", id));
    let mut on = ui.data_mut(|d| *d.get_persisted_mut_or(id, false));
    if btn(ui, &format!("{} {}", if on { "▾" } else { "▸" }, tr(label))).clicked() {
        on = !on;
        ui.data_mut(|d| d.insert_persisted(id, on));
    }
    if on {
        f(ui);
    }
}

/// Картинка из lib, подогнанная по ширине, с кнопкой «Открыть».
/// Крупный заголовок раздела в цветной рамке.
fn section_banner(ui: &mut Ui, title: &str, text: &str, fill: Color32, edge: Color32) {
    ui.add_space(18.0);
    egui::Frame::new().fill(fill).stroke(Stroke::new(1.5, edge)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(tb(title, 24.0, Color32::WHITE));
        ui.add(egui::Label::new(rich(text, 13.5, hex(0xd8ced4))).wrap());
    });
    ui.add_space(4.0);
}

fn shot(ui: &mut Ui, name: &str, caption: &str) {
    let fp = format!("{}/prev_{name}.png", engine::lib());
    if !std::path::Path::new(&fp).is_file() {
        return;
    }
    let w = ui.available_width().min(420.0);
    ui.add_space(6.0);
    ui.add(egui::Image::new(format!("file:///{fp}")).fit_to_exact_size(Vec2::new(w, (w * 9.0 / 16.0).round())).corner_radius(6));
    ui.horizontal(|ui| {
        ui.add(egui::Label::new(t(caption, 12.0, MUT)).wrap());
        if btn(ui, "🔍 Открыть").clicked() {
            zoom(ui.ctx(), &fp);
        }
    });
}
/// Ряд плиток: сами переносятся на следующую строку.
fn tiles(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    let full = ui.available_width();
    ui.data_mut(|d| d.insert_temp(egui::Id::new("vasu_tilew"), full));
    ui.data_mut(|d| d.insert_temp(egui::Id::new("vasu_tilen"), 0usize));
    let tid = ui.next_auto_id();
    ui.data_mut(|d| d.insert_temp(egui::Id::new("vasu_tilesid"), tid));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        f(ui);
    });
}

/// Короткая фраза для плитки: первое предложение; если длинное, режется по запятой или тире, чтобы не обрывать слово. Полный текст в подсказке.
pub fn short(s: &str) -> String {
    let one = s.lines().next().unwrap_or("");
    let one = one.split(". ").next().unwrap_or(one).trim_end_matches('.');
    const MAX: usize = 90;
    if one.chars().count() <= MAX {
        return one.to_string();
    }
    let head: String = one.chars().take(MAX).collect();
    // самая ранняя запятая, тире, двоеточие или скобка (не короче 25 знаков), чтобы не оборвать фразу внутри скобок
    let first = [", ", " — ", "; ", ": ", " ("].iter().filter_map(|sep| head.match_indices(sep).map(|(i, _)| i).find(|i| head[..*i].chars().count() >= 25)).min();
    if let Some(i) = first {
        return head[..i].to_string();
    }
    let cut = head.rfind(' ').unwrap_or(head.len());
    format!("{}…", head[..cut].trim_end())
}

#[test]
fn short_text() {
    assert_eq!(short("Первое. Второе."), "Первое");
    assert_eq!(short("Без точки"), "Без точки");
    let long = "Бюджет текстур и фильтрация, малое разрешение декалей персонажей, выключены трава, мелкий мусор на земле, ветер у травы";
    assert_eq!(short(long), "Бюджет текстур и фильтрация");
    assert!(short(&"слово ".repeat(40)).ends_with('…'));
}
pub fn tab_packs(m: &mut Main, ui: &mut Ui) {
    let p = m.eng.pack.clone();
    let (base, opt) = (arr(&p, "base"), arr(&p, "option"));
    let (hud, gi) = (find(base, "hud"), find(base, "gameinfo"));
    m.banner(ui, "Оптимизация", "Настройки из паков CompLock (deadlockconfig.com). Сначала всё, что даёт FPS, по группам; ниже удобства, которые почти не влияют на кадры. Наведите на плитку: там полное описание.");
    if let Some(n) = m.eng.cfg_who() {
        wrap(ui, format!("Стоит чужой конфиг «{n}»: его параметры приложение не трогает. Свой gameinfo.gi можно вернуть во вкладке «Конфиги»."), 13.0, ACCT);
    }
    if btn(ui, "Обновить данные паков").clicked() {
        let (mut eng, tx, ctx) = (m.eng.clone(), m.tx.clone(), m.ctx.clone());
        std::thread::spawn(move || {
            let s = match eng.refresh_pack() {
                Ok(()) => "данные паков обновлены с сайта; перезапустите приложение, чтобы новые пункты появились в списке".to_string(),
                Err(e) => format!("не удалось обновить данные паков: {e}"),
            };
            let _ = tx.send(Msg::Log(s));
            ctx.request_repaint();
        });
    }
    let feats = |m: &mut Main, ui: &mut Ui, ks: &[&str]| {
        tiles(ui, |ui| {
            for (k, _, title, desc, _) in catalog::HUD_FEATS.iter().filter(|f| ks.contains(&f.0)) {
                m.tile(ui, Card::new(title, desc), &format!("hud.{k}"));
            }
        });
    };
    section_banner(ui, "Что даёт FPS", "Только то, что реально прибавляет кадры: проценты на плитках, среднее и 1% low. Сгруппировано: движок, частицы, свет, текстуры, физика, ткани.", hex(0x12281e), hex(0x3fbf7f));
    // --- движок ---
    group(ui, "Движок", "Меньше работы на кадр, картинка почти не меняется. Каждый пункт можно выключить отдельно.", true, |ui| {
        let eg = catalog::eng_groups(&engine::lib());
        let mut keys = vec!["opt.soundcap".to_string()];
        keys.extend(catalog::ENG_GROUPS.iter().map(|g| format!("eng.{}", g.0)));
        m.master_btns(ui, &keys);
        m.card(ui, Card::new(vs(&gi, "title"), "Основные настройки движка CompLock. Ставятся всегда; ниже их можно разобрать по группам.").badges(Main::gain_badges(&gi, None)), None, |_, _, _| {});
        tiles(ui, |ui| {
            m.tile(ui, Card::new("Ограничение обновления звуков",
                "Звук каждого играющего звука обновляется раз в 15–17 мс, как серверный тик 64 Гц, со сдвигом по времени. Обычно движок пересчитывает пространственный звук на каждом кадре; в драке их около 80. Новые звуки стартуют мгновенно.\nАвтор: HoppCX").badges(Main::gain_badges(&find(opt, "soundcap"), None)), "opt.soundcap");
            for (gid, _, title, text) in catalog::ENG_GROUPS.iter().filter(|g| g.0 != "view") {
                let n = eg.get(*gid).map_or(0, |v| v.len());
                m.tile(ui, Card::new(title, text).badges(vec![(format!("{n} парам."), "mut")]), &format!("eng.{gid}"));
            }
        });
        if let Some((gid, _, title, text)) = catalog::ENG_GROUPS.iter().find(|g| g.0 == "view") {
            let n = eg.get(*gid).map_or(0, |v| v.len());
            m.card(ui, Card::new(title, text).badges(vec![(format!("{n} парам."), "mut")]), Some("eng.view"), |m, ui, right| {
                if right {
                    return;
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Дальность прорисовки:", 13.0, TXT));
                    for d in [4500.0, 7000.0] {
                        let on = m.f("view.dist") == d;
                        if pill_btn(ui, &format!("{d:.0}"), if on { ACC } else { CARD2 }, if on { ONACC } else { TXT }, 13.0, Vec2::new(10.0, 4.0)).clicked() {
                            m.set("view.dist", d as i64);
                        }
                    }
                    ui.label(t("вручную:", 13.0, MUT));
                    m.number(ui, "view.dist", 2000.0, 20000.0, 500.0, true, &|v| format!("{v:.0}"));
                });
                m.was_line(ui, "view.dist");
                ui.add_space(4.0);
                ui.add(egui::Label::new(t("Больше значение: дальние здания и герои видны дальше, но FPS может немного упасть. Меньше: дальнее обрезается, FPS чуть выше. В игре без модов: 4500 для размера карты и 6000 для дальности.", 12.0, MUT)).wrap());
            });
        }
    });
    // --- эффекты ---
    group(ui, "Частицы и эффекты", "Меньше отрисовки. Внешний вид меняется.", false, |ui| {
        let pp = find(opt, "particles");
        let keys: Vec<String> = catalog::PGROUPS.iter().map(|g| format!("part.{}", g.0)).collect();
        m.master_btns(ui, &keys);
        let cur = m.s("particles");
        let ch = arr(&pp, "choice").iter().find(|c| vs(c, "id") == cur).cloned();
        let popts: Vec<(String, String)> = arr(&pp, "choice").iter().map(|c| (vs(c, "id").to_string(), catalog::ptracer(vs(c, "id")).0.to_string())).collect();
        let tracers = arr(&pp, "choice").iter().map(|c| { let (a, b) = catalog::ptracer(vs(c, "id")); format!("{}: {}", tr(a), tr(b)) }).collect::<Vec<_>>().join("  ·  ");
        m.card(ui, Card::new("Урезанные частицы",
            "Способности, предметы, взрывы и подбираемые предметы теряют свечение, вспышки, искры и дым; боссы только когда стоят или умирают. \
На карте пропадают туман, пар, дым и блики фонарей, при движении нет пыли, а оставшиеся декорации рисуют вдвое меньше частиц. \
Формы и предупреждающие кольца остаются. Ниже можно включить урезание отдельно для каждой группы.\nАвтор: HoppCX и jcStani")
            .warn("Будет плохо видно 1-й спелл Paige и огненную дорожку Infernus.").badges(Main::gain_badges(&pp, ch.as_ref())), None, |m, ui, r| {
            if r {
                let o: Vec<(&str, &str)> = popts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                m.seg_key(ui, "particles", &o);
            } else {
                wrap(ui, format!("Трассы: {tracers}"), 13.0, MUT);
            }
        });
        tiles(ui, |ui| {
            for (gid, title, text, _) in catalog::PGROUPS {
                let w = if *gid == "abil" { "Будет плохо видно 1-й спелл Paige и огненную дорожку Infernus." } else { "" };
                m.tile(ui, Card::new(title, text).warn(w), &format!("part.{gid}"));
            }
        });
    });
    // --- свет ---
    group(ui, "Свет и туман", "Яркость, туман, снег.", false, |ui| {
        m.master_btns(ui, &["opt.brighterlighting".into(), "fog.off".into()]);
        tiles(ui, |ui| {
            m.tile(ui, Card::new("Убрать туман", "Градиентный, кубмап и объёмный туман не рисуются."), "fog.off");
            m.tile(ui, Card::new("Яркое освещение", "Светлее и площе: без виньетки, лишнего блума, свечения ламп и бури. Виньетка, локальная экспозиция и блум делают \
полноэкранные проходы каждый кадр; перенастроенный тонмап сохраняет яркость, а уменьшенные облака воронки режут лишнюю прозрачность.\nАвтор: BreadRollius")
                .badges(Main::gain_badges(&find(opt, "brighterlighting"), None)), "opt.brighterlighting");
        });
        snow_card(m, ui);
    });
    // --- текстуры ---
    group(ui, "Текстуры", "Что менять в текстурах и что оставить как в игре.", false, |ui| {
        m.master_btns(ui, &["opt.lowdetailmap".into()]);
        tiles(ui, |ui| {
            m.tile(ui, Card::new("Низкая детализация карты", "По умолчанию не применяется: объекты теряют детали и становятся плоскими. 414 текстур и 676 материалов заменены лёгкими версиями: \
дорога без разметки, тёмные билборды, проще материалы. Меньшие текстуры занимают меньше видеопамяти и пропускной способности, простые материалы дешевле считать.\nАвтор: jcStani")
                .badges(Main::gain_badges(&find(opt, "lowdetailmap"), None)), "opt.lowdetailmap");
            m.tile(ui, Card::new("Не ухудшать текстуры", "Часть настроек движка из «World detail» урезает текстуры: бюджет видеопамяти, фильтрацию (резкость под углом) \
и разрешение декалей. Включено: эти пять параметров не записываются, текстуры как в игре. Выключите, чтобы взять немного FPS ценой качества."), "keep.tex");
            m.tile(ui, Card::new("Оставить детали ковров", "Ковры и ковровые дорожки (в хидауте и на картах) не заменяются лёгкими версиями: сохраняют узор и рельеф. \
Работает вместе с «Низкой детализацией карты»; цена мала, это несколько десятков текстур из 414."), "keep.rugs");
        });
    });
    // --- физика ---
    group(ui, "Физика", "Меньше симуляции. Часть вещей перестаёт двигаться.", false, |ui| {
        m.master_btns(ui, &["opt.ragdolls".into(), "phys.props".into(), "opt.ticklines".into()]);
        tiles(ui, |ui| {
            m.tile(ui, Card::new("Убрать рэгдоллы", "Герои и крипы не падают тряпичной куклой при смерти: клиент пропускает физику рэгдоллов.")
                .warn("Игроки в ультимейте Doorman иногда исчезают.").badges(Main::gain_badges(&find(opt, "ragdolls"), None)), "opt.ragdolls");
            m.tile(ui, Card::new("Ломающиеся предметы без обломков", "Бочки, ящики и прочее ломаются, но осколки не создаются (props_break_max_pieces_perframe = 0)."), "phys.props");
            m.tile(ui, Card::new("Убрать деления на полоске HP", "Для своих полосок без делений. Обычно движок создаёт и раскладывает панель на каждый шаг здоровья, даже если деления скрыты стилем; шаг в миллион это отключает.")
                .warn("Убирает деления и у обычных полосок.").badges(Main::gain_badges(&find(opt, "ticklines"), None)), "opt.ticklines");
        });
    });
    // --- ткань ---
    group(ui, "Ткани", "Плащи, юбки и платья убраны у выбранных героев.", false, |ui| {
        m.card(ui, Card::new("Симуляция ткани", "Плащи, юбки и платья убраны у героев, у которых они есть. Симуляция ткани считается каждый кадр; \
простое отключение замораживает плащи в позе покоя, поэтому они вырезаются из моделей. Волосы, хвосты и ремни остаются неподвижными. Выберите героев ниже. Заодно убирает затенение на моделях героев, NPC и предметов.\nАвтор: HoppCX")
            .warn("Несовместимо с модами, заменяющими модели героев.").badges(Main::gain_badges(&find(opt, "cloth"), None)), None, |_, _, _| {});
        m.card(ui, Card::new("Убрать ткань у героев", "Малиновые: у этих героев ткани не будет. Серые: остаются как в игре."), None, |m, ui, r| {
            if r {
                return;
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let all = |m: &mut Main, on: bool| for h in catalog::HEROES { m.set(&format!("cloth.{}", h.0), on) };
                if btn(ui, "Убрать у всех героев").clicked() {
                    all(m, true);
                }
                if btn(ui, "Вернуть всем как в игре").clicked() {
                    all(m, false);
                }
            });
            ui.add_space(6.0);
            egui::Grid::new("cloth").spacing(Vec2::splat(6.0)).show(ui, |ui| {
                for (i, (h, name)) in catalog::HEROES.iter().enumerate() {
                    let k = format!("cloth.{h}");
                    let mut v = m.b(&k);
                    if cloth_tile(ui, catalog::hero_icon(h), name, &mut v) {
                        m.set(&k, v);
                    }
                    if i % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
        });
    });
    // --- старое ---
    group(ui, "Прежние FPS-настройки", "Набор из gameinfo.gi вручную. По умолчанию выключен: сильно меняет картинку. Включайте по одной группе и смотрите в игре.", false, |ui| {
        let keys: Vec<String> = catalog::FPS_GROUPS.iter().map(|g| format!("fps.{}", g.0)).collect();
        m.master_btns(ui, &keys);
        tiles(ui, |ui| {
            for (id, title, text) in catalog::FPS_GROUPS {
                m.tile(ui, Card::new(title, text), &format!("fps.{id}"));
            }
        });
    });
    section_banner(ui, "Удобства", "На FPS почти не влияют: HUD++, угол обзора, миникарта, полоски. Всё это есть и в игровой панели HUD++ (меню паузы → VASU+).", hex(0x2a1422), ACC);
    // --- HUD++ ---
    group(ui, "HUD++", "Чище и легче HUD. Автор: HoppCX и jcStani", true, |ui| {
        m.card(ui, Card::new("Общий режим", "Четыре кнопки выставляют пункты ниже сразу; поменяете пункт руками, режим станет «Свой».")
            .badges(Main::gain_badges(&hud, None)), None, |m, ui, r| {
            if r {
                m.seg_key(ui, "hud.mode", &[("off", "Выкл"), ("min", "Минимум"), ("std", "Стандарт"), ("max", "Максимум"), ("custom", "Свой")]);
            } else {
                ui.add(egui::Label::new(tb(catalog::hud_mode_text(&m.s("hud.mode")), 13.0, ACCT)).wrap());
                ui.add_space(4.0);
                fold(ui, "hud_base", "Что входит всегда", |ui| {
                    for s in catalog::HUD_BASE_POINTS {
                        wrap(ui, format!("•  {s}"), 13.0, MUT);
                    }
                });
                ui.add_space(4.0);
                if btn(ui, if m.benching { "Идёт замер…" } else { "Проверить систему" }).clicked() && !m.benching {
                    m.ask_bench();
                }
            }
        });
        shot(ui, "hudbtn", "Так выглядит кнопка VASU+ в меню игры: отсюда открывается панель HUD++.");
        feats(m, ui, &["gaugesoff"]);
        ui.add_space(4.0);
        ui.add_space(6.0);
        ui.label(tb("Вкладки игровой панели HUD++ (меню паузы → VASU+): какие показывать в игре", 14.0, TXT));
        ui.add_space(2.0);
        tiles(ui, |ui| {
            for (k, title, desc) in catalog::HUD_TABS {
                m.tile(ui, Card::new(title, desc), &format!("tab.{k}"));
            }
        });
    });
    group(ui, "Полоска здоровья над героями", "Одна на выбор", false, |ui| {
        m.card(ui, Card::new("Какая полоска", "Стандартная: как в игре. Прямоугольная: ровная полоса здоровья без скосов и число HP над врагом вместо имени (мой мод, pak14). \
jcStani: лёгкие полоски без скриптов, синие у союзников, жёлтые у врагов, число HP над вражеской полоской; обновляются так же, как стандартные.")
            .badges(Main::gain_badges(&find(opt, "hpbars"), None)), None, |m, ui, r| {
            if r {
                return;
            }
            if let Some(v) = m.preview(ui, HPBAR, &m.s("hpbar"), "hp_") {
                m.set("hpbar", v);
            }
        });
    });
    group(ui, "Угол обзора (FOV)", "Параметр r_aspectratio: чем число больше, тем шире обзор по бокам", false, |ui| {
        m.card(ui, Card::new("Угол обзора", "Число от 1.00 до 4.00: чем больше, тем шире обзор по бокам."), None, |m, ui, r| {
            if r {
                return;
            }
            ui.add_space(6.0);
            // своё значение: крупное поле в яркой рамке
            egui::Frame::new().fill(hex(0x2a1422)).stroke(Stroke::new(1.5, ACC)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tb("Своё значение:", 16.0, Color32::WHITE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| m.number(ui, "fov", 1.0, 4.0, 0.05, false, &|v| format!("{v:.2}")));
                });
                ui.label(t("Впишите число и нажмите Enter, или − и +", 12.0, MUT));
            });
            ui.add_space(6.0);
            m.was_line(ui, "fov.auto");
            wrap(ui, "Стандарт игры ≈ 1.78 на 16:9. Пак CompLock: 2.15.", 13.0, MUT);
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                m.sw(ui, "fov.auto");
                ui.label(t("  Оставить стандарт игры", 13.0, TXT));
                if m.b("fov.auto") {
                    ui.label(t("значение не записывается", 13.0, WARN));
                }
            });
            m.quick(ui, &[1.78, 2.15, 2.40, 2.60], "fov", "fov.auto");            let cur = if m.b("fov.auto") { "std".to_string() } else { format!("{}", m.f("fov")) };
            if let Some(v) = m.preview(ui, &[("std", "Стандарт"), ("2.1", "2.10"), ("2.35", "2.35")], &cur, "fov_") {
                if v == "std" {
                    m.set("fov.auto", true);
                } else {
                    m.sel.insert("fov.auto".into(), false.into());
                    m.set("fov", v.parse::<f64>().unwrap_or(2.1));
                }
            }
        });
    });
    group(ui, "Верхняя панель", "Портреты героев, таймеры и покупки.", false, |ui| {
        feats(m, ui, &["missing", "rift", "names", "buys"]);
    });
    group(ui, "Миникарта", "Что показывать на значках героев.", false, |ui| {
        tiles(ui, |ui| {
            for (k, _, title, desc, _) in catalog::HUD_FEATS.iter().filter(|f| ["rings", "mmult"].contains(&f.0)) {
                m.tile(ui, Card::new(title, desc), &format!("hud.{k}"));
            }
            m.tile(ui, Card::new("Упрощённая миникарта", "Карта HUD++ без лишних деталей. Выключено: обычная карта игры (рекомендуется)."), "mm.clean");
        });
    });
    group(ui, "Предметы и полоски", "Откаты под прицелом и вид полосок заклинаний.", false, |ui| {
        feats(m, ui, &["passives", "actives"]);
        m.card(ui, Card::new("Полоски каста вместо анимации", "Простые полоски заклинания и канала вместо анимированного текста. Легче для отрисовки."), Some("hud.oldbars"), |m, ui, r| {
            if r {
                return;
            }
            let cur = if m.b("hud.oldbars") { m.s("hud.barstyle") } else { "off".into() };
            let mut opts = vec![("off", "Стандартный")];
            opts.extend_from_slice(catalog::HUD_BARSTYLES);
            if let Some(v) = m.preview(ui, &opts, &cur, "bar_") {
                m.set("hud.oldbars", v != "off");
                if v != "off" {
                    m.set("hud.barstyle", v);
                }
            }
        });
    });
    group(ui, "Прицел и попадания", "Свой прицел HUD++ и реакция на попадания.", false, |ui| {
        tiles(ui, |ui| {
            for (k, _, title, desc, _) in catalog::HUD_FEATS.iter().filter(|f| ["xh", "xflash", "xnolines", "xglow"].contains(&f.0)) {
                m.tile(ui, Card::new(title, desc), &format!("hud.{k}"));
            }
            m.tile(ui, Card::new("Белая вспышка врага при попадании", "Модель врага вспыхивает белым от пуль, хедшотов и спирита. Даёт встроенный мод VASU+ Hit Flash; в игру попадает после «Применить»."), "mod.hitflash");
        });
    });
    wrap(ui, catalog::HUD_NOTE, 12.0, MUT);
}

const HPBAR: &[(&str, &str)] = &[("std", "Стандартная"), ("rect", "Прямоугольная"), ("jc", "jcStani")];

/// Плитка героя: значок, имя, тумблер «ткань убрана».
fn cloth_tile(ui: &mut Ui, icon: i64, name: &str, on: &mut bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(210.0, 44.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr(if *on { "Ткань убрана. Нажмите, чтобы вернуть как в игре." } else { "Ткань как в игре. Нажмите, чтобы убрать." }));
    let ch = resp.clicked();
    if ch {
        *on = !*on;
    }
    let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let p = ui.painter();
    p.rect_filled(r, egui::CornerRadius::same(6), CARD2);
    let img = egui::Rect::from_center_size(egui::pos2(r.left() + 26.0, r.center().y), Vec2::splat(34.0));
    egui::Image::new(format!("file:///{}/heroes/{icon}.png", engine::lib())).paint_at(ui, img);
    let p = ui.painter();
    p.text(egui::pos2(r.left() + 50.0, r.center().y - 8.0), egui::Align2::LEFT_CENTER, tr(name), bold(13.0), TXT);
    p.text(egui::pos2(r.left() + 50.0, r.center().y + 9.0), egui::Align2::LEFT_CENTER, tr(if *on { "убрана" } else { "как в игре" }), font(11.0), if *on { ACCT } else { MUT });
    let sw = egui::Rect::from_center_size(egui::pos2(r.right() - 30.0, r.center().y), Vec2::new(42.0, 22.0));
    p.rect_filled(sw, egui::CornerRadius::same(11), Color32::from_rgb(0x3d, 0x31, 0x38).lerp_to_gamma(ACC, k));
    p.circle_filled(egui::pos2(egui::lerp(sw.left() + 11.0..=sw.right() - 11.0, k), sw.center().y), 8.0, Color32::WHITE);
    ch
}

/// Название пункта выбора и группа в «Оптимизации», где он лежит.
pub fn cfg_item(m: &Main, key: &str) -> (String, &'static str) {
    let id = key.split_once('.').map_or("", |x| x.1);
    let opt = |id: &str| vs(&find(arr(&m.eng.pack, "option"), id), "title").to_string();
    match key {
        "fog.off" => ("Убрать туман".into(), "Свет и туман"),
        "phys.props" => ("Ломающиеся предметы без обломков".into(), "Физика"),
        "fov.auto" => ("Свой угол обзора (FOV)".into(), "Угол обзора (FOV)"),
        "opt.brighterlighting" => (opt(id), "Свет и туман"),
        "opt.lowdetailmap" => (opt(id), "Текстуры"),
        "opt.ragdolls" | "opt.ticklines" => (opt(id), "Физика"),
        _ if key.starts_with("eng.") => (catalog::ENG_GROUPS.iter().find(|g| g.0 == id).map_or(key.into(), |g| g.2.into()), "Движок"),
        _ if key.starts_with("fps.") => (catalog::FPS_GROUPS.iter().find(|g| g.0 == id).map_or(key.into(), |g| g.1.into()), "Прежние FPS-настройки"),
        _ => (key.starts_with("opt.").then(|| opt(id)).filter(|s| !s.is_empty()).unwrap_or_else(|| key.into()), "Движок"),
    }
}

/// Плитка-действие: нажимается целиком, внизу подпись, что будет. Ряды и ширина те же, что у плиток-переключателей.
fn act_tile(ui: &mut Ui, title: &str, text: &str, action: &str, hot: bool) -> bool {
    let full = ui.data(|d| d.get_temp::<f32>(egui::Id::new("vasu_tilew"))).unwrap_or(ui.available_width());
    let cols = (((full + 8.0) / 300.0) as usize).max(1);
    let w = (((full - 8.0 * (cols - 1) as f32) / cols as f32).floor() - 1.0).max(200.0);
    let nid = egui::Id::new("vasu_tilen");
    let n = ui.data(|d| d.get_temp::<usize>(nid)).unwrap_or(0);
    if n > 0 && n % cols == 0 {
        ui.end_row();
    }
    ui.data_mut(|d| d.insert_temp(nid, n + 1));
    const H: f32 = 112.0;
    let r = egui::Frame::new().fill(if hot { hex(0x2a1422) } else { CARD }).stroke(Stroke::new(1.0, if hot { ACC } else { CARD2 }))
        .corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.set_width(w - 22.0);
            ui.set_min_height(H);
            ui.vertical(|ui| {
                ui.add(egui::Label::new(tb(title, 14.0, TXT)).wrap());
                ui.add(egui::Label::new(rich(&short(&tr(text)), 12.5, hex(0xc4b8bf))).wrap());
                let before = ui.min_rect().height();
                ui.add_space((H - before - 20.0).max(4.0));
                ui.add(egui::Label::new(tb(action, 12.5, ACCT)));
            });
        });
    r.response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr(text)).clicked()
}

pub fn tab_cfg(m: &mut Main, ui: &mut Ui) {
    if let Some(key) = m.cfg_open.clone() {
        return cfg_page(m, ui, &key);
    }
    m.banner(ui, "Конфиги", "Чужой gameinfo.gi: набор параметров движка, которым с вами поделился другой игрок. Он ставится в игру целиком, а ваш прежний файл сохраняется рядом, и его можно вернуть одной кнопкой. К конфигу можно приложить список модов.");
    m.cfg_catalog();
    let name = m.eng.cfg_name();
    // локальный профиль, как в Mod Manager: только ник, он подписывает ваши конфиги
    ui.horizontal(|ui| {
        ui.label(tb("Ваш профиль, ник:", 14.0, TXT));
        let nick = m.nick();
        let buf = m.bufs.entry("nick".into()).or_insert(nick.clone());
        if ui.add(egui::TextEdit::singleline(buf).hint_text(tr("например, EMVASU")).desired_width(220.0)).changed() {
            let v = buf.trim().chars().take(32).collect::<String>();
            m.eng.state["nick"] = v.into();
            m.eng.save();
        }
        ui.label(t("Хранится только у вас; подписывает конфиг, который вы выгружаете.", 12.0, MUT));
    });
    ui.add_space(4.0);
    let author = m.eng.state.get("cfg").and_then(|c| c.get("author")).and_then(|a| a.as_str()).unwrap_or_default().to_string();
    ui.label(match &name {
        Some(n) if !author.is_empty() => tb(format!("Сейчас стоит конфиг «{n}» от {author}. Ваш gameinfo.gi лежит рядом."), 14.0, ACCT),
        Some(n) => tb(format!("Сейчас стоит конфиг «{n}». Ваш gameinfo.gi лежит рядом."), 14.0, ACCT),
        None => tb("Сейчас стоит ваш gameinfo.gi, чужого конфига нет.", 14.0, MUT),
    });
    ui.add_space(4.0);
    tiles(ui, |ui| {
        if act_tile(ui, "Поставить конфиг из файла", "Файл .vasucfg от игрока VASU+ (с модами) или просто gameinfo.gi. Игра должна быть закрыта. Совпадающие пункты «Оптимизации» подстроятся, спорные выключатся.", "Выбрать файл →", false) {
            m.cfg_install();
        }
        if name.is_some() && act_tile(ui, "Вернуть мой gameinfo", "Ваш прежний gameinfo.gi встанет на место, выключенные конфигом пункты включатся обратно.", "Вернуть →", true) {
            m.cfg_restore();
        }
        if act_tile(ui, "Сохранить мой конфиг", "Ваш gameinfo.gi и список включённых модов с GameBanana в один файл .vasucfg. Сами моды в файл не кладутся.", "Сохранить →", false) {
            m.cfg_export();
        }
        if act_tile(ui, "Архив для ручной установки", "Ваши gameinfo.gi, video.txt и все моды из addons в одном zip. Тот, кому вы его дадите, поставит всё руками, без VASU+.", "Выгрузить архив →", false) {
            m.cfg_export_archive();
        }
        if act_tile(ui, "Опубликовать на GameBanana", "Одно нажатие: архив и описание (что изменено в gameinfo.gi, какие файлы) готовы, откроется страница загрузки GameBanana. Нужна ваша учётная запись, сайт сам попросит войти.", "Выгрузить →", false) {
            m.cfg_publish();
        }
    });
    let d = m.eng.cfg_diff();
    if name.is_some() && !d.is_null() {
        ui.add_space(8.0);
        let who = m.eng.cfg_who().unwrap_or_default();
        let txt = format!("Это изменения из конфига «{who}». Значений изменено: {}, параметров добавлено: {}, убрано: {}. Сравнение с вашим прежним файлом.", d["changed_n"], d["added"], d["removed"]);
        tiles(ui, |ui| {
            if act_tile(ui, "Что изменилось в gameinfo.gi", &txt, "Показать список →", true) {
                let mut s = format!("Это изменения из конфига «{who}».\nБыло → стало (первые 80 значений):");
                for c in d["changed"].as_array().into_iter().flatten() {
                    s += &format!("\n{}: {} → {}", c[0].as_str().unwrap_or(""), c[1].as_str().unwrap_or(""), c[2].as_str().unwrap_or(""));
                }
                crate::app::msg_info(&s);
            }
        });
    }
    let mut off = m.eng.cfg_off();
    // FOV из чужого конфига не выключен, а заменён его значением
    off.retain(|(k, _)| !(k == "fov.auto" && m.eng.cfg_says("fov").is_some()));
    if name.is_some() && !off.is_empty() {
        ui.add_space(10.0);
        ui.label(tb("Выключено из-за конфига: нажмите, чтобы открыть пункт", 15.0, TXT));
        tiles(ui, |ui| {
            for (k, _) in &off {
                let (title, group) = cfg_item(m, k);
                if act_tile(ui, &title, &format!("Конфиг задаёт этот параметр сам. Группа «{group}» в «Оптимизации»."), "Открыть →", false) {
                    m.cfg_goto(k);
                }
            }
        });
    }
    let mods = m.eng.cfg_mods();
    if name.is_some() && !mods.is_empty() {
        ui.add_space(10.0);
        ui.label(tb("Моды автора конфига", 15.0, TXT));
        wrap(ui, "Ставить их не обязательно. Если мод у вас уже есть, он отмечен и повторно не скачивается. Нажмите на мод: откроется его страница, «← Назад» вернёт сюда.", 12.5, MUT);
        ui.add_space(4.0);
        tiles(ui, |ui| {
            for x in &mods {
                let (gb, title) = (x["gb"].as_str().unwrap_or_default().to_string(), x["name"].as_str().unwrap_or_default().to_string());
                let have = m.eng.items().iter().any(|e| crate::mods::s(e, "gb") == gb);
                let Some((kind, rid)) = gb.split_once('/').and_then(|(k, r)| Some((k.to_string(), r.parse::<i64>().ok()?))) else { continue };
                let (text, act) = if have { ("Этот мод у вас уже есть, скачивать не нужно.", "✓ Уже есть · открыть →") } else { ("У вас этого мода нет. Можно открыть страницу и поставить.", "Открыть страницу →") };
                if act_tile(ui, &title, text, act, have) {
                    crate::db::open_page(m, kind, rid, title);
                }
            }
        });
    }
    ui.add_space(10.0);
    ui.label(tb("Готовые конфиги", 15.0, TXT));
    wrap(ui, "Из каталога Deadlock Mod Manager. Каждый файл скачан и проверен: что поставится, ставится одним нажатием, остальное помечено и не ставится.", 12.5, MUT);
    ui.add_space(4.0);
    match m.cfg_cat.clone() {
        None => wrap(ui, "Загрузка и проверка каталога…", 13.0, MUT),
        Some(Err(e)) => wrap(ui, format!("Каталог не загрузился: {e}"), 13.0, MUT),
        Some(Ok(c)) => {
            let list = cfg_list(&c);
            tiles(ui, |ui| {
                for (key, n, _, text, check) in list {
                    let ok = check.is_empty();
                    let text = if ok { format!("✓ Поставится. {text}") } else { format!("Не поставится: {check}. {text}") };
                    if act_tile(ui, &n, &text, if ok { "Открыть →" } else { "Не поставится · открыть →" }, ok) {
                        match key.strip_prefix("gb:").and_then(|id| id.parse::<i64>().ok()) {
                            Some(id) => crate::db::open_page(m, "Mod".into(), id, n),
                            None => m.cfg_open = Some(key),
                        }
                    }
                }
            });
        }
    }
}

/// Записи каталога: (ключ, название, автор, описание, причина отказа или пусто). Сначала те, что ставятся.
fn cfg_list(c: &serde_json::Value) -> Vec<(String, String, String, String, String)> {
    let tier = |t: &str| match t { "potato" => "Для слабых ПК", "balanced" => "Баланс", "pretty" => "Красивее", "sweaty" => "Максимум FPS", _ => "" };
    let mut list = Vec::new();
    for p in c["presets"].as_array().cloned().unwrap_or_default() {
        let s = &p["source"];
        list.push((format!("gh:{}", vs(&p, "id")), vs(&p, "name").to_string(), String::new(), format!("{}. GitHub {}, лицензия {}.", tier(vs(&p, "tier")), vs(s, "repo"), vs(s, "license")), vs(&p, "check").to_string()));
    }
    let mut com = c["community"].as_array().cloned().unwrap_or_default();
    com.sort_by_key(|x| std::cmp::Reverse(x["downloads"].as_i64().unwrap_or(0)));
    for x in com {
        list.push((format!("gb:{}", x["gamebananaId"].as_i64().unwrap_or(0)), vs(&x, "name").to_string(), vs(&x, "author").to_string(), format!("{} · {} · скачиваний: {}.", vs(&x, "author"), tier(vs(&x, "tier")), x["downloads"].as_i64().unwrap_or(0)), vs(&x, "check").to_string()));
    }
    list.sort_by_key(|x| !x.4.is_empty());
    list
}

/// Блок на странице конфига: можно ли поставить, кнопка «Установить» и что изменится. Нет такого конфига в каталоге: ничего.
pub fn cfg_block(m: &mut Main, ui: &mut Ui, key: &str) {
    let Some(Ok(c)) = m.cfg_cat.clone() else { return };
    let Some((_, name, author, text, check)) = cfg_list(&c).into_iter().find(|x| x.0 == key) else { return };
    wrap(ui, text, 13.0, MUT);
    ui.add_space(6.0);
    if !check.is_empty() {
        wrap(ui, format!("Не поставится: {check}."), 14.0, WARN);
        ui.add_space(8.0);
        return;
    }
    if crate::ui::pill_btn(ui, "Установить конфиг", ACC, ONACC, 16.0, egui::vec2(22.0, 8.0)).clicked() {
        m.cfg_install_known(key, &name, &author);
    }
    ui.add_space(6.0);
    wrap(ui, "Ваш gameinfo.gi сохранится: вернуть его можно в «Конфигах» кнопкой «Вернуть мой gameinfo». Игра должна быть закрыта.", 12.5, MUT);
    let Some(file) = m.cfg_texts.get(key) else { return };
    let (ch, add) = m.eng.cfg_preview(file);
    ui.add_space(8.0);
    ui.label(tb(format!("Изменит значений: {}, добавит параметров: {add}", ch.len()), 15.0, TXT));
    for (k, now, new) in ch.iter().take(40) {
        ui.label(t(format!("{k}: {now} → {new}"), 12.5, MUT));
    }
    if ch.len() > 40 {
        ui.label(t(format!("… и ещё {}", ch.len() - 40), 12.5, MUT));
    }
    ui.add_space(10.0);
}

/// Страница сборки с GitHub (у конфигов с GameBanana своя страница мода, блок выше стоит на ней).
fn cfg_page(m: &mut Main, ui: &mut Ui, key: &str) {
    ui.add_space(10.0);
    let esc = ui.ctx().memory(|x| x.top_modal_layer().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if crate::ui::pill_btn(ui, "← Назад", CARD2, TXT, 14.0, egui::vec2(16.0, 6.0)).clicked() || esc {
        m.cfg_open = None;
        return;
    }
    ui.add_space(10.0);
    let name = m.cfg_cat.as_ref().and_then(|r| r.as_ref().ok()).and_then(|c| cfg_list(c).into_iter().find(|x| x.0 == key)).map(|x| x.1).unwrap_or_default();
    ui.label(tb(name, 22.0, TXT));
    ui.add_space(6.0);
    cfg_block(m, ui, key);
}
pub fn tab_damage(m: &mut Main, ui: &mut Ui) {
    m.banner(ui, "Урон", "Как выглядят цифры урона, который наносите вы. Выберите, затем нажмите «Применить» при закрытой игре. То же меняется прямо в игре: меню паузы, VASU+, вкладка «Урон»; сохранённое в игре важнее выбранного здесь.");
    const KINDS: &[(&str, &str)] = &[("vanilla", "Попадания"), ("cumulative", "Суммой"), ("hidden", "Скрыты")];
    m.card(ui, Card::new("Числа урона", "Попадания: цифра с каждого попадания. Суммой: одна растущая цифра на цель. Скрыты: цифр нет. Чтобы были обе сразу, как в игре, поставьте в «Оптимизации» режим HUD «Выкл»."), None, |m, ui, r| {
        if r {
            m.seg_key(ui, "hud", KINDS);
            return;
        }
        // сразу видно, что изменил выбор
        let cur = m.s("hud");
        let now = match cur.as_str() {
            "vanilla" => "Сейчас: видно урон каждого попадания, общей суммы рядом нет.",
            "cumulative" => "Сейчас: урон складывается в одну цифру на цель.",
            "hidden" => "Сейчас: числа урона не показываются.",
            _ => "Сейчас: HUD не меняется, числа как в самой игре.",
        };
        ui.add(egui::Label::new(tb(now, 14.0, ACCT)).wrap());
        if let Some(k) = m.preview(ui, KINDS, &cur, "dmg_") {
            m.set("hud", k);
        }
    });
    m.card(ui, Card::new("Размер цифр урона", "Впишите свой процент (от 30 до 300) или нажмите − и +. 100% как в игре. Работает с «Попадания» и «Суммой»."), None, |m, ui, r| {
        if r {
            m.number(ui, "dmg.size", 30.0, 300.0, 5.0, true, &|v| format!("{v:.0}%"));
        }
    });
    m.card(ui, Card::new("Цифры урона без анимации", "Цифры появляются сразу своим цветом и размером, без вспышки и «выпрыгивания»."), Some("dmg.still"), |_, _, _| {});
}

pub fn tab_mine(m: &mut Main, ui: &mut Ui) {
    m.banner(ui, "Мои моды", "Всё, что скачано во вкладке «Моды» и добавлено вручную.");
    if crate::db::can_import(m) {
        if big_btn(ui, "⇄ Перенести мои моды из Mod Manager", ACC, ONACC).clicked() {
            crate::db::sync_addons(m, true, true);
        }
        ui.label(t("Одно нажатие: моды появятся в этом списке, а если что-то надо исправить, приложение предложит.", 12.5, MUT));
        ui.add_space(8.0);
    }
    crate::db::my_tiles(m, ui, false);
}

pub fn tab_emvasu(m: &mut Main, ui: &mut Ui) {
    m.banner(ui, "EMVASU mods", "Набор VASU+: Виндикта и скины героев, Custom HUD colors, голосовые напоминания, обводка и вспышка врагов, Better Builds, Deadlock PLUS, Show Rank.");
    crate::db::my_tiles(m, ui, true);
}

pub fn vin_cards(m: &mut Main, ui: &mut Ui) {
    let s = "sounds/weapons/hornet/";
    let fire = format!("{s}vindicta_wpn_fire_main_01.vsnd_c");
    heading(ui, "Виндикта", "Только один вариант за раз: файл pak11");
    m.card(ui, Card::new("Скин и оружие", "Burden: скин Makiatto, винтовка Izanagi's Burden, прицел ульты Izanagi, выстрелы и перезарядка по вашему выбору ниже. \
Старый: Makiatto, прицел JU Scope, выстрелы M4A1-S. Выкл: Виндикта как в игре."), None, |m, ui, r| {
        if r { m.seg_key(ui, "vin", &[("off", "Выкл"), ("burden", "Burden"), ("old", "Старый")]) } else { m.shots(ui, "iz") }
    });
    m.card(ui, Card::new("Скин Виндикты", "Makiatto: новая внешность героя вместе с винтовкой Izanagi's Burden (оружие сделано внутри этой модели). \
Стандартная: оригинальная Виндикта и её оружие из игры, звуки и прицел ниже остаются. Работает в режиме Burden; «Старый» всегда с Makiatto."), None, |m, ui, r| {
        if r { m.seg_key(ui, "vin.skin", &[("makiatto", "Makiatto"), ("std", "Стандартная")]) } else { m.shots(ui, "mk") }
    });
    crate::db::own_block(m, ui, "vin");
    m.card(ui, Card::new("Выстрелы", "Звук обычной стрельбы. Izanagi: выстрел винтовки Izanagi's Burden. M4A1-S: выстрел M4A1-S. Стандарт: оригинальный звук Виндикты из игры. \
Любой из трёх можно прослушать кнопками ниже."), None, |m, ui, r| {
        if r {
            m.seg_key(ui, "vin.fire", &[("izanagi", "Izanagi"), ("m4a1s", "M4A1-S"), ("std", "Стандарт")]);
        } else {
            m.listen(ui, &[("Izanagi", Some("vin_fire_izanagi.vpk"), fire.clone()), ("M4A1-S", Some("vin_fire_alt.vpk"), fire.clone()), ("Стандарт", None, fire.clone())]);
        }
    });
    let rl = format!("{s}reload/vindicta_wpn_reload_start_01.vsnd_c");
    m.card(ui, Card::new("Перезарядка Izanagi", "Звуки начала, середины и конца перезарядки винтовки Izanagi. Выключено: обычная перезарядка героя."),
        Some("vin.reload"), |m, ui, r| if !r { m.listen(ui, &[("Izanagi", Some("vin_reload_izanagi.vpk"), rl.clone()), ("Стандарт", None, rl.clone())]) });
    let a = "sounds/abilities/hornet/";
    let (ult, sc) = (format!("{a}vindicta_assassinate_fire_01.vsnd_c"), format!("{a}vindicta_assassinate_scope_in.vsnd_c"));
    m.card(ui, Card::new("Звуки ульты и прицеливания Izanagi", "Выстрел ультимейта, звук наведения и выхода из прицела. Выключено: оригинальные звуки Виндикты."),
        Some("vin.ult"), |m, ui, r| if !r {
            m.listen(ui, &[("Выстрел ульты", Some("vin_ult_izanagi.vpk"), ult.clone()), ("Стандарт: выстрел", None, ult.clone()),
                ("Наведение", Some("vin_ult_izanagi.vpk"), sc.clone()), ("Стандарт: наведение", None, sc.clone())]);
        });
    let scopes = [("cross", "Перекрестие"), ("dot", "Точка"), ("std", "Как в игре")];
    m.card(ui, Card::new("Прицел ульты", "Перекрестие: тонкое перекрестие с разрывом в центре и красный круг 0.7 от прежнего размера. Красная точка: точка из Burden. \
Как в игре: оригинальный прицел Виндикты. Зелёный круг готовности остаётся во всех вариантах."), None, |m, ui, r| {
        if r {
            m.seg_key(ui, "vin.scope", &scopes);
        } else if let Some(k) = m.preview(ui, &[("cross", "Перекрестие + круг"), ("dot", "Красная точка"), ("std", "Как в игре")], &m.s("vin.scope"), "scope_") {
            m.set("vin.scope", k);
        }
    });
    m.card(ui, Card::new("Кратность прицела", "Пока вы целитесь, приложение сужает угол обзора до этого числа, и картинка приближается. Чем число МЕНЬШЕ, тем ближе цель: \
1.15 очень близко, 1.35 мой вариант, 1.55 мягкое приближение. Как в игре: зум не меняется, остаётся ваш «Угол обзора». \
Если ваш обычный угол уже меньше этого числа, зум не включается. Из-за этого сильнее растягивается картинка и стандартный прицел ульты: чем больше разница между «Углом обзора» и этим числом, тем сильнее растяжение."), None, |m, ui, r| {
        if r {
            m.number(ui, "vin.zoom", 1.0, 3.0, 0.05, false, &|v| format!("{v:.2}"));
            return;
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            m.sw(ui, "vin.zoom.std");
            ui.label(t("  Не менять зум, как в игре", 13.0, TXT));
        });
        m.quick(ui, &[1.15, 1.35, 1.55, 1.78], "vin.zoom", "vin.zoom.std");
        let cur = if m.b("vin.zoom.std") { "std".to_string() } else { format!("{:03}", (m.f("vin.zoom") * 100.0).round() as i64) };
        if let Some(k) = m.preview(ui, &[("std", "Как в игре"), ("155", "1.55: между"), ("135", "1.35: у меня")], &cur, "zoom_") {
            m.sel.insert("vin.zoom.std".into(), (k == "std").into());
            if k != "std" {
                m.sel.insert("vin.zoom".into(), (k.parse::<f64>().unwrap_or(135.0) / 100.0).into());
            }
            m.changed("vin.zoom");
        }
    });
}

pub fn snow_card(m: &mut Main, ui: &mut Ui) {
    m.card(ui, Card::new("Убрать снегопад", "Убирает только падающий снег: материал хлопьев получает нулевой размер. Снег на земле остаётся. После новой обновы игры снегопад может вернуться."), Some("snow.off"), |m, ui, r| if !r { m.shots(ui, "sn") });
}

pub fn hero_cards(m: &mut Main, ui: &mut Ui, hero: &str) {
    if hero == "haze" {
    m.card(ui, Card::new("Хейза: скин", "Kafka as Haze (Honkai Star Rail), автор Mitzubishii: модель, портреты, иконки способностей. Файл pak16."), Some("mod.haze"),
        |m, ui, r| if !r { m.shots(ui, "hz") });
    crate::db::own_block(m, ui, hero);
    m.card(ui, Card::new("Хейза: озвучка", "Реплики Хейзы голосом Kafka (больше 600 звуков). Работает отдельно от скина. Файл pak17."), Some("mod.haze.voice"), |m, ui, r| if !r {
        let it: Vec<(&str, Option<&str>, String)> = [("Злость", "angry_01"), ("Осторожно", "be_careful_01"), ("Чудом выжил", "close_call_01"), ("Тревога", "concerned_01")]
            .iter().map(|(n, k)| (*n, Some("haze_voice.vpk"), format!("sounds/vo/haze/haze_{k}.vsnd_c"))).collect();
        m.listen(ui, &it);
    });
    } else if hero == "venator" {
    m.card(ui, Card::new("Венатор: скин", "Viscount Quinn, Vampire Venator: модель, эффекты способностей, портреты. Файл pak18."), Some("mod.venator"),
        |m, ui, r| if !r { m.shots(ui, "vn") });
    crate::db::own_block(m, ui, hero);
    } else {
    m.card(ui, Card::new("Виолет: мод", "Tiger over Violet Slide Brush: тигр вместо кисти в скольжении Виолет, эффекты кисти. Файл pak19."), Some("mod.violet"),
        |m, ui, r| if !r { m.shots(ui, "vt") });
    }
}

pub fn theme_cards(m: &mut Main, ui: &mut Ui) {
    heading(ui, "HUD", "Поверх HUD++ из CompLock");
    m.card(ui, Card::new("Custom HUD colors", "Крупные патроны, дуги стамины и круги способностей в мягкой гамме, цвета можно выбрать свои. Заменяет несколько файлов стилей HUD, \
работает вместе с HUD++ и без него."), Some("theme"), |m, ui, r| if !r { m.shots(ui, "theme") });
    let mut rows: Vec<(&str, &str, &str)> = vec![("col.orb", "Цвет летящих душ", "#2DEC9F")];
    if m.s("hud") != "off" {
        rows.extend([("col.colT1", "Цвет плашек левой команды", "#D4860B"), ("col.colT2", "Цвет плашек правой команды", "#4D75C3"),
                     ("col.colSo", "Цвет душ", "#99FFD6"), ("col.colLv", "Цвет колбы уровня", "#99FFD6"),
                     ("col.colB1", "Фон портретов левой команды", "#D4860B"), ("col.colB2", "Фон портретов правой команды", "#4D75C3")]);
    }
    if m.b("theme") {
        rows.extend([("theme.abil", "Цвет способностей", ""), ("theme.stam", "Цвет стамины", ""), ("theme.ammo", "Цвет патронов", ""), ("theme.points", "Цвет прокачки способностей", "")]);
    }
    for (key, label, game) in rows {
        let note = if key == "col.orb" { "Вражеские души тоже могут сменить оттенок: проверьте в игре." } else { "" };
        m.card(ui, Card::new(label, note), None, |m, ui, r| if r {
            let own = m.s(key);
            // у цветов темы пустого значения нет: «как было» ставит розовый из набора
            if let Some(c) = swatches(ui, &own, if game.is_empty() { "#ff9ec0" } else { game }) {
                m.set(key, if c.is_empty() && game.is_empty() { "#ff9ec0".to_string() } else { c });
            }
        });
    }
}

/// Палитра как в меню игры. Выдаёт "#rrggbb" нажатого квадратика, "" для первого («как было»).
fn swatches(ui: &mut Ui, own: &str, game: &str) -> Option<String> {
    const CELL: f32 = 22.0;
    let (area, _) = ui.allocate_exact_size(egui::vec2(CELL * 15.0, CELL * 2.0), egui::Sense::hover());
    let mut picked = None;
    for (i, n) in crate::engine::SWATCHES.iter().enumerate() {
        let hex = u32::try_from(*n).ok().map(|n| {
            let c = crate::engine::color_of(n);
            format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
        });
        let cell = egui::Rect::from_min_size(area.min + egui::vec2((i % 15) as f32 * CELL, (i / 15) as f32 * CELL), egui::vec2(CELL, CELL));
        let r = ui.interact(cell, ui.id().with(("swatch", i)), egui::Sense::click());
        let color = egui::Color32::from_hex(hex.as_deref().unwrap_or(game)).unwrap_or(egui::Color32::WHITE);
        ui.painter().rect_filled(cell.shrink(3.0), 3.0, color);
        if hex.is_none() {
            ui.painter().line_segment([cell.shrink(3.0).left_bottom(), cell.shrink(3.0).right_top()], egui::Stroke::new(2.0, egui::Color32::from_gray(30)));
        }
        // у цветов темы «как было» записано самим розовым
        if own.eq_ignore_ascii_case(hex.as_deref().unwrap_or("")) || (hex.is_none() && own.eq_ignore_ascii_case(game)) || r.hovered() {
            ui.painter().rect_stroke(cell.shrink(1.0), 4.0, egui::Stroke::new(2.0, egui::Color32::WHITE), egui::StrokeKind::Inside);
        }
        if r.clicked() {
            picked = Some(hex.unwrap_or_default());
        }
    }
    picked
}

pub fn voice_cards(m: &mut Main, ui: &mut Ui) {
    heading(ui, "Голосовые напоминания", "Озвучка Deadlock for Dummies: встроена в HUD++ (pak01) и звуки в pak15");
    if m.s("hud") == "off" && m.b("voice") {
        ui.label(t("озвучка таймеров встраивается в HUD++, без него она не поставится", 13.0, WARN));
    }
    m.card(ui, Card::new("Напоминания о таймерах", "Голос заранее говорит, что скоро появится на карте. По стандарту предупреждает за 20 секунд до события; число можно поменять \
(0 = ровно в секунду события, до 60). Выключите, чтобы убрать и скрипт, и звуки."), Some("voice"), |m, ui, r| if r {
        let lead = m.f("voice.lead") as i64;
        ui.add_sized(Vec2::new(190.0, 26.0), egui::Label::new(t(if lead > 0 { format!("говорит за {lead} с до события") } else { "говорит ровно в эту секунду".into() }, 13.0, MUT)));
        ui.add_space(10.0);
        m.number(ui, "voice.lead", 0.0, 60.0, 5.0, true, &|v| format!("{v:.0} с"));
    });
    for (tm, ev, label) in engine::VOICE {
        let path = format!("sounds/timer_audio/{ev}_highest.vsnd_c");
        m.card(ui, Card::new(label, ""), Some(&format!("voice.{tm}")), |m, ui, r| if !r { m.listen(ui, &[("Прослушать", Some("voice_audio.vpk"), path.clone())]) });
    }
}

pub fn tab_gfx(m: &mut Main, ui: &mut Ui) {
    heading(ui, "Графика", "Пишется в video.txt игры. Все рядом лежащие копии (игра и Steam) меняются вместе.");
    let mut opts: Vec<(&str, &str)> = engine::PRESETS.iter().map(|p| (p.0, p.0)).collect();
    opts.push(("Свои", "Свои"));
    m.card(ui, Card::new("Готовые наборы", "«Минимум, но не плоско» держит тени и затенение углов на первом уровне, чтобы картинка не была плоской."), None, |m, ui, r| if !r {
        ui.add_space(8.0);
        m.seg_key(ui, "gfx.preset", &opts);
    });
    let px = m.f("gfx.scale").powi(2) / 100.0;
    m.card(ui, Card::new("Масштаб рендера", "Меньше пикселей, выше FPS, мягче картинка. 100% родное разрешение."), None, |m, ui, r| if r {
        ui.add_sized(Vec2::new(140.0, 26.0), egui::Label::new(t(format!("пикселей: {px:.0}%"), 13.0, MUT)));
        ui.add_space(10.0);
        if let Some(v) = stepper(ui, m.f("gfx.scale"), 50.0, 100.0, 5.0, &format!("{:.0}%", m.f("gfx.scale"))) {
            m.set("gfx.scale", v as i64);
        }
    });
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(6)).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (key, label, ch, _) in engine::GFX {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(240.0, 28.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(240.0); ui.label(t(*label, 14.0, TXT)); });
                m.seg_key(ui, &format!("gfx.{key}"), ch);
            });
        }
    });
    // --- масштабирование: значения берём из video.txt один раз ---
    if !m.bufs.contains_key("gfx.read") {
        m.bufs.insert("gfx.read".into(), "1".into());
        for (k, ..) in engine::UPSCALE {
            if !m.sel.contains_key(&format!("gfx.{k}")) {
                if let Some(v) = m.eng.video_value(k) {
                    m.sel.insert(format!("gfx.{k}"), v.into());
                }
            }
        }
        if let Some(v) = m.eng.video_value("VendorID") {
            m.bufs.insert("gfx.vendor".into(), v);
        }
    }
    let (vendor, nv) = match m.bufs.get("gfx.vendor").map(String::as_str) {
        Some("4318") => ("NVIDIA", true),
        Some("4098") => ("AMD", false),
        Some("32902") => ("Intel", false),
        _ => ("не определена", true),
    };
    ui.add_space(8.0);
    m.card(ui, Card::new("Масштабирование и сглаживание", "Игра рисует кадр в меньшем разрешении и растягивает его: больше FPS, картинка мягче. FSR работает на любой видеокарте, DLSS только на NVIDIA RTX. Сглаживание ниже включайте при «Растяжении»."), None, |m, ui, r| {
        if r {
            return;
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(t(format!("Видеокарта: {vendor} (по video.txt)"), 13.0, MUT));
            if btn(ui, if m.benching { "Идёт замер…" } else { "Проверить систему" }).clicked() && !m.benching {
                m.ask_bench();
            }
        });
        ui.add_space(4.0);
        for (key, label, ch) in engine::UPSCALE {
            if *key == "r_citadel_dlss_settings_mode" && m.s("gfx.r_citadel_upscaling") != "4" {
                continue;
            }
            let opts: Vec<(&str, &str)> = ch.iter().filter(|c| nv || c.1 != "DLSS").copied().collect();
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(240.0, 28.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(240.0); ui.label(t(*label, 14.0, TXT)); });
                m.seg_key(ui, &format!("gfx.{key}"), &opts);
            });
        }
    });
    let load = engine::gfx_load(&m.cur_sel());
    ui.add_space(12.0);
    ui.label(t(format!("Условная нагрузка графики: {load:.0}%   ·   пикселей рендера: {px:.0}%"), 14.0, TXT));
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, CARD2);
    let col: Color32 = if load < 35.0 { GOOD } else if load < 65.0 { WARN } else { BAD };
    ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(r.width() * (load / 100.0).clamp(0.0, 1.0) as f32, 10.0)), 0.0, col);
    ui.add_space(4.0);
    wrap(ui, "Нагрузка условная: считается по весам настроек, не по замерам. Значения уровней подобраны по умолчаниям игры; если игра не принимает значение, она берёт своё.", 12.0, MUT);
}
