//! 3D-просмотр модели из мода прямо на странице: чтение — source2-model (из Deadlock Mod Manager, GPL-3.0), рисуем сами на процессоре.

use crate::ui::*;
use egui::{Align, ColorImage, CornerRadius, Frame, Layout, Sense, TextureHandle, Ui, Vec2};
use source2_model::vpk_extract::VpkArchive;
use source2_model::{RenderModel, Resource};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

struct Tex {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

struct Part {
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    tris: Vec<[u32; 3]>,
    tex: Option<usize>,
    color: [f32; 3],
    /// прозрачные пиксели текстуры не рисуем
    cut: bool,
}

pub struct Mesh {
    parts: Vec<Part>,
    texs: Vec<Tex>,
    center: [f32; 3],
    height: f32,
    width: f32,
    /// поворот, при котором модель смотрит на зрителя
    front: f32,
    /// модель взята из игры, мод только перекрашивает её
    recolor: bool,
}

type Loaded = (String, Vec<String>, Result<Mesh, String>);

pub struct View {
    /// страница мода, на которой показываем
    pub page: String,
    /// id установленного мода; пусто — скачано только для просмотра
    pub item: String,
    /// прокрутить страницу к просмотру
    pub reveal: bool,
    title: String,
    vpk: String,
    game_pak: String,
    models: Vec<String>,
    cur: usize,
    /// из потока: пакет, список моделей в нём и разобранная модель
    rx: Option<Receiver<Loaded>>,
    /// ход загрузки, пока модели ещё нет
    note: Arc<Mutex<String>>,
    /// временные файлы просмотра без установки; удаляются вместе с окном
    temp: Option<String>,
    mesh: Option<Result<Mesh, String>>,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    tex: Option<TextureHandle>,
    drawn: (f32, f32, f32, usize, usize),
}

/// Есть ли что показать: своя модель героя или перекраска (текстуры и материалы в папке героя).
pub fn has_hero(paths: &[String]) -> bool {
    paths.iter().any(|p| hero_dir(p).is_some() && [".vmdl_c", ".vtex_c", ".vmat_c"].iter().any(|x| p.ends_with(x)))
}

/// `models/heroes*/имя` из пути файла героя.
fn hero_dir(p: &str) -> Option<&str> {
    let mut slash = p.match_indices('/').map(|(i, _)| i);
    let end = slash.nth(2)?;
    p.starts_with("models/heroes").then(|| &p[..end])
}

/// Модели мода, крупные (обычно это сам персонаж) — первыми. У перекраски своих нет: берём из игры модели тех героев, чьи файлы она меняет.
/// Основная модель героя («yamato» в папке yamato_v2), а не цепь, запасная копия или предмет способности.
fn is_character(p: &str) -> bool {
    let stem = p.rsplit('/').next().unwrap_or(p).trim_end_matches(".vmdl_c");
    hero_dir(p).and_then(|d| d.rsplit('/').next()).is_some_and(|d| d.starts_with(stem))
}

pub fn models(vpk: &str, paths: &[String], game_pak: &str) -> Vec<String> {
    let mut v: Vec<String> = paths.iter().filter(|p| p.ends_with(".vmdl_c") && hero_dir(p).is_some()).cloned().collect();
    if !v.is_empty() {
        if let Ok(a) = VpkArchive::open(Path::new(vpk)) {
            // сначала основная модель героя («yamato» в папке yamato_v2), а не запасные и мелочь рядом
            v.sort_by_key(|p| std::cmp::Reverse((is_character(p), a.entry_size(p).unwrap_or(0))));
        }
        // по одной модели на персонажа: запасные копии и части способностей не показываем
        let mut seen = std::collections::BTreeSet::new();
        v.retain(|p| hero_dir(p).is_some_and(|d| seen.insert(d.to_string())));
        return v;
    }
    let Ok(game) = VpkArchive::open(Path::new(game_pak)) else { return v };
    let all = game.list_entries();
    // перекраска: сначала файлы мода, остальное из игры, как при показе
    let Ok(mine) = VpkArchive::open(Path::new(vpk)) else { return v };
    let set: std::collections::HashSet<String> = paths.iter().map(|p| compiled(p)).collect();
    let dirs: std::collections::BTreeSet<&str> = paths.iter().filter_map(|p| hero_dir(p)).collect();
    for dir in dirs {
        let name = dir.rsplit('/').next().unwrap_or(dir);
        let best = all.iter().filter(|p| p.ends_with(".vmdl_c") && hero_dir(p) == Some(dir))
            .max_by_key(|p| (p.ends_with(&format!("/{name}.vmdl_c")), game.entry_size(p).unwrap_or(0)));
        v.extend(best.cloned());
    }
    // в папке героя лежат и текстуры способностей: перекраска — только если мод красит саму модель персонажа
    let archive = mine.with_fallbacks(vec![Arc::new(game)]);
    v.retain(|model| {
        source2_model::model_materials(&archive, model).unwrap_or_default().iter().any(|mat| {
            set.contains(&compiled(mat)) || source2_model::material_color_texture(&archive, mat).is_some_and(|tex| set.contains(&compiled(&tex)))
        })
    });
    v
}

/// Путь ресурса в том виде, как он лежит в пакете.
fn compiled(p: &str) -> String {
    let p = p.to_ascii_lowercase();
    if p.ends_with("_c") { p } else { p + "_c" }
}

/// Что мод делает с персонажем по списку из `models`; None — внешность не трогает.
pub fn look(list: &[String], paths: &[String]) -> Option<&'static str> {
    let own = list.iter().any(|m| paths.contains(m));
    (!list.is_empty()).then_some(if own { "Новая модель" } else { "Перекраска" })
}

fn load(vpk: &str, game_pak: &str, model: &str) -> Result<Mesh, String> {
    let e = |x: source2_model::Source2Error| x.to_string();
    let mut archive = VpkArchive::open(Path::new(vpk)).map_err(e)?;
    // материалы и общие части часто лежат только в самой игре
    if let Ok(game) = VpkArchive::open(Path::new(game_pak)) {
        archive = archive.with_fallbacks(vec![Arc::new(game)]);
    }
    // проверка, что это ресурс, до тяжёлого разбора
    let recolor = !VpkArchive::open(Path::new(vpk)).map_err(e)?.list_entries().iter().any(|p| p == model);
    Resource::parse(archive.extract_entry(model).map_err(e)?).map_err(e)?;
    let mut mesh = build(source2_model::decode_model_render_model_from_archive(&archive, model).map_err(e)?)?;
    mesh.recolor = recolor;
    Ok(mesh)
}

fn build(m: RenderModel) -> Result<Mesh, String> {
    let mut texs = Vec::new();
    let mut slot: Vec<Option<usize>> = Vec::new();
    for mat in &m.materials {
        let img = mat.base_color_png.as_ref().and_then(|b| image::load_from_memory(b).ok());
        slot.push(img.map(|i| {
            let i = if i.width() > 1024 || i.height() > 1024 { i.thumbnail(1024, 1024) } else { i };
            let i = i.into_rgba8();
            texs.push(Tex { w: i.width() as usize, h: i.height() as usize, px: i.into_raw() });
            texs.len() - 1
        }));
    }
    let mut parts = Vec::new();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &m.primitives {
        if p.mesh_group_mask & m.default_mesh_group_mask == 0 {
            continue;
        }
        let pos: Vec<[f32; 3]> = p.positions.chunks_exact(3).map(|c| [c[0], -c[2], c[1]]).collect(); // в модели верх — Y, а рисуем с Z вверх
        let n = pos.len() as u32;
        let tris: Vec<[u32; 3]> = p.indices.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).filter(|t| t.iter().all(|&i| i < n)).collect();
        if tris.is_empty() {
            continue;
        }
        for v in &pos {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        let uv = p.texcoords.as_ref().map(|t| t.chunks_exact(2).map(|c| [c[0], c[1]]).collect()).unwrap_or_default();
        let mat = m.materials.get(p.material);
        let tex = slot.get(p.material).copied().flatten();
        let color = mat.map_or([0.7; 3], |m| [m.base_color_factor[0], m.base_color_factor[1], m.base_color_factor[2]]);
        let cut = mat.is_some_and(|m| !matches!(m.alpha_mode, source2_model::vmesh::MaterialAlphaMode::Opaque));
        parts.push(Part { pos, uv, tris, tex, color, cut });
    }
    if parts.is_empty() {
        return Err("в модели нет геометрии".into());
    }
    let center = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    let height = (hi[2] - lo[2]).max(1.0);
    let width = (hi[0] - lo[0]).hypot(hi[1] - lo[1]).max(1.0);
    // куда смотрит модель, видно по костям: пары «…_L» и «…_R» задают, где у неё лево
    let mut left = [0.0f32; 2];
    if let Some(s) = &m.skeleton {
        for l in &s.bones {
            let Some(base) = l.name.strip_suffix("_L").or_else(|| l.name.strip_suffix("_l")) else { continue };
            if let Some(r) = s.bones.iter().find(|r| r.name.strip_suffix("_R").or_else(|| r.name.strip_suffix("_r")) == Some(base)) {
                left[0] += l.model_bind_matrix[12] - r.model_bind_matrix[12];
                left[1] += l.model_bind_matrix[14] - r.model_bind_matrix[14];
            }
        }
    }
    let front = if left == [0.0; 2] { 0.0 } else { -(-left[0]).atan2(-left[1]) };
    Ok(Mesh { parts, texs, center, height, width, front, recolor: false })
}

/// Ортогональная проекция с буфером глубины. Ось Z модели — вверх, взгляд спереди (с +X).
pub fn render(m: &Mesh, yaw: f32, pitch: f32, zoom: f32, w: usize, h: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; w * h * 4];
    let mut depth = vec![f32::MIN; w * h];
    let k = zoom * 0.94 * (h as f32 / m.height).min(w as f32 / m.width);
    let (sy, cy) = (yaw + m.front).sin_cos();
    let (sp, cp) = pitch.sin_cos();
    for part in &m.parts {
        let tex = part.tex.map(|i| &m.texs[i]).filter(|_| part.uv.len() == part.pos.len());
        let flat = part.color.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
        // экранные x, y и глубина (больше — ближе к зрителю)
        let s: Vec<[f32; 3]> = part.pos.iter().map(|v| {
            let [x, y, z] = [v[0] - m.center[0], v[1] - m.center[1], v[2] - m.center[2]];
            let (x, y) = (x * cy - y * sy, x * sy + y * cy);
            let (d, u) = (x * cp + z * sp, z * cp - x * sp);
            [w as f32 / 2.0 + y * k, h as f32 / 2.0 - u * k, d * k]
        }).collect();
        for t in &part.tris {
            let [a, b, c] = t.map(|i| s[i as usize]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area.abs() < 1e-6 {
                continue;
            }
            // освещение по наклону грани к зрителю
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], area];
            let light = 0.5 + 0.5 * area.abs() / (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
            let x1 = (a[0].max(b[0]).max(c[0]).ceil() as usize).min(w);
            let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
            let y1 = (a[1].max(b[1]).max(c[1]).ceil() as usize).min(h);
            for py in y0..y1 {
                for px in x0..x1 {
                    let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                    let w0 = ((b[0] - fx) * (c[1] - fy) - (b[1] - fy) * (c[0] - fx)) / area;
                    let w1 = ((c[0] - fx) * (a[1] - fy) - (c[1] - fy) * (a[0] - fx)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let d = w0 * a[2] + w1 * b[2] + w2 * c[2];
                    let i = py * w + px;
                    if d <= depth[i] {
                        continue;
                    }
                    let mut col = flat;
                    if let Some(tx) = tex {
                        let [u0, u1, u2] = t.map(|i| part.uv[i as usize]);
                        let u = (w0 * u0[0] + w1 * u1[0] + w2 * u2[0]).rem_euclid(1.0);
                        let v = (w0 * u0[1] + w1 * u1[1] + w2 * u2[1]).rem_euclid(1.0);
                        let at = (((v * tx.h as f32) as usize).min(tx.h - 1) * tx.w + ((u * tx.w as f32) as usize).min(tx.w - 1)) * 4;
                        if part.cut && tx.px[at + 3] < 96 {
                            continue;
                        }
                        col = [tx.px[at], tx.px[at + 1], tx.px[at + 2]];
                    }
                    depth[i] = d;
                    for (o, c) in rgba[i * 4..i * 4 + 3].iter_mut().zip(col) {
                        *o = (c as f32 * light) as u8;
                    }
                    rgba[i * 4 + 3] = 255;
                }
            }
        }
    }
    rgba
}

impl View {
    fn empty(title: String, game_pak: String) -> View {
        View { page: String::new(), item: String::new(), reveal: false, title, vpk: String::new(), game_pak, models: Vec::new(), cur: 0, rx: None, note: Default::default(), temp: None, mesh: None, yaw: 0.25, pitch: 0.0, zoom: 1.0, tex: None, drawn: (0.0, 0.0, 0.0, 0, 0) }
    }

    pub fn open(title: String, vpk: String, game_pak: String, models: Vec<String>, ctx: &egui::Context) -> View {
        let mut v = View::empty(title, game_pak);
        (v.vpk, v.models) = (vpk, models);
        v.start(ctx);
        v
    }

    /// Отдельный .vpk (вшитый скин): список моделей берём из него самого.
    pub fn open_file(title: String, vpk: String, game_pak: String, ctx: &egui::Context) -> View {
        let paths = VpkArchive::open(Path::new(&vpk)).map(|a| a.list_entries()).unwrap_or_default();
        let list = models(&vpk, &paths, &game_pak);
        View::open(title, vpk, game_pak, list, ctx)
    }

    /// Просмотр без установки: скачать в свою временную папку dir, распаковать и показать.
    pub fn download(title: String, url: String, dir: String, game_pak: String, ctx: &egui::Context) -> View {
        let mut v = View::empty(title, game_pak.clone());
        v.temp = Some(dir.clone());
        let (tx, rx) = channel();
        v.rx = Some(rx);
        let (note, ctx) = (v.note.clone(), ctx.clone());
        std::thread::spawn(move || {
            let say = |s: String| {
                if let Ok(mut n) = note.lock() {
                    *n = s;
                }
                ctx.request_repaint();
            };
            let found = (|| -> Result<(String, Vec<String>), String> {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let file = format!("{dir}/download");
                let mut last = u64::MAX;
                crate::browse::download(&url, &file, &mut |n, t| {
                    let p = if t > 0 { 100 * n / t } else { 0 };
                    if p != last {
                        last = p;
                        say(format!("{} {p}%", crate::i18n::tr("Скачиваю")));
                    }
                }).map_err(|e| format!("не скачалось: {e}"))?;
                say(crate::i18n::tr("Распаковываю…").to_string());
                let vpks = std::panic::catch_unwind(|| crate::mods::unpack(&file, &dir)).unwrap_or_else(|_| Err("архив не распаковать".into()))?;
                let lists: Vec<(String, Vec<String>)> = vpks.into_iter().filter_map(|v| VpkArchive::open(Path::new(&v)).ok().map(|a| (v, a.list_entries()))).collect();
                // в архиве бывает несколько пакетов: сначала тот, где есть сама модель, а уже потом перекраска
                let model = |p: &str| p.ends_with(".vmdl_c") && hero_dir(p).is_some();
                let mut lists = lists;
                lists.sort_by_key(|(_, p)| !p.iter().any(|p| model(p)));
                for (vpk, paths) in lists.iter().filter(|(_, p)| has_hero(p)) {
                    let list = models(vpk, paths, &game_pak);
                    if !list.is_empty() {
                        return Ok((vpk.clone(), list));
                    }
                }
                Err(crate::i18n::tr("этот мод не меняет внешность персонажа — смотреть нечего").to_string())
            })();
            let res = match found {
                Ok((vpk, list)) => {
                    say(crate::i18n::tr("Загрузка…").to_string());
                    let mesh = match list.first() {
                        Some(model) => safe_load(&vpk, &game_pak, model),
                        None => Err(crate::i18n::tr("в игре не нашлась модель этого героя").to_string()),
                    };
                    (vpk, list, mesh)
                }
                Err(e) => (String::new(), Vec::new(), Err(e)),
            };
            // окно уже закрыли — убрать за собой
            if tx.send(res).is_err() {
                let _ = std::fs::remove_dir_all(&dir);
            }
            ctx.request_repaint();
        });
        v
    }

    fn start(&mut self, ctx: &egui::Context) {
        let Some(model) = self.models.get(self.cur).cloned() else {
            (self.rx, self.mesh, self.tex) = (None, Some(Err(crate::i18n::tr("в игре не нашлась модель этого героя").to_string())), None);
            return;
        };
        let (vpk, game, list, ctx) = (self.vpk.clone(), self.game_pak.clone(), self.models.clone(), ctx.clone());
        let (tx, rx) = channel();
        (self.rx, self.mesh, self.tex) = (Some(rx), None, None);
        std::thread::spawn(move || {
            let mesh = safe_load(&vpk, &game, &model);
            let _ = tx.send((vpk, list, mesh));
            ctx.request_repaint();
        });
    }
}

impl Drop for View {
    fn drop(&mut self) {
        if let Some(d) = &self.temp {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// Чужой файл может уронить разбор — окно должно показать ошибку, а не зависнуть на «Загрузке».
fn safe_load(vpk: &str, game_pak: &str, model: &str) -> Result<Mesh, String> {
    std::panic::catch_unwind(|| load(vpk, game_pak, model)).unwrap_or_else(|_| Err("файл модели не разобрать".into()))
}

/// Рамка блока: название сверху, справа — то, что рисует `right`.
fn card(ui: &mut Ui, name: &str, right: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui, Vec2)) -> egui::Rect {
    let screen = ui.ctx().content_rect().height();
    Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(6)).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(tb("3D-модель", 16.0, TXT));
                ui.label(t(name, 12.0, MUT));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), right);
        });
        ui.add_space(6.0);
        let size = Vec2::new(ui.available_width(), (screen - 330.0).clamp(300.0, 520.0));
        body(ui, size);
    }).response.rect
}

/// Блок с моделью; false — пользователь нажал «Закрыть».
pub fn panel(v: &mut View, ui: &mut Ui) -> bool {
    if let Some(rx) = &v.rx {
        if let Ok(r) = rx.try_recv() {
            (v.vpk, v.models) = (r.0, r.1);
            v.mesh = Some(r.2);
            v.rx = None;
        }
    }
    let (mut keep, mut pick) = (true, v.cur);
    let title = match &v.mesh {
        Some(Ok(m)) => format!("{} · {}", crate::i18n::tr(&v.title), crate::i18n::tr(if m.recolor { "Перекраска" } else { "Новая модель" })),
        _ => v.title.clone(),
    };
    let rect = card(ui, &title, |ui| {
        if pill_btn(ui, "Закрыть", CARD2, TXT, 13.0, Vec2::new(12.0, 4.0)).clicked() {
            keep = false;
        }
        if v.models.len() > 1 {
            let name = |p: &str| p.rsplit('/').next().unwrap_or(p).trim_end_matches(".vmdl_c").to_string();
            egui::ComboBox::from_id_salt("vasu_3d_model").selected_text(name(&v.models[v.cur])).show_ui(ui, |ui| {
                for (i, p) in v.models.iter().enumerate() {
                    ui.selectable_value(&mut pick, i, name(p));
                }
            });
        }
    }, |ui, size| {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::drag());
        ui.painter().rect_filled(rect, CornerRadius::same(6), BG);
        match &v.mesh {
            None => {
                let note = v.note.lock().map(|n| n.clone()).unwrap_or_default();
                let note = if note.is_empty() { crate::i18n::tr("Загрузка…").to_string() } else { note };
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, note, egui::FontId::proportional(16.0), MUT);
            }
            Some(Err(e)) => {
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, crate::i18n::tr(e), egui::FontId::proportional(13.0), BAD);
            }
            Some(Ok(mesh)) => {
                if resp.dragged() {
                    let d = resp.drag_delta();
                    v.yaw += d.x * 0.012;
                    v.pitch = (v.pitch + d.y * 0.008).clamp(-1.2, 1.2);
                }
                // простое колесо листает страницу, приближение — с Ctrl
                if resp.hovered() {
                    v.zoom = (v.zoom * ui.input(|i| i.zoom_delta())).clamp(0.6, 4.0);
                }
                let ppp = ui.ctx().pixels_per_point();
                let now = (v.yaw, v.pitch, v.zoom, (rect.width() * ppp) as usize, (rect.height() * ppp) as usize);
                if v.tex.is_none() || v.drawn != now {
                    let img = ColorImage::from_rgba_unmultiplied([now.3, now.4], &render(mesh, now.0, now.1, now.2, now.3, now.4));
                    v.drawn = now;
                    v.tex = Some(ui.ctx().load_texture("vasu_3d", img, egui::TextureOptions::LINEAR));
                }
                if let Some(tex) = &v.tex {
                    ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
                ui.painter().text(rect.center_bottom() - Vec2::new(0.0, 8.0), egui::Align2::CENTER_BOTTOM, crate::i18n::tr("Тяните мышью, чтобы повернуть; Ctrl + колесо — приблизить."), egui::FontId::proportional(12.0), MUT);
            }
        }
    });
    if pick != v.cur {
        v.cur = pick;
        v.start(ui.ctx());
    }
    if std::mem::take(&mut v.reveal) {
        ui.scroll_to_rect(rect, Some(Align::Center));
    }
    keep
}

#[cfg(test)]
mod t {
    #[test]
    fn only_characters() {
        use super::*;
        assert!(is_character("models/heroes_wip/punkgoat/punkgoat.vmdl_c"));
        assert!(is_character("models/heroes_staging/hornet_v3/hornet.vmdl_c"));
        assert!(!is_character("models/heroes_wip/punkgoat/punkgoat_chain.vmdl_c"));
        assert!(!is_character("models/abilities/tigger.vmdl_c"));
    }

    /// На игре и вшитых модах: VASU_TEST_GAME=.../citadel/pak01_dir.vpk VASU_TEST_LIB=lib VASU_TEST_OUT=dir cargo test -- --ignored repaint
    #[test]
    #[ignore]
    fn repaint_detection() {
        use super::*;
        let var = |n: &str| std::env::var(n).unwrap();
        let (game, lib, out) = (var("VASU_TEST_GAME"), var("VASU_TEST_LIB"), var("VASU_TEST_OUT"));
        let classify = |vpk: &str| {
            let paths = VpkArchive::open(Path::new(vpk)).unwrap().list_entries();
            let start = std::time::Instant::now();
            let list = models(vpk, &paths, &game);
            println!("{vpk}: {:?} {list:?} {:?}", look(&list, &paths), start.elapsed());
            look(&list, &paths)
        };
        // тигр: текстуры лежат в папке героя, но это способность
        assert_eq!(classify(&format!("{lib}/violet.vpk")), None);
        assert_eq!(classify(&format!("{lib}/haze_model.vpk")), Some("Новая модель"));
        // перекраска: пакет с одной цветной текстурой, которой нарисована модель игры
        let archive = VpkArchive::open(Path::new(&game)).unwrap();
        for hero in ["models/heroes_staging/haze/haze.vmdl_c", "models/heroes_staging/hornet_v3/hornet.vmdl_c", "models/heroes_wip/artist/artist.vmdl_c"] {
            let textures: Vec<String> = source2_model::model_materials(&archive, hero).unwrap().iter()
                .filter_map(|m| source2_model::material_color_texture(&archive, m)).map(|t| compiled(&t)).collect();
            println!("{hero}: {} цветных текстур, первая {}", textures.len(), textures[0]);
            let file = format!("{out}/repaint.vpk");
            let files = [(textures[0].clone(), archive.extract_entry(&textures[0]).unwrap())].into_iter().collect();
            crate::vpk::write(&file, &files).unwrap();
            assert_eq!(classify(&file), Some("Перекраска"), "{hero}");
        }
    }

    #[test]
    fn nearer_triangle_wins() {
        use super::*;
        let part = |x: f32, color| Part { pos: vec![[x, -1.0, -1.0], [x, 1.0, -1.0], [x, 0.0, 1.0]], uv: vec![], tris: vec![[0, 1, 2]], tex: None, color, cut: false };
        let m = Mesh { parts: vec![part(1.0, [1.0, 0.0, 0.0]), part(-1.0, [0.0, 1.0, 0.0])], texs: vec![], center: [0.0; 3], height: 2.0, width: 2.0, front: 0.0, recolor: false };
        let img = render(&m, 0.0, 0.0, 1.0, 20, 20);
        let px = &img[(10 * 20 + 10) * 4..][..4];
        assert!(px[0] > 200 && px[1] == 0, "{px:?}");
    }

    /// На настоящем моде: VASU_TEST_MOD=pakNN_dir.vpk VASU_TEST_GAME=.../citadel/pak01_dir.vpk VASU_TEST_OUT=dir cargo test -- --ignored real_model
    #[test]
    #[ignore]
    fn real_model() {
        use super::*;
        let var = |n: &str| std::env::var(n).unwrap();
        let (vpk, game, out) = (var("VASU_TEST_MOD"), var("VASU_TEST_GAME"), var("VASU_TEST_OUT"));
        let paths: Vec<String> = VpkArchive::open(Path::new(&vpk)).unwrap().list_entries();
        // VASU_TEST_PATH — притвориться перекраской с одним таким файлом
        let paths = std::env::var("VASU_TEST_PATH").map(|p| vec![p]).unwrap_or(paths);
        let list = models(&vpk, &paths, &game);
        println!("models: {list:?}");
        let start = std::time::Instant::now();
        let m = load(&vpk, &game, &list[0]).unwrap();
        println!("load {:?}; parts {}, textures {}, height {}, width {}", start.elapsed(), m.parts.len(), m.texs.len(), m.height, m.width);
        for (i, yaw) in [0.0f32, 1.57].iter().enumerate() {
            let start = std::time::Instant::now();
            let img = render(&m, *yaw, 0.0, 1.0, 600, 760);
            println!("render {:?}", start.elapsed());
            let name = Path::new(&vpk).file_stem().unwrap().to_string_lossy().into_owned();
            image::save_buffer(format!("{out}/{name}_{i}.png"), &img, 600, 760, image::ColorType::Rgba8).unwrap();
        }
    }

    /// Просмотр без установки: VASU_TEST_URL=ссылка на файл мода, плюс VASU_TEST_GAME; cargo test -- --ignored preview_download
    #[test]
    #[ignore]
    fn preview_download() {
        use super::*;
        let var = |n: &str| std::env::var(n).unwrap();
        let dir = format!("{}/dl_test", var("VASU_TEST_OUT"));
        let v = View::download("t".into(), var("VASU_TEST_URL"), dir.clone(), var("VASU_TEST_GAME"), &egui::Context::default());
        let (_, list, mesh) = v.rx.as_ref().unwrap().recv().unwrap();
        println!("models: {list:?}");
        let m = mesh.unwrap();
        println!("parts {}, textures {}", m.parts.len(), m.texs.len());
        drop(v);
        assert!(!Path::new(&dir).exists(), "временные файлы остались");
    }
}
