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
            }
            f(self, ui, right);
        });
    }
    /// Что сейчас с пунктом: стоит он в игре или нет, и ждёт ли переключение «Применить».
    fn state_line(&self, k: &str) -> (&'static str, Color32) {
        let on = self.b(k);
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
    fn simple(&mut self, ui: &mut Ui, c: Card, key: &str) {
        self.card(ui, c, Some(key), |_, _, _| {});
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

pub fn tab_packs(m: &mut Main, ui: &mut Ui) {
    let p = m.eng.pack.clone();
    let (base, opt) = (arr(&p, "base"), arr(&p, "option"));
    let (hud, gi) = (find(base, "hud"), find(base, "gameinfo"));
    m.banner(ui, "Оптимизация", "Настройки взяты из паков CompLock (deadlockconfig.com): HUD++, исправления движка, урезанные эффекты и физика. Чем выше пункт в списке, тем он важнее. Прирост FPS считается по данным того же сайта.");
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
    // --- HUD++ ---
    heading(ui, "HUD++", "Чище и легче HUD. Автор: HoppCX и jcStani");
    m.card(ui, Card::new("Общий режим", "Четыре кнопки выставляют пункты ниже сразу; поменяете пункт руками, режим станет «Свой». Что входит всегда:")
        .badges(Main::gain_badges(&hud, None)), None, |m, ui, r| {
        if r {
            m.seg_key(ui, "hud.mode", &[("off", "Выкл"), ("min", "Минимум"), ("std", "Стандарт"), ("max", "Максимум"), ("custom", "Свой")]);
        } else {
            for s in catalog::HUD_BASE_POINTS {
                wrap(ui, format!("•  {s}"), 13.0, MUT);
            }
            ui.add_space(6.0);
            ui.add(egui::Label::new(tb(catalog::hud_mode_text(&m.s("hud.mode")), 13.0, ACCT)).wrap());
            ui.add_space(8.0);
            if btn(ui, if m.benching { "Идёт замер…" } else { "Проверить систему" }).clicked() && !m.benching {
                m.ask_bench();
            }
        }
    });
    for (k, _, title, desc, _) in catalog::HUD_FEATS {
        let key = format!("hud.{k}");
        m.card(ui, Card::new(title, desc), Some(&key), |m, ui, r| {
            // выбор стиля только картинками: кнопки справа сужали карточку, и кадры шли столбиком
            if *k != "oldbars" || r {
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
    }
    m.card(ui, Card::new("Белая вспышка врага при попадании", "Модель врага вспыхивает белым от пуль, хедшотов и спирита. В самой игре такого нет: это даёт встроенный мод VASU+ Hit Flash. Включите его, чтобы вспышка появилась; выключите, чтобы убрать. В игру попадает после «Применить»."), None, |m, ui, r| {
        if !r {
            return;
        }
        let glow = |e: &serde_json::Value| crate::mods::s(e, "name") == "VASU+ Hit Flash";
        let mut on = m.eng.items().iter().any(|e| glow(e) && crate::mods::enabled(e));
        if switch(ui, &mut on) {
            for e in m.eng.items_mut().iter_mut().filter(|e| glow(e)) {
                e["enabled"] = on.into();
            }
            m.mods_changed();
        }
        ui.add_space(12.0);
    });
    wrap(ui, catalog::HUD_NOTE, 12.0, MUT);
    // --- движок ---
    m.card(ui, Card::new(vs(&gi, "title"), "Основные настройки движка CompLock. Ставятся всегда; внизу их можно разобрать по группам.").badges(Main::gain_badges(&gi, None)), None, |_, _, _| {});
    heading(ui, "Угол обзора (FOV)", "Параметр r_aspectratio: чем число больше, тем шире обзор по бокам и тем дальше кажется персонаж");
    m.card(ui, Card::new("Угол обзора", "Впишите своё число (от 1.00 до 4.00) или нажмите − и +. Быстрые значения справа внизу."), None, |m, ui, r| {
        if r {
            m.number(ui, "fov", 1.0, 4.0, 0.05, false, &|v| format!("{v:.2}"));
            return;
        }
        ui.add_space(6.0);
        wrap(ui, "Стандарт игры: «авто» (0), по вашему экрану; на 16:9 это ≈ 1.78. Пак CompLock ставит 2.15, диапазон ползунка 1.85–2.6.", 13.0, MUT);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            m.sw(ui, "fov.auto");
            ui.label(t("  Не менять, оставить стандарт игры", 13.0, TXT));
            if m.b("fov.auto") {
                ui.label(t("используется стандарт игры (значение не записывается)", 13.0, WARN));
            }
        });
        m.quick(ui, &[1.78, 2.15, 2.40, 2.60], "fov", "fov.auto");
    });
    // --- исправления движка ---
    heading(ui, "Исправления движка", "Меньше работы на кадр. Картинка почти не меняется. Каждый пункт можно выключить отдельно.");
    let eg = catalog::eng_groups(&engine::lib());
    let mut keys = vec!["opt.soundcap".to_string()];
    keys.extend(catalog::ENG_GROUPS.iter().map(|g| format!("eng.{}", g.0)));
    m.master_btns(ui, &keys);
    m.card(ui, Card::new("Ограничение обновления звуков",
        "Обычно движок пересчитывает пространственный звук каждого играющего звука на каждом кадре; в командной драке их около 80 одновременно. \
С ограничением каждый звук обновляется раз в 15–17 мс, примерно как серверный тик 64 Гц, со сдвигом по времени, чтобы обновления размазались по кадрам. \
Новые звуки по-прежнему стартуют мгновенно.\nАвтор: HoppCX").badges(Main::gain_badges(&find(opt, "soundcap"), None)), Some("opt.soundcap"), |_, _, _| {});
    for (gid, _, title, text) in catalog::ENG_GROUPS {
        let n = eg.get(*gid).map_or(0, |v| v.len());
        m.card(ui, Card::new(title, text).badges(vec![(format!("{n} парам."), "mut")]), Some(&format!("eng.{gid}")), |m, ui, right| {
            if right || *gid != "view" {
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
            ui.add_space(4.0);
            ui.add(egui::Label::new(t("Больше значение: дальние здания и герои видны дальше, но в кадр попадает больше объектов, \
и FPS может немного упасть (заметнее на слабой видеокарте). Меньше значение: дальнее обрезается, FPS чуть выше. \
В игре без модов: 4500 для размера карты и 6000 для дальности.", 12.0, MUT)).wrap());
        });
    }
    // --- эффекты и карта ---
    heading(ui, "Эффекты и карта", "Меньше отрисовки. Внешний вид меняется.");
    let pp = find(opt, "particles");
    let mut keys: Vec<String> = catalog::PGROUPS.iter().map(|g| format!("part.{}", g.0)).collect();
    keys.extend(["opt.lowdetailmap".into(), "opt.brighterlighting".into()]);
    m.master_btns(ui, &keys);
    snow_card(m, ui);
    m.simple(ui, Card::new("Убрать туман", "Градиентный, кубмап и объёмный туман не рисуются."), "fog.off");
    let cur = m.s("particles");
    let ch = arr(&pp, "choice").iter().find(|c| vs(c, "id") == cur).cloned();
    let popts: Vec<(String, String)> = arr(&pp, "choice").iter().map(|c| (vs(c, "id").to_string(), catalog::ptracer(vs(c, "id")).0.to_string())).collect();
    let tracers = arr(&pp, "choice").iter().map(|c| { let (a, b) = catalog::ptracer(vs(c, "id")); format!("{a}: {b}") }).collect::<Vec<_>>().join("  ·  ");
    m.card(ui, Card::new("Урезанные частицы",
        "Способности, предметы, взрывы и подбираемые предметы теряют свечение, вспышки, искры и дым; боссы только когда стоят или умирают. \
На карте пропадают туман, пар, дым и блики фонарей, при движении нет пыли, а оставшиеся декорации рисуют вдвое меньше частиц. \
Формы и предупреждающие кольца остаются. Ниже можно включить урезание отдельно для каждой группы.\nАвтор: HoppCX и jcStani")
        .badges(Main::gain_badges(&pp, ch.as_ref())), None, |m, ui, r| {
        if r {
            let o: Vec<(&str, &str)> = popts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            m.seg_key(ui, "particles", &o);
        } else {
            wrap(ui, format!("Трассы: {tracers}"), 13.0, MUT);
        }
    });
    for (gid, title, text, _) in catalog::PGROUPS {
        m.simple(ui, Card::new(title, text), &format!("part.{gid}"));
    }
    m.simple(ui, Card::new("Низкая детализация карты", "По умолчанию не применяется: объекты теряют детали и становятся плоскими. 414 текстур и 676 материалов заменены лёгкими версиями: \
дорога без разметки, тёмные билборды, проще материалы. Меньшие текстуры занимают меньше видеопамяти и пропускной способности, простые материалы дешевле считать.\nАвтор: jcStani")
        .badges(Main::gain_badges(&find(opt, "lowdetailmap"), None)), "opt.lowdetailmap");
    m.simple(ui, Card::new("Не ухудшать текстуры", "Часть настроек движка из «World detail» урезает текстуры: бюджет видеопамяти под текстуры, фильтрацию (резкость под углом) \
и разрешение декалей. Галочка включена: эти пять параметров не записываются, текстуры как в игре. Выключите, чтобы взять немного FPS ценой качества."), "keep.tex");
    m.simple(ui, Card::new("Оставить детали ковров", "Ковры и ковровые дорожки (в хидауте и на картах) не заменяются лёгкими версиями: сохраняют узор и рельеф, а не становятся плоскими. \
Работает вместе с «Низкой детализацией карты»; цена мала, это несколько десятков текстур из 414."), "keep.rugs");
    m.simple(ui, Card::new("Яркое освещение", "Светлее и площе: без виньетки, лишнего блума, свечения ламп и бури. Виньетка, локальная экспозиция и блум делают \
полноэкранные проходы каждый кадр; перенастроенный тонмап сохраняет яркость, а уменьшенные облака воронки режут лишнюю прозрачность.\nАвтор: BreadRollius")
        .badges(Main::gain_badges(&find(opt, "brighterlighting"), None)), "opt.brighterlighting");
    // --- физика ---
    heading(ui, "Физика", "Меньше симуляции. Часть вещей перестаёт двигаться.");
    let mut keys: Vec<String> = vec!["opt.ragdolls".into(), "phys.props".into(), "opt.ticklines".into()];
    keys.extend(catalog::HEROES.iter().map(|h| format!("cloth.{}", h.0)));
    m.master_btns(ui, &keys);
    m.simple(ui, Card::new("Убрать рэгдоллы", "Герои и крипы не падают тряпичной куклой при смерти: клиент пропускает физику рэгдоллов.")
        .warn("Игроки в ультимейте Doorman иногда исчезают.").badges(Main::gain_badges(&find(opt, "ragdolls"), None)), "opt.ragdolls");
    m.simple(ui, Card::new("Ломающиеся предметы без обломков", "Бочки, ящики и прочее ломаются, но осколки не создаются (props_break_max_pieces_perframe = 0)."), "phys.props");
    m.simple(ui, Card::new("Убрать деления на полоске HP", "Для своих полосок без делений. Обычно движок создаёт и раскладывает панель на каждый шаг здоровья, даже если деления скрыты стилем; \
шаг в миллион это отключает.").warn("Убирает деления и у обычных полосок.").badges(Main::gain_badges(&find(opt, "ticklines"), None)), "opt.ticklines");
    m.card(ui, Card::new("Симуляция ткани", "Плащи, юбки и платья убраны у героев, у которых они есть. Симуляция ткани считается каждый кадр; \
простое отключение замораживает плащи в позе покоя, поэтому они вырезаются из моделей. Волосы, хвосты и ремни остаются неподвижными. Выберите героев ниже.\nАвтор: HoppCX")
        .warn("Несовместимо с модами, заменяющими модели героев.").badges(Main::gain_badges(&find(opt, "cloth"), None)), None, |_, _, _| {});
    m.card(ui, Card::new("Убрать ткань у героев", "Малиновые: у этих героев ткани не будет. Серые: остаются как в игре."), None, |m, ui, r| {
        if r {
            return;
        }
        ui.add_space(8.0);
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
    // --- полоска HP ---
    heading(ui, "Прежние FPS-настройки", "Набор, который был в gameinfo.gi вручную. По умолчанию выключен: сильно меняет картинку. Включайте по одной группе и смотрите в игре.");
    let keys: Vec<String> = catalog::FPS_GROUPS.iter().map(|g| format!("fps.{}", g.0)).collect();
    m.master_btns(ui, &keys);
    for (id, title, text) in catalog::FPS_GROUPS {
        m.simple(ui, Card::new(title, text), &format!("fps.{id}"));
    }
    heading(ui, "Полоска здоровья над героями", "Одна на выбор");
    m.seg_card(ui, Card::new("Какая полоска", "Стандартная: как в игре. Прямоугольная: ровная полоса здоровья без скосов (мой мод, pak14). \
jcStani: лёгкие полоски без скриптов, синие у союзников, жёлтые у врагов, число HP над вражеской полоской; обновляются так же, как стандартные.")
        .badges(Main::gain_badges(&find(opt, "hpbars"), None)), "hpbar", HPBAR);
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
    p.text(egui::pos2(r.left() + 50.0, r.center().y - 8.0), egui::Align2::LEFT_CENTER, name, bold(13.0), TXT);
    p.text(egui::pos2(r.left() + 50.0, r.center().y + 9.0), egui::Align2::LEFT_CENTER, tr(if *on { "убрана" } else { "как в игре" }), font(11.0), if *on { ACCT } else { MUT });
    let sw = egui::Rect::from_center_size(egui::pos2(r.right() - 30.0, r.center().y), Vec2::new(42.0, 22.0));
    p.rect_filled(sw, egui::CornerRadius::same(11), Color32::from_rgb(0x3d, 0x31, 0x38).lerp_to_gamma(ACC, k));
    p.circle_filled(egui::pos2(egui::lerp(sw.left() + 11.0..=sw.right() - 11.0, k), sw.center().y), 8.0, Color32::WHITE);
    ch
}

pub fn tab_damage(m: &mut Main, ui: &mut Ui) {
    m.banner(ui, "Урон", "Как выглядят цифры урона, который наносите вы. Выберите, затем нажмите «Применить» при закрытой игре. То же меняется прямо в игре: меню паузы, VASU+, вкладка «Урон»; сохранённое в игре важнее выбранного здесь.");
    const KINDS: &[(&str, &str)] = &[("vanilla", "Попадания"), ("cumulative", "Суммой"), ("hidden", "Скрыты")];
    m.card(ui, Card::new("Числа урона", "• Попадания: цифра от каждого попадания, общей суммы нет\n• Суммой: одна растущая цифра на цель\n• Скрыты: цифр нет совсем\nНужны обе сразу, как в самой игре: поставьте в «Оптимизации» режим HUD «Выкл»."), None, |m, ui, r| {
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
    if !m.b("theme") {
        return;
    }
    for (key, label) in [("theme.abil", "Цвет способностей"), ("theme.stam", "Цвет стамины"), ("theme.ammo", "Цвет патронов"), ("theme.points", "Цвет прокачки способностей")] {
        m.card(ui, Card::new(label, ""), None, |m, ui, r| if r {
            let c = egui::Color32::from_hex(&m.s(key)).unwrap_or(egui::Color32::from_rgb(255, 158, 192));
            let mut rgb = [c.r(), c.g(), c.b()];
            if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                m.set(key, format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]));
            }
        });
    }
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
