//! Цвета, шрифты и мелкие элементы окна: карточки, переключатели, сегменты, степперы.
use egui::{Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

pub const fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
// цвета с логотипа: его ярко-розовый (#fb0d91) на почти чёрном
pub const BG: Color32 = hex(0x0d090c);
pub const SIDE: Color32 = hex(0x08050a);
pub const CARD: Color32 = hex(0x1c1619);
pub const CARD2: Color32 = hex(0x2c2228);
pub const LINE: Color32 = hex(0x3b2d36);
pub const ACC: Color32 = hex(0xb23d7c);
pub const ACCT: Color32 = hex(0xdf7fb3);
pub const TXT: Color32 = hex(0xf5eaef);
pub const MUT: Color32 = hex(0xb093a2);
pub const GOOD: Color32 = hex(0x62e3a6);
pub const WARN: Color32 = hex(0xffc569);
pub const BAD: Color32 = hex(0xff6b81);
pub const ONACC: Color32 = Color32::WHITE;
/// Свечение под курсором, как в Deadlock Mod Manager, только в нашем розовом.
pub const GLOW: Color32 = hex(0xf3bcd9);

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub use crate::i18n::tr;
pub fn t(s: impl Into<String>, size: f32, c: Color32) -> RichText {
    // мелкий обычный текст читался плохо
    let size = if size < 15.0 { size + 2.5 } else { size };
    RichText::new(tr(&s.into())).font(font(size)).color(c)
}
/// Описание с выделением главного: слово до двоеточия в начале и всё в «ёлочках» идут жирным и ярче.
pub fn rich(s: &str, size: f32, base: Color32) -> egui::text::LayoutJob {
    let s = tr(s);
    let size = if size < 15.0 { size + 2.5 } else { size };
    let mut job = egui::text::LayoutJob::default();
    let norm = egui::TextFormat { font_id: font(size), color: base, ..Default::default() };
    let strong = egui::TextFormat { font_id: bold(size), color: TXT, ..Default::default() };
    let (lead, rest) = match s.find(':') {
        Some(i) if s[..i].chars().count() <= 32 && !s[..i].contains('\n') => (&s[..=i], &s[i + 1..]),
        _ => ("", s.as_str()),
    };
    if !lead.is_empty() {
        job.append(lead, 0.0, strong.clone());
    }
    let mut bold_on = false;
    for part in rest.split_inclusive(['«', '»']) {
        let (body, mark) = match part.char_indices().last() {
            Some((i, c)) if c == '«' || c == '»' => (&part[..i], Some(c)),
            _ => (part, None),
        };
        job.append(body, 0.0, if bold_on { strong.clone() } else { norm.clone() });
        match mark {
            Some('«') => { bold_on = true; job.append("«", 0.0, strong.clone()) }
            Some(_) => { job.append("»", 0.0, strong.clone()); bold_on = false }
            None => {}
        }
    }
    job
}
pub fn tb(s: impl Into<String>, size: f32, c: Color32) -> RichText {
    RichText::new(tr(&s.into())).font(bold(size)).color(c)
}

/// Шрифты Windows: Segoe UI (обычный и жирный) и Segoe UI Symbol для значков.
pub fn setup_fonts(ctx: &egui::Context) {
    // стандартные 40 точек на щелчок колеса для длинных списков медленно
    ctx.options_mut(|o| o.input_options.line_scroll_speed = 120.0);
    let mut f = egui::FontDefinitions::default();
    let load = |p: &str| std::fs::read(p).ok();
    let w = std::env::var("WINDIR").unwrap_or("C:/Windows".into());
    let mut add = |name: &str, file: &str| {
        if let Some(d) = load(&format!("{w}/Fonts/{file}")) {
            let mut data = egui::FontData::from_owned(d);
            if name.starts_with("segoe") {
                data.tweak.y_offset_factor = -0.06; // иначе надписи в кнопках сидят ниже середины
            }
            f.font_data.insert(name.into(), data.into());
            true
        } else {
            false
        }
    };
    let reg = add("segoe", "segoeui.ttf");
    let bld = add("segoeb", "segoeuib.ttf");
    let sym = add("sym", "seguisym.ttf");
    let emj = add("emj", "seguiemj.ttf");
    let prop = f.families.entry(FontFamily::Proportional).or_default();
    let mut tail: Vec<String> = Vec::new();
    if sym { tail.push("sym".into()); }
    if emj { tail.push("emj".into()); }
    if reg {
        prop.insert(0, "segoe".into());
    }
    prop.extend(tail.clone());
    let mut bfam: Vec<String> = Vec::new();
    if bld { bfam.push("segoeb".into()); } else if reg { bfam.push("segoe".into()); }
    bfam.extend(f.families[&FontFamily::Proportional].iter().cloned());
    f.families.insert(FontFamily::Name("bold".into()), bfam);
    ctx.set_fonts(f);
    ctx.global_style_mut(|s| {
        s.visuals = egui::Visuals::dark();
        s.visuals.panel_fill = BG;
        s.visuals.window_fill = CARD;
        s.visuals.extreme_bg_color = CARD2;
        s.visuals.override_text_color = Some(TXT);
        s.visuals.selection.bg_fill = ACC;
        s.visuals.widgets.inactive.bg_fill = CARD2;
        s.visuals.widgets.inactive.weak_bg_fill = CARD2;
        s.visuals.widgets.hovered.weak_bg_fill = LINE;
        s.visuals.widgets.hovered.bg_fill = LINE;
        s.visuals.widgets.active.weak_bg_fill = ACC;
        s.spacing.item_spacing = Vec2::new(6.0, 4.0);
        s.spacing.scroll.bar_width = 8.0;
        s.text_styles.insert(egui::TextStyle::Body, font(14.0));
        s.text_styles.insert(egui::TextStyle::Button, font(14.0));
    });
}

/// Розовая рамка вокруг того, на что наведён курсор.
pub fn glow(ui: &Ui, r: &egui::Response) {
    if r.contains_pointer() {
        ui.painter().rect_stroke(r.rect, CornerRadius::same(4), Stroke::new(1.5, GLOW), egui::StrokeKind::Inside);
    }
}

/// Скруглённая плашка-кнопка.
pub fn pill_btn(ui: &mut Ui, text: &str, fill: Color32, fg: Color32, size: f32, pad: Vec2) -> egui::Response {
    let b = egui::Button::new(t(text, size, fg)).fill(fill).corner_radius(CornerRadius::same(4)).stroke(Stroke::NONE)
        .min_size(Vec2::new(0.0, size + 2.0 * pad.y));
    let r = ui.scope(|ui| {
        ui.spacing_mut().button_padding = pad;
        ui.add(b)
    }).inner;
    glow(ui, &r);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}
pub fn btn(ui: &mut Ui, text: &str) -> egui::Response {
    // светлее фона карточек, иначе кнопки сливаются с ними
    pill_btn(ui, text, hex(0x54304a), Color32::WHITE, 13.5, Vec2::new(12.0, 5.0))
}
pub fn big_btn(ui: &mut Ui, text: &str, fill: Color32, fg: Color32) -> egui::Response {
    let b = egui::Button::new(tb(text, 17.0, fg)).fill(fill).corner_radius(CornerRadius::same(4)).stroke(Stroke::NONE);
    let r = ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(26.0, 9.0);
        ui.add(b)
    }).inner;
    glow(ui, &r);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Переключатель как в Python-версии: малиновая капсула с белым кружком.
pub fn switch(ui: &mut Ui, on: &mut bool) -> bool {
    switch_hint(ui, on, "")
}
/// Переключатель с подсказкой при наведении (пустая строка: без подсказки).
pub fn switch_hint(ui: &mut Ui, on: &mut bool, hint: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(46.0, 26.0), Sense::click());
    let mut r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !hint.is_empty() {
        r = r.on_hover_text(tr(hint));
    }
    let mut changed = false;
    if r.clicked() {
        *on = !*on;
        changed = true;
    }
    let k = ui.ctx().animate_bool_with_time(r.id, *on, 0.12);
    let p = ui.painter();
    let c = Color32::from_rgb(0x3d, 0x31, 0x38).lerp_to_gamma(ACC, k);
    p.rect_filled(rect.shrink(2.0), CornerRadius::same(11), c);
    let x = egui::lerp(rect.left() + 13.0..=rect.right() - 13.0, k);
    p.circle_filled(egui::pos2(x, rect.center().y), 9.0, Color32::WHITE);
    if r.hovered() {
        p.rect_stroke(rect.shrink(1.0), CornerRadius::same(12), Stroke::new(1.5, GLOW), egui::StrokeKind::Inside);
    }
    changed
}

/// Ряд кнопок-вариантов; true, если выбор поменялся.
pub fn seg(ui: &mut Ui, cur: &mut String, opts: &[(&str, &str)]) -> bool {
    let mut ch = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        // в правой части карточки раскладка справа налево: идём с конца, чтобы порядок читался слева направо
        let rtl = ui.layout().prefer_right_to_left();
        ui.horizontal_wrapped(|ui| {
            let list: Vec<_> = if rtl { opts.iter().rev().collect() } else { opts.iter().collect() };
            for (v, l) in list {
                let on = cur == v;
                if pill_btn(ui, l, if on { ACC } else { CARD2 }, if on { ONACC } else { TXT }, 13.0, Vec2::new(12.0, 5.0)).clicked() && !on {
                    *cur = v.to_string();
                    ch = true;
                }
            }
        });
    });
    ch
}

/// Плашка-переключатель для длинных списков.
pub fn chip(ui: &mut Ui, text: &str, on: &mut bool, width: f32) -> bool {
    let b = egui::Button::new(t(text, 13.0, if *on { ONACC } else { MUT })).fill(if *on { ACC } else { CARD2 })
        .corner_radius(CornerRadius::same(4)).stroke(Stroke::NONE).min_size(Vec2::new(width, 28.0));
    let r = ui.add(b);
    glow(ui, &r);
    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *on = !*on;
        return true;
    }
    false
}

pub fn badge(ui: &mut Ui, text: &str, kind: &str) {
    let (fg, back) = match kind {
        "good" => (GOOD, hex(0x173528)),
        "warn" => (WARN, hex(0x3a2e14)),
        "acc" => (ONACC, ACC),
        _ => (MUT, CARD2),
    };
    Frame::new().fill(back).corner_radius(CornerRadius::same(4)).inner_margin(Margin::symmetric(8, 1)).show(ui, |ui| {
        // метка не переносится: в узкой строке «НОВОЕ» иначе ломалось по буквам
        ui.add(egui::Label::new(tb(text, 12.0, fg)).extend());
    });
}

pub fn icon_for(title: &str) -> &'static str {
    const ICONS: &[(&str, &str)] = &[("Хейз", "☻"), ("Венатор", "☻"), ("Виолет", "☻"), ("Скин", "☻"), ("Перезаряд", "↻"), ("Выстрел", "✹"),
        ("Кратность", "⤢"), ("Прицел", "⊕"), ("Угол", "⌖"), ("звук", "♪"), ("Звук", "♪"), ("Голос", "☏"),
        ("озвуч", "☏"), ("апоминан", "⏰"), ("частиц", "✦"), ("Частиц", "✦"), ("Физик", "≋"), ("ткан", "≋"),
        ("Ткан", "≋"), ("олоска", "♥"), ("HP", "♥"), ("тема", "❀"), ("HUD", "▤"), ("освещ", "☀"), ("Освещ", "☀"),
        ("карт", "▦"), ("Карт", "▦"), ("Тень", "◐"), ("Тени", "◐"), ("Разреш", "▣"), ("анимац", "↭"), ("Анимац", "↭")];
    ICONS.iter().find(|(k, _)| title.contains(k)).map(|x| x.1).unwrap_or("●")
}

/// Запрос поиска настроек; пустой: поиск выключен.
pub fn query(ui: &Ui) -> String {
    ui.data(|d| d.get_temp(egui::Id::new("vasu_q"))).unwrap_or_default()
}
pub fn set_query(ui: &Ui, q: &str) {
    ui.data_mut(|d| d.insert_temp(egui::Id::new("vasu_q"), q.to_string()));
}
/// Подходит ли пункт под поиск (без поиска подходит всё). Считает найденное.
pub fn found(ui: &Ui, texts: &[&str]) -> bool {
    let q = query(ui);
    let all = q.is_empty() || matches(&q, &texts.iter().map(|s| format!("{s}\n{}\n", tr(s))).collect::<String>());
    if all {
        ui.data_mut(|d| *d.get_temp_mut_or(egui::Id::new("vasu_hits"), 0usize) += 1);
    }
    all
}
/// Все слова запроса есть в тексте. У длинных слов окончание не важно: «миникарта» находит «на миникарте».
fn matches(q: &str, text: &str) -> bool {
    const SAME: [(&str, &str); 6] = [("хп", "hp"), ("hp", "здоров"), ("хп", "здоров"), ("фпс", "fps"), ("фов", "fov"), ("худ", "hud")];
    let low = |s: &str| s.to_lowercase().replace('ё', "е");
    let text = low(text);
    low(q).split_whitespace().all(|w| {
        let n = w.chars().count();
        let stem: String = w.chars().take(if n > 5 { n - 2 } else if n == 5 { 4 } else { n }).collect();
        text.contains(&stem) || SAME.iter().any(|(a, b)| *a == w && text.contains(b))
    })
}
#[test]
fn search_words() {
    let t = "Здоровье героев на миникарте. Полоска здоровья";
    for q in ["мини", "миникарта", "хп", "HP миникарта", "полоска героев"] {
        assert!(matches(q, t), "{q}");
    }
    assert!(!matches("туман", t) && !matches("миникарта туман", t));
}

/// Заголовок раздела с малиновой чертой слева.
pub fn heading(ui: &mut Ui, title: &str, text: &str) {
    // в поиске заголовок виден, только если нашлась вся группа
    if !query(ui).is_empty() && !found(ui, &[title]) {
        return;
    }
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        let h = if text.is_empty() { 24.0 } else { 44.0 };
        let (r, _) = ui.allocate_exact_size(Vec2::new(3.0, h), Sense::hover());
        ui.painter().rect_filled(r, 0.0, ACC);
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(tb(title, 19.0, TXT));
            if !text.is_empty() {
                ui.label(t(text, 13.0, MUT));
            }
        });
    });
    ui.add_space(2.0);
}

/// Карточка: слева значок, название, значки-бейджи, описание и предупреждение; справа элементы управления.
pub struct Card<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub warn: &'a str,
    pub badges: Vec<(String, &'static str)>,
}

impl<'a> Card<'a> {
    pub fn new(title: &'a str, text: &'a str) -> Self {
        Card { title, text, warn: "", badges: vec![] }
    }
    pub fn warn(mut self, w: &'a str) -> Self {
        self.warn = w;
        self
    }
    pub fn badges(mut self, b: Vec<(String, &'static str)>) -> Self {
        self.badges = b;
        self
    }
    /// f(ui, true) рисует правую часть (справа налево), f(ui, false) то, что под описанием.
    pub fn show(self, ui: &mut Ui, mut f: impl FnMut(&mut Ui, bool)) {
        if !found(ui, &[self.title, self.text]) {
            return;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            Frame::new().fill(CARD).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    f(ui, true);
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            Frame::new().fill(CARD2).corner_radius(CornerRadius::same(4)).inner_margin(Margin::symmetric(6, 1)).show(ui, |ui| {
                                ui.label(t(icon_for(self.title), 14.0, ACCT));
                            });
                            ui.label(tb(self.title, 16.0, TXT));
                            for (b, k) in &self.badges {
                                badge(ui, b, k);
                            }
                        });
                    });
                });
                // текст и предупреждение на всю ширину карточки, а не в узком столбце рядом с тумблером
                if !self.text.is_empty() {
                    let brief = ui.data(|d| d.get_temp::<bool>(egui::Id::new("vasu_brief"))).unwrap_or(false);
                    let full = tr(self.text);
                    let shown = if brief { crate::tabs::short(&full) } else { full.clone() };
                    let r = ui.add(egui::Label::new(rich(&shown, 13.0, hex(0xc4b8bf))).wrap());
                    if brief && shown != full {
                        r.on_hover_text(full);
                    }
                }
                if !self.warn.is_empty() {
                    ui.add(egui::Label::new(tb(self.warn, 13.0, WARN)).wrap());
                }
                // под строкой с кнопками, на всю ширину: иначе картинки идут узким столбиком
                f(ui, false);
                });
            });
        });
    }
}

/// Значение с кнопками минус и плюс.
pub fn stepper(ui: &mut Ui, v: f64, lo: f64, hi: f64, step: f64, label: &str) -> Option<f64> {
    let mut out = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        // справа налево: «+», значение, «−»
        if pill_btn(ui, "+", CARD2, TXT, 17.0, Vec2::new(10.0, 2.0)).clicked() {
            out = Some(((v + step).min(hi) * 10000.0).round() / 10000.0);
        }
        ui.add_sized(Vec2::new(64.0, 26.0), egui::Label::new(tb(label, 16.0, ACCT)));
        if pill_btn(ui, "\u{2212}", CARD2, TXT, 17.0, Vec2::new(10.0, 2.0)).clicked() {
            out = Some(((v - step).max(lo) * 10000.0).round() / 10000.0);
        }
    });
    out
}

/// Поле для числа: Enter или уход из поля применяют значение, неверное возвращается.
pub fn num_entry(ui: &mut Ui, buf: &mut String, v: f64, lo: f64, hi: f64, int: bool) -> Option<f64> {
    let shown = if int { format!("{}", v as i64) } else { format!("{v:.2}") };
    let id = ui.next_auto_id();
    let focused = ui.memory(|m| m.has_focus(id));
    if !focused {
        *buf = shown;
    }
    let r = ui.add(egui::TextEdit::singleline(buf).id(id).desired_width(64.0).font(bold(16.0)).horizontal_align(Align::Center).margin(Margin::symmetric(4, 4)));
    if r.lost_focus() {
        if let Ok(x) = buf.replace(',', ".").trim().parse::<f64>() {
            let x = x.clamp(lo, hi);
            return Some(if int { x.round() } else { x });
        }
    }
    None
}

pub fn wrap(ui: &mut Ui, text: impl Into<String>, size: f32, c: Color32) {
    ui.add(egui::Label::new(t(text, size, c)).wrap());
}

/// Кадр во весь экран приложения: открывается щелчком, закрывается щелчком или Esc.
pub fn zoom(ctx: &egui::Context, path: &str) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("vasu_zoom"), path.to_string()));
}

pub fn shot(ui: &mut egui::Ui, path: &str, size: egui::Vec2) {
    let img = egui::Image::new(format!("file:///{path}")).fit_to_exact_size(size).corner_radius(6).sense(egui::Sense::click());
    if ui.add(img).on_hover_cursor(egui::CursorIcon::ZoomIn).clicked() {
        zoom(ui.ctx(), path);
    }
}

pub fn zoom_view(ctx: &egui::Context) {
    let id = egui::Id::new("vasu_zoom");
    let Some(path) = ctx.data(|d| d.get_temp::<String>(id)) else { return };
    let max = ctx.content_rect().size() * 0.94;
    let r = egui::Modal::new(egui::Id::new("vasu_zoom_modal")).backdrop_color(egui::Color32::from_black_alpha(220)).frame(egui::Frame::new()).show(ctx, |ui| {
        ui.add(egui::Image::new(format!("file:///{path}")).fit_to_exact_size(max).sense(egui::Sense::click())).clicked()
    });
    if r.inner || r.should_close() {
        ctx.data_mut(|d| d.remove::<String>(id));
    }
}
