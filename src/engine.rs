//! Логика без окна: ставит паки CompLock и свои моды в addons Deadlock, правит gameinfo.gi и video.txt.
use crate::{catalog, mods, vpk, vres, win};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::RwLock;

pub type Sel = Map<String, Value>;
pub type R<T> = Result<T, String>;

mod cl_styles;
mod customlock;
mod cl_plus;
mod cl_effects;

pub const SITE: &str = "https://deadlockconfig.com";

/// Та же часть пака в релизе "packs" (выкладывает tools/mirror_packs.ps1); имя файла содержит хеш версии.
fn mirror(url: &str) -> String {
    let name = url.rsplit('/').next().unwrap_or(url);
    format!("https://github.com/emvasu377/vasuplus/releases/download/packs/{name}")
}
const TEMP: &str = ".mylock-part";
const MARK: &str = "// CompLock Pack Builder";

// ---- где лежат файлы ----
pub struct Paths {
    pub app: String,
    pub embedded: bool,
    pub home: String,
    pub lib: String,
    pub data: String,
    pub pointer: String,
}

pub static P: RwLock<Option<Paths>> = RwLock::new(None);

fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

pub fn exe() -> String {
    std::env::current_exe().map(|p| slash(&p)).unwrap_or_default()
}

/// В хвосте exe есть zip с модами: распаковываем его в выбранную папку (даже если exe лежит в ней же,
/// иначе обновлённый exe не обновит lib). Без zip (сборка разработчика) работаем из папки app/lib.
pub fn init_paths() {
    let app = std::env::var("VASU_APP").unwrap_or_else(|_| std::env::current_exe().ok().and_then(|p| p.parent().map(slash)).unwrap_or_default());
    let embedded = std::env::current_exe().ok().and_then(|e| fs::File::open(e).ok()).is_some_and(|f| zip::ZipArchive::new(f).is_ok());
    let la = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| std::env::var("USERPROFILE").unwrap_or_default()).replace('\\', "/");
    let pointer = format!("{la}/VASU+/install.txt");
    let home = fs::read_to_string(&pointer).ok().map(|s| s.trim().replace('\\', "/")).filter(|s| !s.is_empty()).unwrap_or(format!("{la}/VASU+"));
    let base = if embedded { home.clone() } else { app.clone() };
    let data = std::env::var("MYLOCK_DATA").unwrap_or(format!("{base}/data"));
    *P.write().unwrap() = Some(Paths { lib: format!("{base}/lib"), data, app, embedded, home, pointer });
}

pub fn lib() -> String {
    P.read().unwrap().as_ref().unwrap().lib.clone()
}
pub fn data() -> String {
    P.read().unwrap().as_ref().unwrap().data.clone()
}
pub fn with<T>(f: impl FnOnce(&Paths) -> T) -> T {
    f(P.read().unwrap().as_ref().unwrap())
}

/// Запоминает выбранную папку установки.
pub fn set_home(path: &str) -> R<()> {
    let mut g = P.write().unwrap();
    let p = g.as_mut().unwrap();
    p.home = path.replace('\\', "/");
    p.lib = format!("{}/lib", p.home);
    p.data = std::env::var("MYLOCK_DATA").unwrap_or(format!("{}/data", p.home));
    if let Some(d) = Path::new(&p.pointer).parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    fs::write(&p.pointer, &p.home).map_err(|e| e.to_string())
}

fn exe_sig() -> String {
    let m = fs::metadata(exe()).ok();
    let size = m.as_ref().map(|m| m.len()).unwrap_or(0);
    let mt = m.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    format!("{size}:{mt}")
}

/// Уже лежат ли в LIB моды от этого самого exe.
pub fn lib_current() -> bool {
    fs::read_to_string(format!("{}/.sig", lib())).map(|s| s == exe_sig()).unwrap_or(false)
}

/// моды, которые можно не ставить: id, подпись, МБ, начала имён файлов в lib
pub const PARTS: &[(&str, &str, u32, &[&str])] = &[
    ("vin", "Виндикта: скины, звуки выстрелов, прицелы", 378, &["vin_"]),
    ("haze", "Хейза (Kafka): скин и озвучка", 62, &["haze_"]),
    ("venator", "Венатор (Viscount Quinn): скин", 114, &["venator"]),
    ("violet", "Виолет (Tiger Slide Brush)", 17, &["violet"]),
    ("voice", "Голосовые напоминания о таймерах", 21, &["voice_"]),
];

fn part_of(name: &str) -> Option<&'static str> {
    PARTS.iter().find(|p| p.3.iter().any(|pre| name.starts_with(pre))).map(|p| p.0)
}

fn skip_file() -> String {
    format!("{}/skip.txt", with(|p| p.home.clone()))
}

/// От каких модов отказались при установке (переживает обновления).
pub fn skipped() -> Vec<String> {
    fs::read_to_string(skip_file()).unwrap_or_default().split_whitespace().map(String::from).collect()
}

pub fn set_skipped(ids: &[String]) -> R<()> {
    fs::write(skip_file(), ids.join("\n")).map_err(|e| e.to_string())
}

/// Доставить мод, от которого отказались при установке.
pub fn add_part(id: &str) -> R<()> {
    extract(&lib(), &|n| part_of(n) == Some(id), &|_, _| {})?;
    set_skipped(&skipped().into_iter().filter(|x| x != id).collect::<Vec<_>>())
}

/// Моды автора, которые отмечаются при первой установке (все вшиты в exe, имена из SEEDS).
const HIT_FLASH: &str = "VASU+ Hit Flash";
// разметка магазина и быстрой покупки в HUD++ отстала от игры: без этих файлов они берутся из самой игры
const SHOP_FILES: [&str; 5] = [
    "panorama/layout/citadel_hud_hero_shop.vxml_c",
    "panorama/layout/citadel_shop_mod_view.vxml_c",
    "panorama/styles/citadel_hud_hero_shop.vcss_c",
    "panorama/styles/citadel_shop_mod_icon.vcss_c",
    // старые отступы: быстрая покупка наезжала на праздничные слоты
    "panorama/styles/hud_quickbuy.vcss_c",
];
pub const EXTRAS: &[&str] = &["Better Builds", "Deadlock PLUS", "EMVASU outlines", "VASU+ Hit Flash", "Show Rank"];

fn extras_file() -> String {
    format!("{}/extras.txt", with(|p| p.home.clone()))
}

pub fn set_extras(names: &[String]) -> R<()> {
    fs::write(extras_file(), names.join("\n")).map_err(|e| e.to_string())
}

/// Отмеченное в установщике. Читается один раз; None, если установщик ничего не спрашивал (обновление).
pub fn take_extras() -> Option<Vec<String>> {
    let t = fs::read_to_string(extras_file()).ok()?;
    let _ = fs::remove_file(extras_file());
    Some(t.lines().map(String::from).collect())
}

/// Распаковывает вшитый в exe zip (в хвосте файла) в LIB.
pub fn ensure_lib(progress: &dyn Fn(u64, u64)) -> R<bool> {
    if !with(|p| p.embedded) || lib_current() {
        return Ok(false);
    }
    let lib = lib();
    let tmp = format!("{lib}.new");
    let _ = fs::remove_dir_all(&tmp);
    let skip = skipped();
    extract(&tmp, &|n| part_of(n).is_none_or(|p| !skip.iter().any(|s| s == p)), progress)?;
    fs::write(format!("{tmp}/.sig"), exe_sig()).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&lib);
    fs::rename(&tmp, &lib).map_err(|e| e.to_string())?;
    Ok(true)
}

fn extract(dir: &str, want: &dyn Fn(&str) -> bool, progress: &dyn Fn(u64, u64)) -> R<()> {
    let f = fs::File::open(exe()).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("в exe нет вшитых модов: {e}"))?;
    let rel_of = |n: &str| n.replace('\\', "/").split_once('/').map(|x| x.1.to_string()).unwrap_or_else(|| n.to_string());
    let pick = |rel: &str| !rel.contains("..") && want(rel);
    let total: u64 = (0..z.len()).filter_map(|i| z.by_index_raw(i).ok().and_then(|f| f.name().ok().filter(|n| pick(&rel_of(n))).map(|_| f.size()))).sum::<u64>().max(1);
    let mut done = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    for i in 0..z.len() {
        let mut zf = z.by_index(i).map_err(|e| e.to_string())?;
        if zf.is_dir() {
            continue;
        }
        let rel = rel_of(&zf.name().map(|c| c.to_string()).unwrap_or_default());
        if !pick(&rel) {
            continue;
        }
        let dst = format!("{dir}/{rel}");
        if let Some(d) = Path::new(&dst).parent() {
            fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create(&dst).map_err(|e| e.to_string())?;
        loop {
            let n = zf.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            std::io::Write::write_all(&mut out, &buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            progress(done, total);
        }
    }
    Ok(())
}

// ---- данные ----
/// сколько секунд от начала матча -> (звук, подпись)
pub const VOICE: &[(i64, &str, &str)] = &[
    (120, "tt_0200_small_camps", "2:00 малые лагеря"),
    (180, "tt_0300_boxes_and_statues", "3:00 ящики и тайники"),
    (300, "tt_0500_bridge_melee_medium", "5:00 бафф моста, ближние крипы"),
    (480, "tt_0800_large_camps_and_sinners", "8:00 грешники, большие лагеря"),
];
pub const SLOT_VIN: i64 = 11;
pub const SLOT_HPBAR: i64 = 14;
pub const SLOT_VOICE: i64 = 15;
/// чужие герои-моды: ключ выбора -> (слот, файл в lib, подпись)
pub const HERO_MODS: &[(&str, i64, &str, &str)] = &[
    ("mod.haze", 16, "haze_model.vpk", "скин Хейзы"), ("mod.haze.voice", 17, "haze_voice.vpk", "голос Хейзы"),
    ("mod.venator", 18, "venator.vpk", "скин Венатора"), ("mod.violet", 19, "violet.vpk", "мод Виолет"),
    // r_citadel_snow из gameinfo игра не принимает, поэтому материалы подменяются паком:
    // снегопад с нулевым размером хлопьев, снег на дорогах — невидимым материалом самой игры
    ("snow.off", 60, "nosnow.vpk", "без снегопада"), ("snow.ground", 61, "nosnowground.vpk", "без снега на дорогах"),
];

/// настройки gameinfo для обводки; дальность (fade_range) игра из gameinfo не берёт, поэтому её здесь нет
const OUTLINE_CV: &[(&str, &str)] = &[
    ("r_citadel_selection_outline2_offset", "0.5"),
    ("r_citadel_selection_outline2_width", "16"), ("r_citadel_selection_outline2_alpha", "255"),
];
const FLASH_CV: &[(&str, &str)] = &[
    ("citadel_damage_offscreen_indicator_disabled", "false"), ("citadel_trooper_glow_disabled", "1"),
    ("citadel_boss_glow_disabled", "1"), ("citadel_player_glow_disabled", "0"),
];
/// встроенные моды: ключ, файл в lib, название, описание, префикс кадров, группа, настройки gameinfo
const SEEDS: &[(&str, &str, &str, &str, &str, &str, &[(&str, &str)])] = &[
    ("orange_track", "orange_track.vpk", "Orange Track", "Ранг и статистика каждого игрока на экране Tab, профиль по клику. Автор 0rangess_. По умолчанию мод отправляет результаты \
ваших матчей (ID аккаунтов и ники) в свою базу: отключается в его настройках (Tab, правый клик по портрету, Settings, Share my matches).", "ot", "", &[]),
    ("hp_colors", "hp_colors.vpk", "Health Color (поддержка дальтонизма)", "Цвета полосок здоровья и цветовые режимы для дальтоников; настройки и пресеты в меню Esc, сохраняются на ПК. \
HP Colors v3.7.2, автор оригинала на GameBanana. Пересекается с HUD++ (меню Esc и верхняя панель): включайте автофикс.", "hp", "", &[]),
    // раньше VASU+ Glow: тогда новый пользователь получает обводку включённой, а выключивший её у себя — выключенной
    ("emvasu_outlines", "emvasu_outlines.vpk", "EMVASU outlines", "Толстая жёлтая обводка врагов. Дальше примерно 35 м игра её не рисует. Союзники и полоски здоровья как в игре. Автор EMVASU.", "emv", "", OUTLINE_CV),
    ("vasu_glow", "glow_yellow.vpk", "VASU+ Hit Flash", "При попадании враг целиком белеет: тело и голова. Обводку не добавляет, она в EMVASU outlines. Основан на Better Glow.", "hit", "", FLASH_CV),
    // чужие моды без изменений (CC BY-NC-ND 4.0); порядок важен: у кого номер pak меньше, тот и побеждает в общих файлах
    ("better_builds", "better_builds.vpk", "Better Builds", "Удобный просмотр сборок в магазине. Автор paul lock, лицензия CC BY-NC-ND 4.0, без изменений.", "bb", "", &[]),
    ("deadlock_plus_patch", "deadlock_plus_patch.vpk", "Deadlock PLUS патч MHC", "Патч к Deadlock PLUS. Автор landyyssy, лицензия CC BY-NC-ND 4.0, без изменений.", "dp", "", &[]),
    ("deadlock_plus", "deadlock_plus.vpk", "Deadlock PLUS", "Расширенный профиль и интерфейс. Автор landyyssy, лицензия CC BY-NC-ND 4.0, без изменений.", "dp", "", &[]),
    ("show_rank", "show_rank.vpk", "Show Rank", "Ранги игроков и предупреждение о пропаже с линии. Автор Hanturaya, лицензия CC BY-NC-ND 4.0, без изменений.", "sr", "", &[]),
    ("mixer", "mixer_sfx.vpk", "Update Mixer SFX Deadlock", "Обновлённый микшер звука: громкость и баланс эффектов, шагов, урона и реплик. Автор Mafrazx. \
Русский перевод меню микшера пока не сделан.", "mx", "", &[]),
];

/// вшитые моды с GameBanana: ключ из SEEDS, страница, имя файла, общее название на плитке
pub const BUNDLED: &[(&str, &str, &str, &str)] = &[
    ("better_builds", "Mod/725437", "build_gem.zip", "Better Builds"),
    ("deadlock_plus_patch", "Mod/746953", "deadlock_plus_mhc_patch.zip", "Deadlock PLUS"),
    ("deadlock_plus", "Mod/746953", "deadlock_plus_103a.zip", "Deadlock PLUS"),
    ("show_rank", "Mod/681028", "showrank_barebones_v102.7z", "Show Rank"),
];

/// настройки графики: ключ video.txt, подпись, варианты, вес для условной нагрузки
pub const GFX: &[(&str, &str, &[(&str, &str)], f64)] = &[
    ("r_citadel_shadow_quality", "Тени", &[("0", "Минимум"), ("1", "Низкие"), ("2", "Средние"), ("3", "Высокие")], 8.0),
    ("r_citadel_ssao_quality", "Затенение углов (SSAO)", &[("0", "Выкл"), ("1", "Низкое"), ("2", "Среднее"), ("3", "Высокое")], 6.0),
    ("r_citadel_fog_quality", "Туман и объёмный свет", &[("0", "Выкл"), ("1", "Средний"), ("2", "Высокий")], 4.0),
    ("shaderquality", "Качество шейдеров", &[("0", "Низкое"), ("1", "Высокое")], 6.0),
    ("r_texture_stream_mip_bias", "Детализация текстур", &[("2", "Низкая"), ("1", "Средняя"), ("0", "Высокая")], 3.0),
    ("r_citadel_antialiasing", "Сглаживание", &[("0", "Нет"), ("1", "FXAA"), ("2", "CMAA")], 5.0),
    ("r_effects_bloom", "Свечение (bloom)", &[("false", "Выкл"), ("true", "Вкл")], 3.0),
    ("r_post_bloom", "Свечение после обработки", &[("false", "Выкл"), ("true", "Вкл")], 3.0),
    ("r_depth_of_field", "Размытие фона", &[("false", "Выкл"), ("true", "Вкл")], 4.0),
    ("r_arealights", "Площадные источники света", &[("false", "Выкл"), ("true", "Вкл")], 5.0),
    ("r_particle_depth_feathering", "Мягкие частицы", &[("false", "Выкл"), ("true", "Вкл")], 2.0),
    ("r_citadel_motion_blur", "Размытие движения", &[("0", "Выкл"), ("1", "Вкл")], 3.0),
];
/// Масштабирование: в пресеты и нагрузку не входит, пишется только то, что выбрано. Порядок значений взят из порядка пунктов меню игры.
pub const UPSCALE: &[(&str, &str, &[(&str, &str)])] = &[
    ("r_citadel_upscaling", "Технология масштабирования", &[("0", "Растяжение"), ("1", "FSR"), ("2", "FSR2"), ("3", "FSR3"), ("4", "DLSS")]),
    ("r_citadel_dlss_settings_mode", "Режим DLSS", &[("0", "Авто"), ("1", "1.5x"), ("2", "1.7x"), ("3", "2x"), ("4", "1x (DLAA)")]),
];

/// Значение из текста video.txt: и "setting.ключ", и верхнеуровневые вроде VendorID.
pub fn video_get(text: &str, key: &str) -> Option<String> {
    let re = Regex::new(&format!(r#""(?:setting\.)?{}"\s+"([^"]*)""#, regex::escape(key))).ok()?;
    re.captures(text).map(|c| c[1].to_string())
}

const TEX_CVARS: &[&str] = &["r_texture_budget_threshold", "r_texture_budget_update_period", "r_texturefilteringquality",
    "r_character_decal_resolution", "r_character_decal_monitor_render_res"];
pub const PRESETS: &[(&str, &[(&str, &str)])] = &[
    ("Минимум", &[]),
    ("Минимум, но не плоско", &[("r_citadel_shadow_quality", "1"), ("r_citadel_ssao_quality", "1"), ("shaderquality", "1"), ("r_texture_stream_mip_bias", "1")]),
    ("Средний", &[("r_citadel_shadow_quality", "2"), ("r_citadel_ssao_quality", "2"), ("r_citadel_fog_quality", "1"),
        ("shaderquality", "1"), ("r_texture_stream_mip_bias", "1"), ("r_citadel_antialiasing", "1")]),
    ("Красивый", &[("r_citadel_shadow_quality", "3"), ("r_citadel_ssao_quality", "3"), ("r_citadel_fog_quality", "2"),
        ("shaderquality", "1"), ("r_texture_stream_mip_bias", "0"), ("r_citadel_antialiasing", "2"),
        ("r_effects_bloom", "true"), ("r_post_bloom", "true"), ("r_arealights", "true"), ("r_particle_depth_feathering", "true")]),
];

// ---- доступ к выбору ----
pub fn b(s: &Sel, k: &str) -> bool {
    s.get(k).and_then(Value::as_bool).unwrap_or(false)
}
pub fn bd(s: &Sel, k: &str, d: bool) -> bool {
    s.get(k).and_then(Value::as_bool).unwrap_or(d)
}
pub fn st<'a>(s: &'a Sel, k: &str) -> &'a str {
    s.get(k).and_then(Value::as_str).unwrap_or("")
}
pub fn f(s: &Sel, k: &str) -> f64 {
    s.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}
pub fn vs<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
pub fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[])
}

pub fn fcrc(path: &str) -> R<u32> {
    let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = crc32fast::Hasher::new();
    let mut buf = vec![0u8; 1 << 22];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize())
}

/// '+7.9%' -> 0.079; '—', пусто и мусор -> 0.
pub fn pct(s: Option<&str>) -> f64 {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"([+\-\x{2212}]?)\s*(\d+(?:\.\d+)?)\s*%").unwrap());
    let Some(c) = re.captures(s.unwrap_or("")) else { return 0.0 };
    let v: f64 = c[2].parse::<f64>().unwrap_or(0.0) / 100.0;
    if &c[1] == "-" || &c[1] == "\u{2212}" { -v } else { v }
}
fn pv(v: &Value, k: &str) -> f64 {
    pct(v.get(k).and_then(Value::as_str))
}

pub fn lowest_video() -> Vec<(String, String)> {
    let t = fs::read_to_string(format!("{}/video_lowest.txt", lib())).unwrap_or_default();
    Regex::new(r#""setting\.([^"]+)"\s+"([^"]*)""#).unwrap().captures_iter(&t).map(|c| (c[1].to_string(), c[2].to_string())).collect()
}

pub fn preset_values(name: &str) -> BTreeMap<String, String> {
    let mut base: BTreeMap<String, String> = lowest_video().into_iter().filter(|(k, _)| GFX.iter().any(|g| g.0 == k)).collect();
    if let Some((_, p)) = PRESETS.iter().find(|p| p.0 == name) {
        for (k, v) in p.iter() {
            base.insert(k.to_string(), v.to_string());
        }
    }
    base
}

/// Дальность прорисовки из выбора: 7000 по умолчанию, вручную 2000–20000.
pub fn view_dist(sel: &Sel) -> i64 {
    sel.get("view.dist").and_then(Value::as_f64).map_or(7000, |v| (v as i64).clamp(2000, 20000))
}

/// Всё выключено: для «Сбросить». Флаги «оставить как в игре» включены, выборы стоят на варианте игры.
pub fn off_sel() -> Sel {
    let mut s = default_sel();
    for v in s.values_mut() {
        if v.is_boolean() {
            *v = false.into();
        }
    }
    for k in ["fov.auto", "keep.rugs", "keep.tex", "vin.zoom.std"] {
        s.insert(k.into(), true.into());
    }
    for (k, v) in [("hud", "off"), ("hud.mode", "off"), ("vin", "off"), ("hpbar", "std")] {
        s.insert(k.into(), v.into());
    }
    s
}

pub fn default_sel() -> Sel {
    let mut s: Sel = serde_json::from_value(json!({"hud": "hidden", "hud.mode": "min", "fov": 2.40, "fov.auto": false, "particles": "reduced", "theme": true,
        "hpbar": "rect", "vin": "burden", "vin.skin": "makiatto", "vin.fire": "izanagi", "vin.reload": true, "vin.ult": true, "vin.aim": true, "vin.scope": "cross",
        "vin.zoom": 1.35, "vin.zoom.std": false, "mod.haze": false, "mod.haze.voice": false, "mod.venator": false, "mod.violet": false, "snow.off": false, "snow.ground": false, "fog.off": true,
        "voice": true, "voice.lead": 20, "gfx.scale": 100, "gfx.preset": "Минимум, но не плоско", "phys.props": true, "keep.rugs": true, "keep.tex": true, "view.dist": 7000, "dmg.size": 100, "dmg.still": false,
        "mm.bar": "std", "theme.abil": PINK_HEX, "theme.stam": PINK_HEX, "theme.ammo": PINK_HEX, "theme.points": PINK_HEX})).unwrap();
    for o in ["soundcap", "brighterlighting", "ragdolls", "ticklines"] {
        s.insert(format!("opt.{o}"), true.into());
    }
    for (id, ..) in catalog::FPS_GROUPS {
        s.insert(format!("fps.{id}"), false.into());
    }
    s.insert("opt.lowdetailmap".into(), false.into()); // заменяет материалы лёгкими: объекты теряют детали
    let (on, bar, _) = catalog::hud_mode("min").unwrap();
    for (k, ..) in catalog::HUD_FEATS {
        s.insert(format!("hud.{k}"), on.contains(k).into());
    }
    s.insert("hud.barstyle".into(), bar.into());
    for g in catalog::ENG_GROUPS {
        s.insert(format!("eng.{}", g.0), true.into());
    }
    for g in catalog::PGROUPS {
        s.insert(format!("part.{}", g.0), true.into());
    }
    for h in catalog::HEROES {
        s.insert(format!("cloth.{}", h.0), true.into());
    }
    for (t, ..) in VOICE {
        s.insert(format!("voice.{t}"), true.into());
    }
    for (k, v) in preset_values("Минимум, но не плоско") {
        s.insert(format!("gfx.{k}"), v.into());
    }
    derive(&mut s);
    s
}

/// Пункты, где второй идёт поверх первого: включённый только что выключает другой. Возвращает, что выключено.
pub fn exclude(sel: &mut Sel, key: &str) -> Option<&'static str> {
    let other = match key {
        "opt.brighterlighting" => "fps.light",
        "fps.light" => "opt.brighterlighting",
        _ => return None,
    };
    if !b(sel, key) || !b(sel, other) {
        return None;
    }
    sel.insert(other.into(), false.into());
    Some(other)
}

/// Признаки, которые считаются из подробных выборов.
/// До 1.5.6 звук прицеливания шёл вместе с ультой: в старых записях берём его оттуда.
pub fn split_aim(s: &mut Sel) {
    if let (Some(u), None) = (s.get("vin.ult").cloned(), s.get("vin.aim")) {
        s.insert("vin.aim".into(), u);
    }
}

#[test]
fn old_choice_keeps_aim_sound() {
    for ult in [true, false] {
        let mut s: Sel = serde_json::from_value(json!({"vin.ult": ult})).unwrap();
        split_aim(&mut s);
        assert_eq!(s["vin.aim"], ult);
        s.insert("vin.aim".into(), (!ult).into());
        split_aim(&mut s);
        assert_eq!(s["vin.aim"], !ult);
    }
}

pub fn derive(s: &mut Sel) {
    let p = catalog::PGROUPS.iter().any(|g| b(s, &format!("part.{}", g.0)));
    let c = catalog::HEROES.iter().any(|h| b(s, &format!("cloth.{}", h.0)));
    let hp = st(s, "hpbar").to_string();
    s.insert("opt.particles".into(), p.into());
    s.insert("opt.cloth".into(), c.into());
    s.insert("opt.hpbars".into(), (hp == "jc").into());
    s.insert("hpbar_rect".into(), (hp == "rect").into());
}

// ---- gameinfo.gi ----
/// value None: строка закомментирована (параметр выключен), иначе включена со значением.
pub fn set_cvar(text: &str, name: &str, value: Option<&str>) -> String {
    let re = Regex::new(&format!(r#"(?m)^([ \t]*)(//[ \t]*)?"{}"[ \t]+"([^"]*)"(.*)$"#, regex::escape(name))).unwrap();
    let m = re.captures(text);
    match (value, m) {
        (None, None) => text.to_string(),
        (None, Some(c)) => {
            if c.get(2).is_some() {
                return text.to_string();
            }
            let all = c.get(0).unwrap();
            format!("{}{}// \"{name}\" \"{}\"{}{}", &text[..all.start()], &c[1], &c[3], &c[4], &text[all.end()..])
        }
        (Some(v), Some(c)) => {
            let all = c.get(0).unwrap();
            format!("{}{}\"{name}\" \"{v}\"{}{}", &text[..all.start()], &c[1], &c[4], &text[all.end()..])
        }
        (Some(v), None) => {
            let Some(at) = text.find(MARK) else { return text.to_string() };
            let eol = text[at..].find('\n').map(|i| at + i + 1).unwrap_or(text.len());
            format!("{}\t\t\"{name}\" \"{v}\"\n{}", &text[..eol], &text[eol..])
        }
    }
}

/// Новый gameinfo.gi от игры (без метки): дописываем путь addons и блок параметров из шаблона.
/// Шаблон целиком не берём: он от старой версии игры и затёр бы то, что принесло обновление.
fn rebase_gameinfo(stock: &str, template: &str) -> R<String> {
    let bad = || "gameinfo.gi: игра сменила формат файла, не трогаю его".to_string();
    let from = template.find(MARK).and_then(|i| template[..i].rfind('\n')).ok_or_else(bad)? + 1;
    let to = from + template[from..].find("\n\t\t\"rate\"").ok_or_else(bad)? + 1;
    let mut text = stock.to_string();
    let at = Regex::new(r"(?m)^[ \t]*ConVars[ \t]*\n[ \t]*\{[^\n]*\n").unwrap().find(&text).ok_or_else(bad)?.end();
    text.insert_str(at, &template[from..to]);
    if !Regex::new(r"(?m)^[ \t]*Game[ \t]+citadel/addons[ \t]*$").unwrap().is_match(&text) {
        let at = Regex::new(r"(?m)^[ \t]*Game[ \t]+citadel[ \t]*$").unwrap().find(&text).ok_or_else(bad)?.start();
        text.insert_str(at, "\t\t\tMod\t\t\t\tcitadel\n\t\t\tWrite\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcitadel/addons\n");
    }
    Ok(text)
}

/// Чистый gameinfo.gi от игры: без нашей метки, папки модов и чужих параметров.
fn stock_gi(t: &str) -> bool {
    t.contains("ConVars") && !t.contains(MARK) && !t.contains("citadel/addons") && alien_vars(t) <= 14
}

/// Сколько параметров файла отличается от чистого gameinfo.gi, вшитого в приложение.
/// shortcut: до 14 отличий считаем обновлением игры, а не чужим конфигом.
fn alien_vars(t: &str) -> usize {
    let own = quoted_map(&fs::read_to_string(format!("{}/gameinfo_stock.gi", lib())).unwrap_or_default());
    quoted_map(t).iter().filter(|(k, v)| own.get(*k) != Some(*v)).count()
}

/// Туман выключен в паке CompLock, но строки лежат вне ConVars: перенос блока их не захватывает.
fn fog(text: &str, off: bool) -> String {
    Regex::new(r"(?m)^([ \t]*(?:NonTexturedGradientFog|CubemapFog|VolumetricFog)[ \t]+)[01]\b").unwrap().replace_all(text, if off { "${1}0" } else { "${1}1" }).into_owned()
}

fn by_id<'a>(list: &'a [Value], id: &str) -> Option<&'a Value> {
    list.iter().find(|x| vs(x, "id") == id)
}

/// Все параметры gameinfo.gi, которые зависят от выбора: имя -> значение или None.
pub fn gameinfo_cvars(pack: &Value, sel: &Sel, custom: &[Value]) -> Vec<(String, Option<String>)> {
    let mut cv: Vec<(String, Option<String>)> = Vec::new();
    let set = |cv: &mut Vec<(String, Option<String>)>, k: &str, v: Option<String>| match cv.iter_mut().find(|x| x.0 == k) {
        Some(x) => x.1 = v,
        None => cv.push((k.to_string(), v)),
    };
    let base = arr(pack, "base");
    let gi = by_id(base, "gameinfo").cloned().unwrap_or(Value::Null);
    if let Some(m) = gi.get("gameinfo").and_then(Value::as_object) {
        for (k, v) in m {
            set(&mut cv, k, v.as_str().map(String::from));
        }
    }
    let hud = st(sel, "hud");
    if let Some(h) = by_id(base, "hud") {
        for c in arr(h, "choice") {
            let on = hud == vs(c, "id");
            if let Some(m) = c.get("gameinfo").and_then(Value::as_object) {
                for (k, v) in m {
                    set(&mut cv, k, if on { v.as_str().map(String::from) } else { None });
                }
            }
            if let Some(m) = c.get("gameinfo_off").and_then(Value::as_object) {
                for k in m.keys() {
                    if on {
                        set(&mut cv, k, None);
                    }
                }
            }
        }
    }
    if hud == "off" {
        for x in cv.iter_mut() {
            if x.0.starts_with("citadel_damage_text") {
                x.1 = None;
            }
        }
    }
    for o in arr(pack, "option") {
        let on = b(sel, &format!("opt.{}", vs(o, "id")));
        if let Some(m) = o.get("gameinfo").and_then(Value::as_object) {
            for (k, v) in m {
                set(&mut cv, k, if on { v.as_str().map(String::from) } else { None });
            }
        }
    }
    if let Some(c) = gi.get("fov").and_then(|f| f.get("cvar")).and_then(Value::as_str) {
        set(&mut cv, c, if b(sel, "fov.auto") { None } else { Some(format!("{:.2}", f(sel, "fov"))) });
    }
    set(&mut cv, "props_break_max_pieces_perframe", if bd(sel, "phys.props", true) { Some("0".into()) } else { None });
    for (gid, vals) in catalog::eng_groups(&lib()) {
        let on = bd(sel, &format!("eng.{gid}"), true);
        for (k, v) in vals {
            set(&mut cv, k, if on { Some(v.clone()) } else { None });
        }
    }
    // моды после групп движка: включённый мод сильнее общей настройки (Hit Flash и свечение крипов)
    let on: Vec<&Value> = custom.iter().filter(|e| mods::enabled(e)).collect();
    for e in custom {
        if let Some(m) = e.get("cvars").and_then(Value::as_object) {
            for k in m.keys() {
                let v = on.iter().find_map(|x| x.get("cvars").and_then(|c| c.get(k)).and_then(Value::as_str)).map(String::from);
                if v.is_some() || !cv.iter().any(|x| x.0 == *k) {
                    set(&mut cv, k, v);
                }
            }
        }
    }
    if bd(sel, "eng.view", true) {
        let d = view_dist(sel).to_string();
        for k in ["r_farz", "r_mapextents", "citadel_camera_see_distance_max"] {
            set(&mut cv, k, Some(d.clone()));
        }
    }
    if bd(sel, "keep.tex", true) {
        for k in TEX_CVARS {
            set(&mut cv, k, None);
        }
    }
    // свои наборы последними: то, чем уже управляют паки и галочки выше, не перебивают
    for (gid, vals) in catalog::fps_groups() {
        let on = b(sel, &format!("fps.{gid}"));
        for (k, v) in vals {
            if !cv.iter().any(|x| x.0 == k) {
                cv.push((k, on.then_some(v)));
            }
        }
    }
    cv
}

// ---- video.txt ----
pub fn set_video(text: &str, key: &str, value: &str) -> String {
    let re = Regex::new(&format!(r#"("setting\.{}"\s+")([^"]*)(")"#, regex::escape(key))).unwrap();
    if let Some(c) = re.captures(text) {
        let m = c.get(0).unwrap();
        return format!("{}{}{}{}{}", &text[..m.start()], &c[1], value, &c[3], &text[m.end()..]);
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let i = text.rfind('}').unwrap_or(text.len());
    format!("{}\t\"setting.{key}\"\t\t\"{value}\"{nl}{}", &text[..i], &text[i..])
}

#[test]
fn video_keys() {
    let t = "{\n\t\"VendorID\"\t\t\"4318\"\n\t\"setting.r_citadel_upscaling\"\t\t\"4\"\n}";
    assert_eq!(video_get(t, "VendorID").as_deref(), Some("4318"));
    assert_eq!(video_get(t, "r_citadel_upscaling").as_deref(), Some("4"));
    assert_eq!(video_get(t, "r_dlss_preset"), None);
}

pub fn gfx_load(sel: &Sel) -> f64 {
    let (mut tot, mut mx) = (0.0, 0.0);
    for (key, _, ch, w) in GFX {
        let mut vals: Vec<&str> = ch.iter().map(|c| c.0).collect();
        let v = sel.get(&format!("gfx.{key}")).and_then(Value::as_str).unwrap_or(vals[0]);
        if *key == "r_texture_stream_mip_bias" {
            vals.reverse();
        }
        if let Some(i) = vals.iter().position(|x| *x == v) {
            tot += w * i as f64 / (vals.len() as f64 - 1.0).max(1.0);
        }
        mx += w;
    }
    100.0 * tot / mx
}

/// Оценка прироста FPS (среднее, 1% low) по данным сайта.
pub fn estimate(pack: &Value, sel: &Sel) -> (f64, f64) {
    let (mut avg, mut low) = (1.0, 1.0);
    let mut add = |v: &Value, est: bool| {
        let (mut a, mut l) = (pv(v, "avg"), pv(v, "low"));
        if a == 0.0 && est && v.get("est_avg").is_some() {
            a = pv(v, "est_avg");
            l = pv(v, "est_low");
        }
        avg *= 1.0 + a;
        low *= 1.0 + l;
    };
    for bse in arr(pack, "base") {
        if vs(bse, "id") == "gameinfo" {
            add(bse, false);
        } else if vs(bse, "id") == "hud" && st(sel, "hud") != "off" {
            add(bse, false);
            if let Some(c) = by_id(arr(bse, "choice"), st(sel, "hud")) {
                add(c, false);
            }
        }
    }
    for o in arr(pack, "option") {
        if !b(sel, &format!("opt.{}", vs(o, "id"))) {
            continue;
        }
        if !arr(o, "choice").is_empty() {
            if let Some(c) = by_id(arr(o, "choice"), st(sel, "particles")) {
                add(c, false);
            }
        } else {
            add(o, true);
        }
    }
    let sc = pack.get("est_scale");
    let sa = sc.and_then(|s| s.get("avg")).and_then(Value::as_f64).unwrap_or(1.0);
    let sl = sc.and_then(|s| s.get("low")).and_then(Value::as_f64).unwrap_or(1.0);
    (avg * sa - 1.0, low * sl - 1.0)
}

fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x08000000)
}

pub fn game_running() -> bool {
    // Never apply files if Windows could not confirm that the game is closed.
    !matches!(win::game_pid(), Ok(None))
}

fn reg(key: &str, val: &str) -> Option<String> {
    let o = hidden(std::process::Command::new("reg").args(["query", key, "/v", val])).output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    t.lines().find(|l| l.contains("REG_SZ")).and_then(|l| l.split("REG_SZ").nth(1)).map(|s| s.trim().to_string())
}

pub fn find_game() -> (Option<String>, Option<String>) {
    let mut cands: Vec<String> = Vec::new();
    cands.extend(reg(r"HKCU\Software\Valve\Steam", "SteamPath"));
    cands.extend(reg(r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"));
    cands.extend([r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"].map(String::from));
    // запись удаления Steam-игры (Deadlock = 1422450) знает точную папку, даже если Steam где-то ещё
    if let Some(loc) = reg(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Steam App 1422450", "InstallLocation") {
        let loc = loc.replace('\\', "/");
        if Path::new(&format!("{loc}/game/citadel/gameinfo.gi")).is_file() {
            let lib = loc.rsplitn(4, '/').nth(3).map(String::from);
            return (Some(loc), lib);
        }
    }
    // обычные места библиотек Steam на всех дисках
    for d in b'C'..=b'Z' {
        let d = d as char;
        for sub in ["Steam", "SteamLibrary", "Games/Steam", "Games/SteamLibrary", "Program Files (x86)/Steam", "Program Files/Steam"] {
            let p = format!("{d}:/{sub}");
            if Path::new(&format!("{p}/steamapps")).is_dir() {
                cands.push(p);
            }
        }
    }
    let re = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
    let mut libs: Vec<String> = Vec::new();
    for s in cands {
        let s = s.replace('\\', "/");
        libs.push(s.clone());
        if let Ok(t) = fs::read(format!("{s}/steamapps/libraryfolders.vdf")) {
            for c in re.captures_iter(&String::from_utf8_lossy(&t)) {
                libs.push(c[1].replace("\\\\", "/").replace('\\', "/"));
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    for l in libs {
        if !seen.insert(l.to_lowercase()) {
            continue;
        }
        let g = format!("{l}/steamapps/common/Deadlock");
        if Path::new(&format!("{g}/game/citadel/gameinfo.gi")).is_file() {
            return (Some(g), Some(l));
        }
    }
    (None, None)
}

/// "v0.1.2" / "0.1" -> [0, 1, 2] / [0, 1, 0]
fn ver(s: &str) -> Vec<u64> {
    let mut v: Vec<u64> = s.trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect();
    v.resize(3, 0);
    v
}

#[test]
fn ver_cmp() {
    assert!(ver("v0.1.1") > ver("0.1.0"));
    assert!(ver("v0.1") == ver("0.1.0"));
    assert!(ver("v0.2") > ver("0.1.9"));
}

/// Последний релиз на GitHub, если он новее этой версии: (версия, ссылка на VASU+.exe, размер). Ошибки сети молча пропускаются.
pub fn newer_release() -> Option<(String, String, u64)> {
    let j: Value = serde_json::from_reader(http_get("https://api.github.com/repos/emvasu377/vasuplus/releases/latest", 10).ok()?.into_reader()).ok()?;
    let tag = j.get("tag_name")?.as_str()?;
    if ver(tag) <= ver(env!("CARGO_PKG_VERSION")) {
        return None;
    }
    let a = j.get("assets")?.as_array()?.iter().find(|a| a.get("name").and_then(Value::as_str) == Some("VASU+.exe"))?;
    Some((tag.trim_start_matches('v').to_string(), a.get("browser_download_url")?.as_str()?.to_string(), a.get("size")?.as_u64()?))
}

/// Качает новый exe рядом с собой, подменяет им себя и запускает его.
pub fn self_update(url: &str, size: u64, prog: &mut dyn FnMut(u64, u64)) -> R<()> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_extension("new");
    let r = (|| {
        let mut body = http_get(url, 3600)?.into_reader();
        let mut out = fs::File::create(&new).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0u64;
        loop {
            let n = std::io::Read::read(&mut body, &mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            std::io::Write::write_all(&mut out, &buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            prog(done, size);
        }
        drop(out);
        swap_exe(&exe, &new, size)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&new);
    }
    r?;
    std::process::Command::new(&exe).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Работающий exe Windows даёт переименовать, но не удалить: старый уходит в .old и стирается при следующем запуске.
fn swap_exe(exe: &Path, new: &Path, size: u64) -> R<()> {
    let mut head = [0u8; 2];
    let ok = fs::metadata(new).map(|m| m.len() == size).unwrap_or(false)
        && fs::File::open(new).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_ok()
        && &head == b"MZ";
    if !ok {
        return Err("файл обновления скачался не полностью".to_string());
    }
    let old = exe.with_extension("old");
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old).map_err(|e| e.to_string())?;
    fs::rename(new, exe).map_err(|e| {
        let _ = fs::rename(&old, exe);
        e.to_string()
    })
}

#[test]
fn exe_swap() {
    let d = std::env::temp_dir().join(format!("vasu-swap-{}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    let (exe, new) = (d.join("a.exe"), d.join("a.new"));
    fs::write(&exe, "MZold").unwrap();
    fs::write(&new, "MZne").unwrap();
    assert!(swap_exe(&exe, &new, 5).is_err());
    assert_eq!(fs::read_to_string(&exe).unwrap(), "MZold");
    swap_exe(&exe, &new, 4).unwrap();
    assert_eq!(fs::read_to_string(&exe).unwrap(), "MZne");
    fs::remove_dir_all(&d).unwrap();
}

fn http_get(url: &str, timeout: u64) -> R<ureq::Body> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(timeout))).build().into();
    agent.get(url).header("User-Agent", "Mozilla/5.0").call().map(|r| r.into_body()).map_err(|e| e.to_string())
}

pub fn http_bytes(url: &str, timeout: u64, prog: &mut dyn FnMut(u64, u64)) -> R<Vec<u8>> {
    let body = http_get(url, timeout)?;
    let total = body.content_length().unwrap_or(0);
    let mut rd = body.into_reader();
    let (mut out, mut buf) = (Vec::new(), vec![0u8; 1 << 17]);
    loop {
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        prog(out.len() as u64, total);
    }
    Ok(out)
}

pub type Log<'a> = &'a dyn Fn(String);
pub type Prog<'a> = &'a dyn Fn(&str, f64);
pub type Ask<'a> = &'a dyn Fn(&str) -> bool;
type Build<'a> = Box<dyn Fn(&str) -> R<()> + 'a>;

#[derive(Clone)]
pub struct Engine {
    pub state: Value,
    pub pack: Value,
    pub game: Option<String>,
    pub steam: Option<String>,
    pub citadel: String,
    pub addons: String,
    pub gi: String,
    pub store_dir: String,
}

impl Engine {
    pub fn new() -> Engine {
        let data = data();
        let _ = fs::create_dir_all(&data);
        let state = fs::read_to_string(format!("{data}/mylock.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object).unwrap_or(json!({}));
        let mut e = Engine { state, pack: Value::Null, game: None, steam: None, citadel: String::new(), addons: String::new(), gi: String::new(), store_dir: data.clone() };
        let (mut g, mut steam) = (e.state.get("game").and_then(Value::as_str).map(String::from), e.state.get("steam").and_then(Value::as_str).map(String::from));
        if !g.as_deref().is_some_and(|g| Path::new(g).is_dir()) {
            (g, steam) = find_game();
        }
        e.set_game(g, steam);
        e.load_pack();
        e.seed_mods();
        e
    }

    pub fn store(&self) -> &'static mods::Store {
        // одно хранилище на процесс: кэш списков файлов модов общий для окна и потока установки
        static S: std::sync::OnceLock<mods::Store> = std::sync::OnceLock::new();
        S.get_or_init(|| mods::Store::new(&self.store_dir))
    }

    pub fn items(&self) -> &[Value] {
        self.state.get("custom").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[])
    }

    pub fn items_mut(&mut self) -> &mut Vec<Value> {
        let o = self.state.as_object_mut().unwrap();
        if !o.get("custom").is_some_and(Value::is_array) {
            o.insert("custom".into(), json!([]));
        }
        o.get_mut("custom").unwrap().as_array_mut().unwrap()
    }

    pub fn owned(&self) -> Map<String, Value> {
        self.state.get("owned").and_then(Value::as_object).cloned().unwrap_or_default()
    }

    pub fn autofix(&self) -> bool {
        self.state.get("autofix").and_then(Value::as_bool).unwrap_or(true)
    }

    /// Встроенные моды появляются в «Установленных» один раз, выключенными.
    pub fn seed_mods(&mut self) {
        if self.game.is_none() {
            return;
        }
        let lib = lib();
        let imgs = |pre: &str| -> Vec<Value> {
            let mut v: Vec<String> = fs::read_dir(format!("{lib}/modimg")).map(|rd| rd.flatten().filter_map(|d| d.file_name().into_string().ok()).filter(|f| f.starts_with(&format!("{pre}_"))).collect()).unwrap_or_default();
            v.sort();
            v.into_iter().map(Value::from).collect()
        };
        let mut seeded: Vec<String> = self.state.get("seeded").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        let (addons, owned) = (self.addons.clone(), self.owned());
        // три «Better Glow» слились в один VASU+ Glow: жёлтый переименовываем, остальные убираем
        let old: Vec<(String, String, bool)> = self.items().iter().filter(|e| mods::s(e, "name").starts_with("Better Glow:"))
            .map(|e| (mods::s(e, "id").to_string(), mods::s(e, "name").to_string(), mods::enabled(e))).collect();
        let on = old.iter().any(|x| x.2);
        for (id, name, _) in &old {
            if name == "Better Glow: жёлтый" {
                let note = SEEDS.iter().find(|s| s.0 == "vasu_glow").map(|s| s.3).unwrap_or_default();
                if let Some(e) = self.items_mut().iter_mut().find(|e| mods::s(e, "id") == id) {
                    e["name"] = "VASU+ Glow".into();
                    e["note"] = note.into();
                    e["enabled"] = on.into();
                    e.as_object_mut().map(|o| o.remove("group"));
                    seeded.push("vasu_glow".into());
                }
            } else {
                self.store().remove(self.items_mut(), id);
            }
        }
        // VASU+ Glow переименован: обводка ушла в EMVASU outlines, осталась только вспышка
        for e in self.items_mut().iter_mut().filter(|e| mods::s(e, "name") == "VASU+ Glow") {
            e["name"] = "VASU+ Hit Flash".into();
            e["note"] = SEEDS.iter().find(|s| s.0 == "vasu_glow").map(|s| s.3).unwrap_or_default().into();
            e["images"] = Value::Array(imgs("hit"));
            e["kind"] = "Вспышка".into();
        }
        // страницы GameBanana, моды с которых уже стоят: вшитую копию рядом не кладём
        let have: Vec<String> = self.items().iter().map(|e| mods::s(e, "gb").to_string()).collect();
        for (key, file, name, note, img, group, cvars) in SEEDS {
            let src = format!("{lib}/{file}");
            if seeded.iter().any(|s| s == key) || !Path::new(&src).is_file() {
                continue;
            }
            let bundled = BUNDLED.iter().find(|x| x.0 == *key);
            if bundled.is_some_and(|x| have.iter().any(|g| g == x.1)) {
                seeded.push(key.to_string());
                continue;
            }
            let store = self.store();
            let outline = *key == "emvasu_outlines";
            let enable = outline && self.items().iter().find(|e| mods::s(e, "name") == "VASU+ Hit Flash").map_or(true, mods::enabled);
            if let Ok(mut e) = store.add_vpk(self.items_mut(), &src, name, &addons, &owned, enable, note) {
                if outline {
                    e["kind"] = "Контуры".into();
                } else if *key == "vasu_glow" {
                    e["kind"] = "Вспышка".into();
                }
                if let Some((_, gb, gbfile, title)) = bundled {
                    e["gb"] = (*gb).into();
                    e["gbfile"] = (*gbfile).into();
                    e["title"] = (*title).into();
                }
                let id = mods::s(&e, "id").to_string();
                e["images"] = Value::Array(imgs(img));
                if !group.is_empty() {
                    e["group"] = (*group).into();
                }
                if !cvars.is_empty() {
                    e["cvars"] = Value::Object(cvars.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect());
                }
                if let Some(x) = self.items_mut().iter_mut().find(|x| mods::s(x, "id") == id) {
                    *x = e;
                }
                seeded.push(key.to_string());
            }
        }
        // встроенные паки с настройками обновляются вместе с приложением; stamp заставляет «Применить» переписать пак
        for (_, file, name, note, _, _, cvars) in SEEDS.iter().filter(|s| !s.6.is_empty()) {
            let src = format!("{lib}/{file}");
            if let Ok(data) = fs::read(&src) {
                let stamp = Value::from(crc32fast::hash(&data));
                let dir = self.store().dir.clone();
                for e in self.items_mut().iter_mut().filter(|e| mods::s(e, "name") == *name) {
                    if e["stamp"] != stamp && fs::write(format!("{dir}/{}", mods::s(e, "file")), &data).is_ok() {
                        e["stamp"] = stamp.clone();
                        // список файлов мода тоже меняется: без него «Применить» не положит новые файлы
                        if let Ok(names) = vpk::names(&src) {
                            let _ = fs::write(format!("{dir}/{}.idx", mods::s(e, "file")), serde_json::to_string(&names).unwrap());
                            e["counts"] = json!(mods::analyze(&names).0);
                        }
                        e["note"] = (*note).into();
                        e["cvars"] = Value::Object(cvars.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect());
                    }
                }
            }
        }
        for (_, _, name, _, img, ..) in SEEDS {
            let im = imgs(img);
            for e in self.items_mut().iter_mut() {
                if mods::s(e, "name") == *name && e.get("images").is_none() {
                    e["images"] = Value::Array(im.clone());
                }
            }
        }
        self.seed_akella(&mut seeded);
        self.state["seeded"] = json!(seeded);
        self.save();
    }

    /// AKella Vindicta: части, образцы звуков и подписи лежат рядом с модом в lib. Удалённая сама не возвращается.
    fn seed_akella(&mut self, seeded: &mut Vec<String>) {
        let src = format!("{}/vin_akella.vpk", lib());
        let Some(meta) = fs::read(format!("{}/vin_akella/mod.json", lib())).ok().and_then(|t| serde_json::from_slice::<Map<String, Value>>(&t).ok()) else { return };
        let (addons, owned, store) = (self.addons.clone(), self.owned(), self.store());
        if let Some(e) = self.items_mut().iter_mut().find(|e| mods::is_akella(e)) {
            if let Err(err) = store.refresh_akella(e, &src, &meta) {
                eprintln!("AKella: {err}");
            }
            for k in ["note", "kind", "samples", "captions"] {
                e[k] = meta[k].clone();
            }
        } else if seeded.iter().any(|s| s == "akella") || !Path::new(&src).is_file() {
            return;
        } else if store.add_vpk(self.items_mut(), &src, "AKella Vindicta", &addons, &owned, false, "").is_ok() {
            if let Some(e) = self.items_mut().last_mut().and_then(Value::as_object_mut) {
                e.extend(meta);
            }
        } else {
            return;
        }
        if !seeded.iter().any(|s| s == "akella") {
            seeded.push("akella".into());
        }
    }

    pub fn set_game(&mut self, g: Option<String>, steam: Option<String>) {
        self.game = g.map(|x| x.replace('\\', "/"));
        self.steam = steam.map(|x| x.replace('\\', "/"));
        if let Some(g) = &self.game {
            self.citadel = format!("{g}/game/citadel");
            self.addons = format!("{}/addons", self.citadel);
            self.gi = format!("{}/gameinfo.gi", self.citadel);
        }
    }

    pub fn save(&mut self) {
        self.state["game"] = json!(self.game.as_deref().map(|g| g.replace('/', "\\")));
        self.state["steam"] = json!(self.steam.as_deref().map(|g| g.replace('/', "\\")));
        let t = serde_json::to_string_pretty(&self.state).unwrap();
        let _ = fs::write(format!("{}/mylock.json", data()), t);
    }

    pub fn load_pack(&mut self) {
        let p = format!("{}/pack-data.json", data());
        let p = if Path::new(&p).is_file() { p } else { format!("{}/pack-data.json", lib()) };
        self.pack = fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({"base": [], "option": [], "files": {}, "group": []}));
    }

    pub fn refresh_pack(&mut self) -> R<()> {
        let html = String::from_utf8_lossy(&http_bytes(SITE, 30, &mut |_, _| {})?).into_owned();
        let re = Regex::new(r#"(?s)<script id="pack-data" type="application/json">(.*?)</script>"#).unwrap();
        let m = re.captures(&html).ok_or("на главной странице сайта нет данных паков")?;
        let d: Value = serde_json::from_str(&m[1]).map_err(|e| e.to_string())?;
        if d.get("option").is_none() || d.get("files").is_none() {
            return Err("данные паков в непонятной форме".into());
        }
        fs::write(format!("{}/pack-data.json", data()), &m[1]).map_err(|e| e.to_string())?;
        self.load_pack();
        Ok(())
    }

    fn file(&self, name: &str) -> &Value {
        &self.pack["files"][name]
    }
    fn part0(&self, name: &str) -> &Value {
        &self.file(name)["parts"][0]
    }
    fn num(&self, name: &str) -> i64 {
        self.file(name)["num"].as_i64().unwrap_or(0)
    }

    /// Скачивание пака в кэш (сырой deflate, проверка размера и CRC).
    pub fn get_pack_vpk(&self, name: &str, prog: Option<Prog>) -> R<String> {
        let part = self.part0(name);
        let size = part["size"].as_u64().unwrap_or(0);
        let crc = part["crc"].as_u64().unwrap_or(0) as u32;
        let cache = format!("{}/cache", data());
        fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        let out = format!("{cache}/{name}");
        if fs::metadata(&out).map(|m| m.len()).ok() == Some(size) && fcrc(&out)? == crc {
            return Ok(out);
        }
        let urls: Vec<String> = match &part["url"] {
            Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
            Value::String(s) => vec![s.clone()],
            _ => vec![],
        };
        let csize = part["csize"].as_u64().unwrap_or(1).max(1);
        let mut raw = Vec::new();
        for u in urls {
            let before = raw.len() as u64;
            let mut step = |n, _| {
                if let Some(p) = prog {
                    p(&format!("скачивание {name}"), (before + n) as f64 / csize as f64);
                }
            };
            // сначала копия на GitHub: сайт у части провайдеров не падает сразу, а виснет на все 600 секунд
            let chunk = http_bytes(&mirror(&u), 600, &mut step).or_else(|_| http_bytes(&format!("{SITE}{u}"), 600, &mut step))?;
            raw.extend(chunk);
        }
        let mut d = flate2::read::DeflateDecoder::new(&raw[..]);
        let mut data = Vec::new();
        d.read_to_end(&mut data).map_err(|e| format!("{name}: {e}"))?;
        if data.len() as u64 != size || crc32fast::hash(&data) != crc {
            return Err(format!("{name}: скачанный файл не сошёлся по размеру или CRC"));
        }
        fs::write(&out, data).map_err(|e| e.to_string())?;
        Ok(out)
    }

    fn libsig(&self, names: &[&str]) -> String {
        let lib = lib();
        names.iter().map(|n| {
            let m = fs::metadata(format!("{lib}/{n}")).ok();
            let mt = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            format!("{n}:{}:{mt}", m.map(|m| m.len()).unwrap_or(0))
        }).collect::<Vec<_>>().join(";")
    }

    pub fn hud_want(sel: &Sel) -> Vec<(String, bool)> {
        let mut w: Vec<(String, bool)> = catalog::HUD_FEATS.iter().map(|(k, hk, _, _, d)| (hk.to_string(), bd(sel, &format!("hud.{k}"), *d))).collect();
        let stl = st(sel, "hud.barstyle");
        w.push(("barsCL".into(), stl == "cl"));
        w.push(("barsMin".into(), stl == "min" || stl.is_empty()));
        w
    }

    /// slot -> (ключ содержимого, построение в файл, подпись).
    pub fn plan<'a>(&'a self, sel: &'a Sel, prog: Prog<'a>) -> BTreeMap<i64, (String, Build<'a>, String)> {
        let mut items: BTreeMap<i64, (String, Build<'a>, String)> = BTreeMap::new();
        let lib = lib();
        // Lower numbered paks win in Source 2. Reserve only paths that are
        // actually enabled and survive the custom mod conflict filter.
        let mut akella = std::collections::BTreeSet::new();
        if let Some(e) = self.items().iter().find(|e| mods::is_akella(e) && mods::enabled(e)) {
            let dropped = self.store().dropped(self.items(), e, self.autofix());
            akella = self.store().kept(e).difference(&dropped).cloned().collect();
        }
        let akella_skin = akella.contains("models/heroes_staging/hornet_v3/hornet.vmdl_c");
        let akella_scope = akella.contains(crate::akella::SCOPE_FILES[2]);
        let akella_key = |prefix: &str| -> String {
            let paths: Vec<_> = akella.iter().filter(|k| k.starts_with(prefix)).cloned().collect();
            if paths.is_empty() { String::new() } else { format!("|akella-{:x}", crc32fast::hash(paths.join("\n").as_bytes())) }
        };
        let cl = b(sel,"customlock");
        let imports = cl.then(|| std::sync::Arc::new(self.items().iter()
            .filter(|e| !customlock::standalone(self.store(),e)).cloned().collect::<Vec<_>>()));
        let its = imports.as_ref().map(|v| v.as_slice()).unwrap_or_else(|| self.items());
        let hudfile = match st(sel, "hud") { "cumulative" | "hidden" | "vanilla" => Some("hud.vpk"), _ => None };
        let theme = b(sel, "theme");
        let voice = b(sel, "voice") && (cl || hudfile.is_some());
        let trig: Vec<(i64, bool)> = VOICE.iter().map(|(t, ..)| (*t, bd(sel, &format!("voice.{t}"), true))).collect();
        let mmclean = b(sel, "mm.clean");
        let mmbar = st(sel, "mm.bar");
        let mmcol = ["col.mmF", "col.mmE"].map(|k| Some(st(sel, k)).filter(|v| !v.is_empty()).map(rgb));
        let hidden: Vec<&'static str> = catalog::HUD_TABS.iter().filter(|t| !bd(sel, &format!("tab.{}", t.0), true)).map(|t| t.0).collect();
        let lead = sel.get("voice.lead").and_then(Value::as_f64).unwrap_or(20.0) as i64;
        let orb = Some(st(sel, "col.orb")).filter(|v| !v.is_empty()).map(rgb);
        if cl {
            let zoom = if akella_scope {
                Some(1.25)
            } else if st(sel, "vin") == "burden" && !(b(sel, "vin.zoom.std") && st(sel, "vin.scope") == "std") {
                Some(if b(sel, "vin.zoom.std") { 3.5 } else { f(sel, "vin.zoom").clamp(1.,3.5) })
            } else { None };
            items.insert(1, customlock::plan(self,sel,prog,zoom,its));
        } else if hudfile.is_some() || theme || orb.is_some() {
            let want = if hudfile.is_some() { Self::hud_want(sel) } else { vec![] };
            let crc = hudfile.map(|h| self.part0(h)["crc"].to_string()).unwrap_or_default();
            let mode = match st(sel, "hud") { "cumulative" => 1, "hidden" => 2, _ => 0 };
            let (size, still) = ((f(sel, "dmg.size") as i64).clamp(30, 300), b(sel, "dmg.still"));
            let ru = !crate::i18n::en();
            let game_ui = format!("{}/pak01_dir.vpk", self.citadel);
            // тема берёт стили из самой игры: после обновления игры ключ меняется и пак пересобирается
            let game_stamp = fs::metadata(&game_ui).and_then(|m| m.modified()).ok();
            let cols: [[u8; 3]; 4] = THEME_COLORS.map(|(k, ..)| rgb(st(sel, k)));
            // пустая настройка = как в игре
            let stat: [Option<[u8; 3]>; 6] = STAT_COLORS.map(|s| Some(st(sel, &format!("col.{}", s.1))).filter(|v| !v.is_empty()).map(rgb));
            let vin = !akella_scope && st(sel, "vin") != "off" && !(b(sel, "vin.zoom.std") && st(sel, "vin.scope") == "std");
            let fov = if b(sel, "fov.auto") { 1.75 } else { f(sel, "fov").max(1.75) };
            let zoom = if b(sel, "vin.zoom.std") { 3.5 } else { f(sel, "vin.zoom") };
            let key = format!("hud40|{orb:?}|{stat:?}|{hidden:?}|{mmclean}|{mmbar}|{mmcol:?}|{vin}|{fov}|{zoom}|{cols:?}|{game_stamp:?}|{ru}|{mode}|{size}|{still}|{}|{crc}|{theme}|{voice}|{:?}|{lead}|{:?}|{}", hudfile.unwrap_or("None"), if voice { trig.clone() } else { vec![] }, want,
                              self.libsig(&["theme_pink.vpk", "voice_hud.vpk"]));
            let lib = lib.clone();
            let trig = trig.clone();
            items.insert(1, (key, Box::new(move |dst: &str| {
                let mut files = match hudfile { Some(h) => vpk::read(&self.get_pack_vpk(h, Some(prog))?)?, None => vpk::Files::new() };
                if !want.is_empty() {
                    let k = "panorama/scripts/hudpp_settings.vjs_c";
                    let d = files.get(k).ok_or("в HUD++ нет скрипта настроек")?.clone();
                    files.insert(k.into(), hud_patch(&d, &want)?);
                }
                if theme {
                    files.extend(vpk::read(&format!("{lib}/theme_pink.vpk"))?);
                    pink_points(&mut files, &game_ui);
                    paint(&mut files, &cols)?;
                }
                if voice {
                    let mut v = vpk::read(&format!("{lib}/voice_hud.vpk"))?;
                    let k = "panorama/scripts/timer_audio.vjs_c";
                    let d = v.get(k).ok_or("нет скрипта озвучки")?.clone();
                    v.insert(k.into(), voice_script(&d, lead)?);
                    files.extend(v);
                }
                for k in SHOP_FILES {
                    files.remove(k);
                }
                let k = "panorama/styles/hudpp_menu.vcss_c";
                if let Some(d) = files.get(k) {
                    let d = menu_patch(d)?;
                    files.insert(k.into(), d);
                }
                if hudfile.is_some() {
                    damage_tab(&mut files, mode, size, still)?;
                    menu_ru(&mut files, ru)?;
                    ammo_size(&mut files, theme)?;
                    colors_tab(&mut files, theme.then_some(&cols), &stat, &game_ui)?;
                    camera_tab(&mut files, fov, zoom, vin)?;
                    minimap_style(&mut files, mmclean, mmbar, mmcol)?;
                    aspect_fix(&mut files, &game_ui);
                    if voice {
                        voice_menu(&mut files, &trig)?;
                    }
                    hide_tabs(&mut files, &hidden)?;
                }
                if let Some(c) = orb {
                    // игра сменила формат эффектов: HUD всё равно собирается, без цвета душ
                    match crate::souls::pack(&game_ui, c) {
                        Ok(p) => files.extend(p),
                        Err(e) if files.is_empty() => return Err(e),
                        Err(_) => {}
                    }
                }
                vpk::write(dst, &files)
            }), if hudfile.is_some() { "HUD++ и тема".into() } else if theme { "Custom HUD colors".into() } else { "цвет душ".into() }));
        }
        for o in arr(&self.pack, "option") {
            let id = vs(o, "id").to_string();
            if !b(sel, &format!("opt.{id}")) {
                continue;
            }
            let title = vs(o, "title").to_string();
            let pak = vs(o, "pak").to_string();
            if id == "particles" {
                let Some(pak) = by_id(arr(o, "choice"), st(sel, "particles")).map(|c| vs(c, "pak").to_string()) else { continue };
                let on: Vec<&'static str> = catalog::PGROUPS.iter().filter(|g| b(sel, &format!("part.{}", g.0))).map(|g| g.0).collect();
                let key = format!("part|{pak}|{}|{:?}{}{}", self.part0(&pak)["crc"], on, akella_key("particles/"), akella_key("models/")+&akella_key("materials/"));
                let mut reserved = akella.clone();
                let key = if cl {
                    reserved.insert(customlock::GUARDIAN.to_string());
                    format!("{key}|cl-guardian")
                } else { key };
                // Pruning may supply a second copy of an orb. Suppress only the
                // resources actually recoloured by the HUD, not the entire family.
                let own_orbs = orb.filter(|_| cl);
                let key = if own_orbs.is_some() {
                    format!("{key}|cl-orbs1{}", self.game_stamp_flash())
                } else { key };
                let n = self.num(&pak);
                items.insert(n, (key, Box::new(move |dst: &str| {
                    let painted = own_orbs.map(|c| crate::souls::pack(&format!("{}/pak01_dir.vpk", self.citadel), c))
                        .transpose()?.unwrap_or_default();
                    self.build_filtered(dst, &pak, &|k: &str| {
                        if reserved.contains(k) || painted.contains_key(k) { return false; }
                        if k.starts_with("particles/") || k.starts_with("models/") { on.contains(&catalog::pgroup(k)) } else { true }
                    }, prog)
                }), title));
                continue;
            }
            if id == "cloth" {
                let heroes: Vec<&'static str> = catalog::HEROES.iter().filter(|h| b(sel, &format!("cloth.{}", h.0))).map(|h| h.0).collect();
                let key = format!("cloth|{}|{:?}", self.part0(&pak)["crc"], heroes);
                let n = self.num(&pak);
                let label = format!("Ткань выключена у героев: {}", heroes.len());
                items.insert(n, (key, Box::new(move |dst: &str| self.build_filtered(dst, &pak, &|k: &str| {
                    if k.starts_with("models/") { catalog::cloth_hero(k).is_some_and(|h| heroes.contains(&h)) } else { true }
                }, prog)), label));
                continue;
            }
            if id == "lowdetailmap" && b(sel, "keep.rugs") {
                let key = format!("pack|{pak}|{}|norug", self.part0(&pak)["crc"]);
                let n = self.num(&pak);
                items.insert(n, (key, Box::new(move |dst: &str| self.build_filtered(dst, &pak, &|k: &str| !k.contains("rug") && !k.contains("carpet"), prog)), title));
                continue;
            }
            if !pak.is_empty() {
                let key = format!("pack|{pak}|{}", self.part0(&pak)["crc"]);
                let n = self.num(&pak);
                items.insert(n, (key, Box::new(move |dst: &str| fs::copy(self.get_pack_vpk(&pak, Some(prog))?, dst).map(|_| ()).map_err(|e| e.to_string())), title));
            }
        }
        let copy = |name: &'static str| -> Build<'a> {
            let lib = lib.clone();
            Box::new(move |dst: &str| fs::copy(format!("{lib}/{name}"), dst).map(|_| ()).map_err(|e| e.to_string()))
        };
        if b(sel, "hpbar_rect") {
            let game = format!("{}/pak01_dir.vpk", self.citadel);
            // стиль берётся из игры: после её обновления ключ меняется и пак пересобирается
            let stamp = fs::metadata(&game).and_then(|m| m.modified()).ok();
            // мод, который сам меняет этот стиль (Health Color или pak, положенный руками), не перебиваем: у нас номер pak меньше
            let managed = self.managed_slots();
            let foreign = fs::read_dir(&self.addons).into_iter().flatten().flatten().any(|f| {
                let name = f.file_name().to_string_lossy().into_owned();
                let slot = name.strip_prefix("pak").and_then(|n| n.strip_suffix("_dir.vpk")).and_then(|n| n.parse::<i64>().ok());
                slot.is_some_and(|n| n > SLOT_HPBAR && !managed.contains(&n)) && vpk::names(&format!("{}/{name}", self.addons)).is_ok_and(|v| v.iter().any(|p| p == HP_STYLE))
            });
            let numbers = !cl && !foreign && !self.items().iter().any(|e| mods::enabled(e) && self.store().kept(e).contains(HP_STYLE));
            let mask = format!("{lib}/hpbar_rect.vpk");
            let key = format!("lib|{}|num|{numbers}|{:x}|{stamp:?}", self.libsig(&["hpbar_rect.vpk"]), crc32fast::hash(HP_NUMBERS.as_bytes()));
            items.insert(SLOT_HPBAR, (key, Box::new(move |dst: &str| vpk::write(dst, &rect_bar(&mask, &game, numbers)?)), "прямоугольная полоска HP".into()));
        }
        if voice {
            items.insert(SLOT_VOICE, (format!("lib|{}", self.libsig(&["voice_audio.vpk"])), copy("voice_audio.vpk"), "озвучка таймеров".into()));
        }
        let aim=bd(sel,"vin.aim",b(sel,"vin.ult"));
        let ult=b(sel,"vin.ult");
        match st(sel, "vin") {
            "old" if akella_skin || akella_scope => {}
            "old" => {
                items.insert(SLOT_VIN, (format!("lib|{}", self.libsig(&["vin_old.vpk"])), copy("vin_old.vpk"), "Виндикта: Makiatto + JU + M4A1-S".into()));
            }
            "burden" => {
                let scope = if akella_scope { "std" } else { st(sel, "vin.scope") }.to_string();
                let zoom = if akella_scope || b(sel, "vin.zoom.std") { None } else { Some(f(sel, "vin.zoom")) };
                let mut names: Vec<String> = vec!["vin_core.vpk".into()];
                for g in ["reload", "ult"] {
                    names.push(format!("vin_{g}_{}.vpk", if b(sel, &format!("vin.{g}")) || (g=="ult" && aim) { "izanagi" } else { "alt" }));
                }
                if scope != "std" {
                    names.push(if scope == "cross" { "vin_scope_izanagi.vpk" } else { "vin_scope_alt.vpk" }.into());
                }
                let fire = st(sel, "vin.fire").to_string();
                if fire != "std" {
                    names.push(if fire == "izanagi" { "vin_fire_izanagi.vpk" } else { "vin_fire_alt.vpk" }.into());
                }
                let skin = if akella_skin { "std" } else { st(sel, "vin.skin") }.to_string();
                if !(skin == "std" && zoom.is_none() && scope == "std" && fire == "std" && !b(sel, "vin.reload") && !ult && !aim) {
                    let nr: Vec<&str> = names.iter().map(String::as_str).collect();
                    let zs = zoom.map(|z| format!("{z}")).unwrap_or("None".into());
                    let key = format!("lib|{}|{skin}|{zs}|live2|{aim}|{ult}{}", self.libsig(&nr), akella_key("sounds/"));
                    let reserved = akella.clone();
                    let label = format!("Виндикта: Burden{}", if skin == "std" { " (стандартный скин)" } else { " + Makiatto" });
                    let lib = lib.clone();
                    items.insert(SLOT_VIN, (key, Box::new(move |dst: &str| {
                        let hud_scope = ["panorama/layout", "panorama/scripts", "panorama/styles"];
                        let mut files = vpk::Files::new();
                        for n in &names {
                            files.extend(vpk::read(&format!("{lib}/{n}"))?);
                        }
                        if skin == "std" {
                            files.retain(|k, _| hud_scope.iter().any(|p| k.starts_with(p)) || k.starts_with("sounds/") || k.starts_with("panorama/images/hud/crosshair/"));
                        }
                        files.retain(|k, _| !reserved.contains(k)
                            && (aim || !k.contains("/vindicta_assassinate_scope_"))
                            && (ult || !k.contains("/vindicta_assassinate_fire_")));
                        let fov = "panorama/scripts/vindicta_scope_fov/vindicta_scope_fov.vjs_c";
                        if zoom.is_none() && scope == "std" {
                            files.retain(|k, _| !hud_scope.iter().any(|p| k.starts_with(p)));
                        } else if let Some(d) = files.get(fov).cloned() {
                            files.insert(fov.into(), zoom_patch(&d, zoom)?);
                        }
                        vpk::write(dst, &files)
                    }), label));
                }
            }
            _ => {}
        }
        let af = self.autofix();
        for e in mods::Store::order(its) {
            if !self.store().effective(its, e, af) {
                continue; // весь мод перекрыт более сильным: ставить нечего
            }
            let merge = cl && self.store().kept(e).iter().any(|p|customlock::reserved(p));
            if merge {
                let dropped = self.store().dropped(its,e,af);
                if self.store().kept(e).iter().all(|p| customlock::reserved(p) || dropped.contains(p)) {
                    continue;
                }
            }
            let imports = imports.clone();
            let e = e.clone();
            let (sl, key, name) = (mods::slot(&e), self.store().key(its, &e, af), mods::s(&e, "name").to_string());
            let ru = !crate::i18n::en();
            let key = if ru { format!("{key}|ru5") } else { key };
            let own = cl || hudfile.is_some();
            let mut key = format!("{key}|sp2-{own}"); // чтобы «Применить» переписал уже стоящие паки
            let paths = self.store().kept(&e);
            let plus = paths.contains("panorama/scripts/dp_match.vjs_c") || paths.contains("panorama/scripts/dp_profile.vjs_c");
            if plus { key.push_str("|plus-idle1"); }
            if ru && paths.contains("panorama/scripts/build_gem/build_gem.vjs_c") { key.push_str("|builds-idle1"); }
            if merge { key.push_str("|cl-merged-1"); }
            let scope = crate::akella::scope(&e);
            let live_scope = cl && akella_scope && scope.is_some();
            if let Some(id)=scope {
                key.push_str(&format!("|{}", self.libsig(&[&format!("vin_akella/{id}.vpk")])));
                if live_scope { key.push_str("|akella-zoom2"); }
            }
            // Hit Flash собирается из файла данных игры: после её обновления или смены цвета пересобирается
            let flash = (name == HIT_FLASH).then(|| {
                let color = Some(st(sel, "col.flash")).filter(|v| !v.is_empty()).map_or([255; 3], rgb);
                (format!("{}/pak01_dir.vpk", self.citadel), color)
            });
            if let Some((_, color)) = &flash {
                key = format!("{key}{}|{color:?}", self.game_stamp_flash());
            }
            items.insert(sl, (key, Box::new(move |dst: &str| {
                if let Some((game, color)) = &flash {
                    return vpk::write(dst, &crate::souls::hit_flash(game, *color)?);
                }
                let its = imports.as_ref().map(|v| v.as_slice()).unwrap_or_else(|| self.items());
                self.store().build(its, &e, dst, af)?;
                let mut files = vpk::read(dst)?;
                if live_scope {
                    let script = files.get_mut(crate::akella::SCOPE_FILES[2]).ok_or("AKella: нет скрипта прицела")?;
                    *script = akella_zoom_patch(script)?;
                }
                if merge { files.retain(|k,_| !customlock::reserved(k)); }
                let patched = settings_plus_patch(&mut files, own)?;
                if ru {
                    crate::ru::translate(&mut files)?;
                }
                let plus_changed = plus && cl_plus::patch(&mut files)?;
                if ru || patched || merge || live_scope || plus_changed {
                    vpk::write(dst, &files)?;
                }
                Ok(())
            }), name));
        }
        for (key, slot, name, title) in HERO_MODS {
            if b(sel, key) {
                items.insert(*slot, (format!("lib|{}", self.libsig(&[name])), copy(name), title.to_string()));
            }
        }
        items
    }

    fn build_filtered(&self, dst: &str, pak: &str, keep: &dyn Fn(&str) -> bool, prog: Prog) -> R<()> {
        let files = vpk::read(&self.get_pack_vpk(pak, Some(prog))?)?;
        vpk::write(dst, &files.into_iter().filter(|(k, _)| keep(k)).collect())
    }

    pub fn slot_path(&self, slot: i64) -> String {
        format!("{}/pak{slot:02}_dir.vpk", self.addons)
    }

    pub fn managed_slots(&self) -> Vec<i64> {
        let mut s: std::collections::BTreeSet<i64> = self.pack["files"].as_object().map(|m| m.values().filter_map(|f| f["num"].as_i64()).collect()).unwrap_or_default();
        s.extend([SLOT_VIN, SLOT_HPBAR, SLOT_VOICE]);
        s.extend(HERO_MODS.iter().map(|m| m.1));
        s.extend(self.items().iter().map(mods::slot));
        s.extend(self.owned().keys().filter_map(|k| k.parse::<i64>().ok()));
        s.into_iter().collect()
    }

    pub fn apply(&mut self, sel: &mut Sel, log: Log, prog: Prog, ask: Ask) -> R<()> {
        derive(sel);
        if self.game.is_none() {
            return Err("папка Deadlock не найдена".into());
        }
        if game_running() {
            return Err("Deadlock запущен. Закройте игру и нажмите снова.".into());
        }
        fs::create_dir_all(&self.addons).map_err(|e| e.to_string())?;
        let stamp = win::stamp();
        let bak = format!("{}/backup/{stamp}", data());
        let backup = |path: &str| -> R<()> {
            fs::create_dir_all(&bak).map_err(|e| e.to_string())?;
            fs::copy(path, format!("{bak}/{}", Path::new(path).file_name().unwrap().to_string_lossy())).map(|_| ()).map_err(|e| e.to_string())
        };
        let mut owned = self.owned();
        if self.state.get("first_run").is_none() {
            self.state["first_run"] = stamp.clone().into();
            for slot in self.managed_slots() {
                let p = self.slot_path(slot);
                if Path::new(&p).is_file() {
                    owned.insert(slot.to_string(), json!({"crc": fcrc(&p)?, "key": null}));
                    log(format!("принял pak{slot:02} как своё (поставлено раньше через CompLock или вручную)"));
                }
            }
        }
        let sel_ro = sel.clone();
        let mut changed = 0;
        {
            let this: &Engine = self;
            let items = this.plan(&sel_ro, prog);
            for slot in this.managed_slots() {
                let p = this.slot_path(slot);
                let rec = owned.get(&slot.to_string()).cloned();
                let exists = Path::new(&p).is_file();
                let Some((key, build, label)) = items.get(&slot) else {
                    if rec.is_some() && exists {
                        if fcrc(&p)? as u64 != rec.as_ref().unwrap()["crc"].as_u64().unwrap_or(0) {
                            backup(&p)?;
                            log(format!("pak{slot:02}: файл менялся не нами, копия в {bak}"));
                        }
                        fs::remove_file(&p).map_err(|e| e.to_string())?;
                        log(format!("убрал pak{slot:02}"));
                        changed += 1;
                    }
                    owned.remove(&slot.to_string());
                    continue;
                };
                let rec_crc = rec.as_ref().and_then(|r| r["crc"].as_u64());
                if exists && rec.as_ref().is_some_and(|r| r["key"].as_str() == Some(key.as_str()) && r["stale"] != true) && rec_crc == Some(fcrc(&p)? as u64) {
                    log(format!("pak{slot:02} {label}: уже актуально"));
                    continue;
                }
                let tmp = format!("{p}{TEMP}");
                prog(&format!("сборка {label}"), 0.0);
                build(&tmp)?;
                let new_crc = fcrc(&tmp)?;
                if exists {
                    let cur = fcrc(&p)?;
                    if cur == new_crc {
                        let _ = fs::remove_file(&tmp);
                        owned.insert(slot.to_string(), json!({"crc": cur, "key": key}));
                        log(format!("pak{slot:02} {label}: такой же файл уже лежит"));
                        continue;
                    }
                    if rec_crc != Some(cur as u64) {
                        if !ask(&format!("В pak{slot:02}_dir.vpk лежит чужой файл или изменённый вручную. Заменить его на «{label}»? Копия останется в папке резервных копий.")) {
                            let _ = fs::remove_file(&tmp);
                            log(format!("pak{slot:02}: оставил как есть по вашему выбору"));
                            continue;
                        }
                        backup(&p)?;
                    }
                }
                fs::rename(&tmp, &p).or_else(|_| fs::copy(&tmp, &p).map(|_| { let _ = fs::remove_file(&tmp); })).map_err(|e| e.to_string())?;
                owned.insert(slot.to_string(), json!({"crc": new_crc, "key": key}));
                log(format!("pak{slot:02}: {label}"));
                changed += 1;
            }
        }
        // после обновления игры старые макеты интерфейса роняют её при запуске
        for (slot, rec) in owned.iter_mut() {
            let p = self.slot_path(slot.parse().unwrap_or(0));
            match self.fix_layouts(&p, true) {
                Ok((0, 0)) => {}
                Ok((added, removed)) => {
                    rec["crc"] = fcrc(&p)?.into();
                    // убранный макет — повод собрать пак заново в следующий раз
                    rec["stale"] = (removed > 0).into();
                    changed += 1;
                    log(format!("pak{slot:0>2}: под новую версию игры добавлено элементов: {added}, убрано макетов: {removed}"));
                }
                Err(e) => log(format!("pak{slot:0>2}: макеты не проверены: {e}")),
            }
        }
        self.state["owned"] = Value::Object(owned);
        // обновление игры заменило gameinfo.gi: чужого конфига там уже нет, и копия вашего устарела
        if self.cfg_name().is_some() && !fs::read_to_string(&self.gi).is_ok_and(|t| t.contains(MARK)) {
            self.state["cfg"] = Value::Null;
            let _ = fs::remove_file(self.mine_path());
        }
        self.apply_gameinfo(sel, log)?;
        self.apply_video(sel, log)?;
        self.state["sel"] = Value::Object(sel.clone());
        self.state["applied"] = Value::Object(sel.clone());
        self.state["applied_custom"] = json!([mods::Store::signature(self.items()), self.autofix()]);
        self.state["applied_en"] = crate::i18n::en().into();
        self.save();
        log(format!("готово, файлов изменено: {changed}"));
        Ok(())
    }

    /// Подгоняет макеты пака под игру; без `write` только считает. (добавлено панелей, убрано макетов)
    fn fix_layouts(&self, pak: &str, write: bool) -> R<(usize, usize)> {
        if !Path::new(pak).is_file() {
            return Ok((0, 0));
        }
        let mine: Vec<String> = vpk::names(pak)?.into_iter().filter(|n| n.ends_with(".vxml_c")).collect();
        if mine.is_empty() {
            return Ok((0, 0));
        }
        let game = vpk::read_game(&format!("{}/pak01_dir.vpk", self.citadel), &mine.iter().map(String::as_str).collect::<Vec<_>>())?;
        let mut files = vpk::read(pak)?;
        let result = crate::layouts::fix(&mut files, &game);
        if write && result != (0, 0) {
            vpk::write(pak, &files)?;
        }
        Ok(result)
    }

    /// Есть поставленный пак, который уронит обновившуюся игру.
    pub fn outdated_layouts(&self) -> bool {
        self.broken_shop() || self.owned().keys().any(|s| self.fix_layouts(&self.slot_path(s.parse().unwrap_or(0)), false).is_ok_and(|r| r != (0, 0)))
    }

    /// Метка в ключе пака Hit Flash: из какой сборки игры он собран.
    fn game_stamp_flash(&self) -> String {
        format!("|game3-{:?}", fs::metadata(format!("{}/pak01_dir.vpk", self.citadel)).and_then(|m| m.modified()).ok())
    }

    /// Стоит то, что оставляет магазин пустым: Hit Flash не от этой сборки игры или старая разметка в HUD++.
    fn broken_shop(&self) -> bool {
        let owned = self.owned();
        let stamp = self.game_stamp_flash();
        let flash = self.items().iter().filter(|e| mods::s(e, "name") == HIT_FLASH).any(|e| {
            let mark = format!("cus|{}|", mods::s(e, "id"));
            owned.values().any(|r| r["key"].as_str().is_some_and(|k| k.starts_with(&mark) && !k.contains(&stamp)))
        });
        flash || owned.keys().any(|s| {
            vpk::names(&self.slot_path(s.parse().unwrap_or(0))).is_ok_and(|n| {
                n.iter().any(|p| p == "panorama/scripts/hudpp_settings.vjs_c") && n.iter().any(|p| p == SHOP_FILES[0])
            })
        })
    }

    /// Поставленное стёрто или устарело после обновления игры.
    pub fn lost(&self) -> bool {
        self.wiped() || self.outdated_layouts()
    }

    /// Кнопка «Проверить»: слетело всё или gameinfo.gi расходится с тем, что применяли.
    pub fn drifted(&self) -> bool {
        if self.lost() {
            return true;
        }
        let Some(Value::Object(mut sel)) = self.state.get("applied").cloned() else { return false };
        derive(&mut sel);
        self.next_gameinfo(&sel).is_ok_and(|(cur, new, _)| cur != new)
    }

    /// (что лежит сейчас, что должно лежать, файл чистый от игры)
    fn next_gameinfo(&self, sel: &Sel) -> R<(String, String, bool)> {
        let cur = fs::read_to_string(&self.gi).map_err(|e| e.to_string())?;
        let fresh = !cur.contains(MARK);
        let nl = if cur.contains("\r\n") { "\r\n" } else { "\n" };
        let mut text = cur.replace("\r\n", "\n");
        if fresh {
            let template = fs::read_to_string(format!("{}/gameinfo_template.gi", lib())).map_err(|e| e.to_string())?;
            text = rebase_gameinfo(&text, &template.replace("\r\n", "\n"))?;
        }
        // чужой конфиг: его параметры и туман приложение не перезаписывает
        let keep = if fresh { Vec::new() } else { self.cfg_keep() };
        if keep.is_empty() {
            text = fog(&text, bd(sel, "fog.off", true));
        }
        for (k, v) in gameinfo_cvars(&self.pack, sel, self.items()) {
            if !keep.contains(&k) {
                text = set_cvar(&text, &k, v.as_deref());
            }
        }
        let text = text.replace('\n', nl);
        Ok((cur, text, fresh))
    }

    fn apply_gameinfo(&self, sel: &Sel, log: Log) -> R<()> {
        let (cur, text, fresh) = self.next_gameinfo(sel)?;
        if text != cur {
            let bk = format!("{}.mylock-bak", self.gi);
            // файл без метки — чистый от игры (первый запуск или обновление): он и есть новая копия
            if fresh || !Path::new(&bk).is_file() {
                fs::copy(&self.gi, &bk).map_err(|e| e.to_string())?;
            }
            fs::write(&self.gi, text).map_err(|e| e.to_string())?;
            log("gameinfo.gi обновлён".into());
        } else {
            log("gameinfo.gi без изменений".into());
        }
        Ok(())
    }

    // ---- чужой конфиг: gameinfo.gi другого игрока, свой остаётся рядом ----
    fn mine_path(&self) -> String {
        format!("{}.vasu-mine", self.gi)
    }

    fn cfg_keep(&self) -> Vec<String> {
        let a = self.state.get("cfg").and_then(|c| c.get("keep")).and_then(Value::as_array);
        a.map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
    }

    /// Имя поставленного чужого конфига.
    pub fn cfg_name(&self) -> Option<String> {
        self.state.get("cfg").and_then(|c| c.get("name")).and_then(Value::as_str).map(String::from)
    }

    /// Чей конфиг стоит: ник автора из файла, а без него имя конфига.
    pub fn cfg_who(&self) -> Option<String> {
        let a = self.state.get("cfg").and_then(|c| c.get("author")).and_then(Value::as_str).map(str::trim).filter(|a| !a.is_empty());
        a.map(String::from).or_else(|| self.cfg_name())
    }

    /// Пункты выбора, выключенные конфигом: ключ -> прежнее значение.
    pub fn cfg_off(&self) -> Vec<(String, Value)> {
        let o = self.state.get("cfg").and_then(|c| c.get("off")).and_then(Value::as_object);
        o.map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
    }

    /// Что задаёт сам чужой конфиг: включён пункт или нет, либо значение ползунка. None: конфиг про это не говорит.
    pub fn cfg_says(&self, k: &str) -> Option<Value> {
        let k = if k == "fov.auto" { "fov" } else { k };
        self.state.get("cfg").and_then(|c| c.get("says")).and_then(|s| s.get(k)).cloned()
    }

    /// Ваше значение ползунка до чужого конфига.
    pub fn cfg_old(&self, k: &str) -> Option<Value> {
        let k = if k == "fov.auto" { "fov" } else { k };
        self.state.get("cfg").and_then(|c| c.get("was")).and_then(|w| w.get(k)).cloned()
    }

    /// Был ли пункт включён у вас до чужого конфига. None: конфиг не стоит.
    pub fn cfg_was(&self, k: &str) -> Option<bool> {
        let c = self.state.get("cfg").filter(|c| c.is_object())?;
        let v = c.get("was").and_then(|w| w.get(k)).or_else(|| c.get("off").and_then(|o| o.get(k)));
        Some(v.and_then(Value::as_bool).unwrap_or(k.starts_with("tab.")))
    }

    /// Текст gameinfo.gi, если в нём уже стоят чужие параметры (не от приложения, не наш конфиг).
    pub fn gi_foreign(&self) -> Option<String> {
        let t = fs::read_to_string(&self.gi).ok()?;
        (!t.contains(MARK) && self.cfg_name().is_none() && alien_vars(&t) > 14).then_some(t)
    }

    /// Пункты выбора, чьи параметры файл уже содержит целиком и с теми же значениями: заново включать их не надо.
    pub fn cfg_match(&self, text: &str) -> Vec<String> {
        let have = cvar_map(text);
        self.cvar_owners().into_iter()
            // TEX_CVARS приложение не пишет при keep.tex: их отсутствие пункт не отменяет
            .filter(|(k, cvs)| k != "fov.auto" && !cvs.is_empty() && cvs.iter().filter(|c| !TEX_CVARS.contains(&c.0.as_str())).all(|(c, v)| have.get(c).is_some_and(|h| same_val(h, v))))
            .map(|(k, _)| k)
            .collect()
    }

    /// Значения ползунков, которые задаёт чужой файл: FOV и дальность прорисовки.
    pub fn cfg_values(&self, text: &str) -> Vec<(String, Value)> {
        let have = cvar_map(text);
        let num = |c: &str| have.get(c).and_then(|v| v.trim().parse::<f64>().ok());
        let mut out: Vec<(String, Value)> = Vec::new();
        let gi = by_id(arr(&self.pack, "base"), "gameinfo");
        if let Some(v) = gi.and_then(|g| g.get("fov")).and_then(|f| f.get("cvar")).and_then(Value::as_str).and_then(num) {
            out.push(("fov".into(), v.into()));
            out.push(("fov.auto".into(), false.into()));
        }
        if let Some(v) = num("r_farz") {
            out.push(("view.dist".into(), (v.round() as i64).into()));
        }
        out
    }

    /// Пункты выбора и параметры gameinfo.gi, которыми они управляют.
    fn cvar_owners(&self) -> Vec<(String, Vec<(String, String)>)> {
        let mut v: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for (gid, vals) in catalog::eng_groups(&lib()) {
            v.push((format!("eng.{gid}"), vals.clone()));
        }
        for (gid, vals) in catalog::fps_groups() {
            v.push((format!("fps.{gid}"), vals));
        }
        v.push(("phys.props".into(), vec![("props_break_max_pieces_perframe".into(), "0".into())]));
        for o in arr(&self.pack, "option") {
            if let Some(m) = o.get("gameinfo").and_then(Value::as_object) {
                v.push((format!("opt.{}", vs(o, "id")), m.iter().map(|(k, x)| (k.clone(), x.as_str().unwrap_or_default().to_string())).collect()));
            }
        }
        let gi = by_id(arr(&self.pack, "base"), "gameinfo");
        if let Some(c) = gi.and_then(|g| g.get("fov")).and_then(|f| f.get("cvar")).and_then(Value::as_str) {
            v.push(("fov.auto".into(), vec![(c.into(), String::new())]));
        }
        v
    }

    /// Ставит чужой gameinfo.gi; ваш прежний лежит рядом, пока стоит чужой.
    /// Возвращает пункты выбора, которые конфиг задаёт сам и которые надо выключить: (ключ, прежнее значение).
    /// mods: моды автора конфига, [{"gb": "Mod/123", "name": ".."}]; сами они не скачиваются.
    pub fn cfg_install(&mut self, foreign: &str, name: &str, sel: &Sel, mods: Value) -> R<Vec<(String, Value)>> {
        if game_running() {
            return Err("Deadlock запущен. Закройте игру.".into());
        }
        self.cfg_put(foreign, name, sel, mods)
    }

    /// Пункты, включённые по файлу конфига (чтобы «Вернуть» их выключило), и отметка «уже в игре» для всех переключённых.
    pub fn cfg_synced(&mut self, on: &[String], changed: &Sel) {
        if self.state["cfg"].is_object() {
            let mut all = self.state["cfg"]["on"].as_array().cloned().unwrap_or_default();
            all.extend(on.iter().map(|k| Value::from(k.clone())).filter(|k| !all.contains(k)).collect::<Vec<_>>());
            self.state["cfg"]["on"] = all.into();
        }
        if let Some(a) = self.state.get_mut("applied").and_then(Value::as_object_mut) {
            a.extend(changed.clone());
        }
        self.save();
    }

    fn cfg_put(&mut self, foreign: &str, name: &str, sel: &Sel, mods: Value) -> R<Vec<(String, Value)>> {
        cfg_check(foreign)?;
        let bad = || NO_CONVARS.to_string();
        let mut nl = if foreign.contains("\r\n") { "\r\n" } else { "\n" };
        let mut text = foreign.replace("\r\n", "\n");
        // читы и ускорение игры в конфиг не пускаем; выключенные порталы ломают дверь Doorman
        if Regex::new(r#"(?mi)^[ \t]*"sv_cheats"[ \t]+"[^0"][^"]*""#).unwrap().is_match(&text) || Regex::new(r#"(?mi)^[ \t]*"(?:host_)?timescale"[ \t]+"[^1"][^"]*""#).unwrap().is_match(&text) {
            return Err("В конфиге включены читы или ускорение игры (sv_cheats, timescale). Такой файл не ставлю.".into());
        }
        text = Regex::new(r#"(?mi)^([ \t]*"r_render_portals"[ \t]+)"0""#).unwrap().replace_all(&text, "${1}\"1\"").into_owned();
        let conv = Regex::new(r#"(?mi)^[ \t]*"?ConVars"?[ \t]*\n?[ \t]*\{[^\n]*\n"#).unwrap();
        // только список параметров (без блока ConVars): вносим их в ваш текущий файл, остальное в нём не трогаем
        let mut snippet: Option<std::collections::HashMap<String, String>> = None;
        if !conv.is_match(&text) {
            let vars = cvar_map(&text);
            if vars.len() < 3 {
                return Err(bad());
            }
            let curs = fs::read_to_string(&self.gi).map_err(|e| e.to_string())?;
            nl = if curs.contains("\r\n") { "\r\n" } else { "\n" };
            let mut base = curs.replace("\r\n", "\n");
            if !base.contains(MARK) {
                let at = conv.find(&base).ok_or_else(bad)?.end();
                base.insert_str(at, &format!("\t\t{MARK}\n"));
            }
            for (k, v) in &vars {
                base = set_cvar(&base, k, Some(v));
            }
            text = base;
            snippet = Some(vars);
        }
        let at = conv.find(&text).ok_or_else(bad)?.end();
        if !text.contains(MARK) {
            text.insert_str(at, &format!("\t\t{MARK}\n"));
        }
        if snippet.is_none() && !re_game("citadel/addons").is_match(&text) {
            let at = re_game("citadel").find(&text).ok_or_else(|| NO_PATH.to_string())?.start();
            text.insert_str(at, "\t\t\tMod\t\t\t\tcitadel\n\t\t\tWrite\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcitadel/addons\n");
        }
        let cur = fs::read(&self.gi).map_err(|e| e.to_string())?;
        // между двумя чужими конфигами ваш файл не перезаписывается
        if self.cfg_name().is_none() || !Path::new(&self.mine_path()).is_file() {
            fs::write(self.mine_path(), &cur).map_err(|e| e.to_string())?;
        }
        let whole = snippet.is_none();
        let theirs = snippet.unwrap_or_else(|| cvar_map(&text));
        let same = same_val;
        let owners = self.cvar_owners();
        let mut off: Vec<(String, Value)> = Vec::new();
        for (k, v) in gameinfo_cvars(&self.pack, sel, self.items()) {
            let (Some(v), Some(t)) = (v, theirs.get(&k)) else { continue };
            if same(&v, t) {
                continue;
            }
            for (key, _) in owners.iter().filter(|o| o.1.iter().any(|c| c.0 == k && !same(&c.1, t))) {
                let on = if key == "fov.auto" { !b(sel, key) } else { bd(sel, key, key.starts_with("eng.") || key == "phys.props") };
                if on && !off.iter().any(|o| &o.0 == key) {
                    off.push((key.clone(), Value::Bool(key != "fov.auto")));
                }
            }
        }
        // файл встал целиком: пункт, чьих параметров в нём нет, в игре не действует и показывается выключенным
        // (пункты с паком не трогаем: пак ставится и без параметра)
        if whole {
            for (key, cvs) in &owners {
                let pak = key.strip_prefix("opt.").and_then(|id| by_id(arr(&self.pack, "option"), id)).is_some_and(|o| o.get("pak").is_some());
                if key == "fov.auto" || pak || cvs.is_empty() || !bd(sel, key, key.starts_with("eng.") || key == "phys.props") {
                    continue;
                }
                let skip = bd(sel, "keep.tex", true);
                if !cvs.iter().filter(|c| !(skip && TEX_CVARS.contains(&c.0.as_str()))).all(|(c, v)| theirs.get(c).is_some_and(|t| same(v, t))) && !off.iter().any(|o| &o.0 == key) {
                    off.push((key.clone(), true.into()));
                }
            }
        }
        if bd(sel, "fog.off", true) && Regex::new(r"(?m)^[ \t]*(?:NonTexturedGradientFog|CubemapFog|VolumetricFog)[ \t]+1\b").unwrap().is_match(&text) {
            off.push(("fog.off".into(), true.into()));
        }
        let mut prior = self.state.get("cfg").and_then(|c| c.get("off")).and_then(Value::as_object).cloned().unwrap_or_default();
        for (k, v) in &off {
            prior.entry(k.clone()).or_insert(v.clone());
        }
        fs::write(&self.gi, text.replace('\n', nl)).map_err(|e| e.to_string())?;
        // что стояло у вас до первого чужого конфига: для пометок у тумблеров
        let was = self.state.get("cfg").and_then(|c| c.get("was")).cloned().unwrap_or_else(|| {
            let mut w = sel.clone();
            w.insert("mod.hitflash".into(), self.items().iter().any(|e| mods::s(e, "name") == "VASU+ Hit Flash" && mods::enabled(e)).into());
            Value::Object(w)
        });
        let mut keep: Vec<&String> = theirs.keys().collect();
        keep.sort();
        let mut says = Map::new();
        for (key, cvs) in &owners {
            let pak = key.strip_prefix("opt.").and_then(|id| by_id(arr(&self.pack, "option"), id)).is_some_and(|o| o.get("pak").is_some());
            let own: Vec<_> = cvs.iter().filter(|c| !TEX_CVARS.contains(&c.0.as_str())).collect();
            // набор параметров без ConVars говорит только о том, что в нём перечислено
            if key == "fov.auto" || pak || own.is_empty() || !(whole || own.iter().any(|c| theirs.contains_key(&c.0))) {
                continue;
            }
            says.insert(key.clone(), own.iter().all(|c| theirs.get(&c.0).is_some_and(|t| same(&c.1, t))).into());
        }
        for (k, v) in self.cfg_values(foreign) {
            says.insert(k, v);
        }
        if whole {
            says.insert("fog.off".into(), (!Regex::new(r"(?m)^[ \t]*(?:NonTexturedGradientFog|CubemapFog|VolumetricFog)[ \t]+1\b").unwrap().is_match(&text)).into());
        }
        let turned = self.state.get("cfg").and_then(|c| c.get("on")).cloned().unwrap_or_else(|| json!([]));
        self.state["cfg"] = json!({"name": name, "keep": keep, "off": prior, "on": turned, "says": says, "mods": mods, "was": was});
        self.save();
        Ok(off)
    }

    /// Всё ваше до «EMVASU cfg»: пункты, gameinfo.gi, video.txt и память о конфиге, если он уже стоял.
    pub fn snapshot(&self, sel: &Sel) -> Value {
        let video: Map<String, Value> = self.video_files().into_iter().filter_map(|p| fs::read_to_string(&p).ok().map(|t| (p, t.into()))).collect();
        json!({"sel": sel, "video": video, "gi": fs::read_to_string(&self.gi).ok(), "cfg": self.state.get("cfg")})
    }

    /// Повторная установка не затирает самое первое.
    pub fn keep_snapshot(&mut self, s: Value) {
        if !self.has_snapshot() {
            self.state["before_cfg"] = s;
            self.save();
        }
    }

    /// EMVASU cfg встал. Автору (в профиле "owner": true) это его же настройки: ни чужого конфига, ни «Вернуть моё».
    pub fn own_cfg_done(&mut self, mine: Value) {
        if self.state["owner"] != true {
            return self.keep_snapshot(mine);
        }
        self.state["cfg"] = Value::Null;
        self.state["before_cfg"] = Value::Null;
        let _ = fs::remove_file(self.mine_path());
        self.save();
    }

    pub fn has_snapshot(&self) -> bool {
        self.state.get("before_cfg").is_some_and(Value::is_object)
    }

    pub fn drop_snapshot(&mut self) {
        if self.has_snapshot() {
            self.state["before_cfg"] = Value::Null;
            self.save();
        }
    }

    /// Кладёт файлы на место и отдаёт прежние пункты; память стирается только при успехе.
    pub fn take_snapshot(&mut self) -> R<Option<Sel>> {
        if !self.has_snapshot() {
            return Ok(None);
        }
        let s = self.state["before_cfg"].clone();
        for (p, t) in s["video"].as_object().into_iter().flatten() {
            fs::write(p, t.as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
        }
        // обновление игры заменило gameinfo.gi: старую копию поверх нового не кладём
        let ours = fs::read_to_string(&self.gi).is_ok_and(|t| t.contains(MARK));
        if ours {
            if let Some(gi) = s["gi"].as_str() {
                fs::write(&self.gi, gi).map_err(|e| e.to_string())?;
            }
        }
        self.state["cfg"] = if ours { s["cfg"].clone() } else { Value::Null };
        if self.state["cfg"].is_null() {
            let _ = fs::remove_file(self.mine_path());
        }
        self.drop_snapshot();
        self.save();
        Ok(s["sel"].as_object().cloned())
    }

    /// Возвращает ваш gameinfo.gi, каким он был до чужого конфига. Выдаёт пункты, которые конфиг выключил: (ключ, прежнее значение).
    pub fn cfg_restore(&mut self) -> R<Vec<(String, Value)>> {
        if game_running() {
            return Err("Deadlock запущен. Закройте игру.".into());
        }
        self.cfg_back()
    }

    fn cfg_back(&mut self) -> R<Vec<(String, Value)>> {
        let mine = self.mine_path();
        if !Path::new(&mine).is_file() {
            return Err("Копия вашего gameinfo.gi не найдена. «Сбросить» поставит чистый файл Deadlock.".into());
        }
        fs::copy(&mine, &self.gi).map_err(|e| e.to_string())?;
        let mut prior = self.cfg_off();
        let turned = self.state["cfg"].get("on").and_then(Value::as_array).cloned().unwrap_or_default();
        for k in turned.iter().filter_map(Value::as_str) {
            if !prior.iter().any(|p| p.0 == k) {
                prior.push((k.to_string(), false.into()));
            }
        }
        for p in prior.iter_mut() {
            if let Some(w) = self.state["cfg"].get("was").and_then(|w| w.get(&p.0)) {
                p.1 = w.clone();
            }
        }
        let _ = fs::remove_file(&mine);
        self.state["cfg"] = Value::Null;
        self.save();
        Ok(prior)
    }

    /// Текущее значение из video.txt игры (первый найденный файл).
    pub fn video_value(&self, key: &str) -> Option<String> {
        self.video_files().iter().find_map(|p| video_get(&fs::read_to_string(p).ok()?, key))
    }

    /// Свои gameinfo.gi и video.txt одним zip, по папкам игры.
    pub fn export_cfg(&self, to: &Path) -> R<()> {
        use std::io::Write;
        const README: &str = "1. Закройте Deadlock и сохраните свои файлы.\r\n2. Скопируйте папку citadel в steamapps/common/Deadlock/game с заменой.\r\nvideo.txt хранит разрешение и видеокарту: проверьте настройки графики.\r\n\r\n1. Close Deadlock and back up your files.\r\n2. Copy the citadel folder into steamapps/common/Deadlock/game, replacing files.\r\nvideo.txt carries the resolution and GPU: check the video settings.\r\n";
        let mut files = vec![("citadel/gameinfo.gi", self.gi.clone())];
        if let Some(v) = self.video_files().into_iter().next() {
            files.push(("citadel/cfg/video.txt", v));
        }
        let r = (|| -> std::io::Result<()> {
            // сначала читаем: если файла нет, архив по выбранному пути не трогаем
            let data = files.iter().map(|(n, p)| Ok((*n, fs::read(p)?))).collect::<std::io::Result<Vec<_>>>()?;
            let mut w = zip::ZipWriter::new(fs::File::create(to)?);
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (name, bytes) in std::iter::once(("README.txt", README.as_bytes().to_vec())).chain(data) {
                w.start_file(name, o)?;
                w.write_all(&bytes)?;
            }
            w.finish()?;
            Ok(())
        })();
        r.map_err(|e| e.to_string())
    }

    fn video_files(&self) -> Vec<String> {
        let mut out = vec![format!("{}/cfg/video.txt", self.citadel)];
        if let Some(s) = &self.steam {
            if let Ok(rd) = fs::read_dir(format!("{s}/userdata")) {
                for d in rd.flatten() {
                    out.push(format!("{}/1422450/local/cfg/video.txt", slash(&d.path())));
                }
            }
        }
        out.into_iter().filter(|p| Path::new(p).is_file()).collect()
    }

    fn apply_video(&self, sel: &Sel, log: Log) -> R<()> {
        let mut values: Vec<(String, String)> = sel.iter().filter(|(k, _)| k.starts_with("gfx.") && *k != "gfx.scale" && *k != "gfx.preset")
            .map(|(k, v)| (k[4..].to_string(), v.as_str().map(String::from).unwrap_or_else(|| v.to_string()))).collect();
        let scale = sel.get("gfx.scale").and_then(Value::as_f64).unwrap_or(100.0) / 100.0;
        values.push(("mat_viewportscale".into(), fmt_g(scale)));
        for p in self.video_files() {
            let raw = String::from_utf8_lossy(&fs::read(&p).map_err(|e| e.to_string())?).into_owned();
            let mut text = raw.clone();
            for (k, v) in &values {
                text = set_video(&text, k, v);
            }
            if text != raw {
                let bk = format!("{p}.mylock-bak");
                if !Path::new(&bk).is_file() {
                    fs::copy(&p, &bk).map_err(|e| e.to_string())?;
                }
                fs::write(&p, text).map_err(|e| e.to_string())?;
                let short = self.steam.as_deref().map(|s| p.replace(s, "…")).unwrap_or(p.clone());
                log(format!("video.txt обновлён: {short}"));
            }
        }
        Ok(())
    }

    /// Обновление игры стёрло поставленное: в gameinfo.gi нет нашей метки или пропал пак.
    /// После «Сбросить» поставленных паков нет, значит и чинить нечего.
    pub fn wiped(&self) -> bool {
        let owned = self.owned();
        !owned.is_empty()
            && fs::read_to_string(&self.gi).is_ok_and(|t| !t.contains(MARK) || owned.keys().any(|s| !Path::new(&self.slot_path(s.parse().unwrap_or(0))).is_file()))
    }

    /// Сброс gameinfo.gi до файла игры.
    fn gi_reset(&self, log: Log) -> R<()> {
        let read = |p: &str| fs::read_to_string(p).ok().filter(|t| stock_gi(t));
        if read(&self.gi).is_none() {
            // своя копия новее вшитой: она снята с игры при последнем обновлении.
            // shortcut: вшитый файл от сборки игры 6965, менять при выпуске, если игра сменила gameinfo.gi
            let t = read(&format!("{}.mylock-bak", self.gi)).or_else(|| read(&format!("{}/gameinfo_stock.gi", lib()))).ok_or("нет чистого gameinfo.gi: проверьте целостность файлов Deadlock в Steam")?;
            fs::write(&self.gi, t).map_err(|e| e.to_string())?;
        }
        log("gameinfo.gi теперь чистый, как от Deadlock".into());
        Ok(())
    }

    pub fn remove_all(&mut self, log: Log) -> R<()> {
        if game_running() {
            return Err("Deadlock запущен. Закройте игру.".into());
        }
        let owned = self.owned();
        for slot in owned.keys() {
            let n: i64 = slot.parse().unwrap_or(0);
            let p = self.slot_path(n);
            if Path::new(&p).is_file() {
                fs::remove_file(&p).map_err(|e| e.to_string())?;
                log(format!("убрал pak{n:02}"));
            }
        }
        self.state["owned"] = json!({});
        self.gi_reset(log)?;
        self.state["cfg"] = Value::Null;
        let _ = fs::remove_file(self.mine_path());
        self.save();
        Ok(())
    }
}

const NO_CONVARS: &str = "В файле нет блока ConVars и нет списка параметров вида \"имя\" \"значение\". Это не gameinfo.gi и не набор параметров.";
const NO_PATH: &str = "В файле нет строки «Game citadel» в списке путей (SearchPaths): без неё моды не загрузятся.";

/// Строка пути в SearchPaths: Game citadel, с кавычками или без.
fn re_game(path: &str) -> Regex {
    Regex::new(&format!(r#"(?m)^[ \t]*Game[ \t]+"?{}"?[ \t]*(?://[^\n]*)?\r?$"#, regex::escape(path))).unwrap()
}

/// Годится ли чужой файл для установки; причина отказа понятна человеку. Эту же проверку делает установка.
pub fn cfg_check(foreign: &str) -> R<()> {
    if Regex::new(r#"(?mi)^[ \t]*"sv_cheats"[ \t]+"[^0"][^"]*""#).unwrap().is_match(foreign) || Regex::new(r#"(?mi)^[ \t]*"(?:host_)?timescale"[ \t]+"[^1"][^"]*""#).unwrap().is_match(foreign) {
        return Err("В конфиге включены читы или ускорение игры (sv_cheats, timescale).".into());
    }
    let full = Regex::new(r#"(?mi)^[ \t]*"?ConVars"?[ \t]*\r?\n?[ \t]*\{"#).unwrap().is_match(foreign);
    if cvar_map(foreign).len() < if full { 1 } else { 3 } {
        return Err(NO_CONVARS.into());
    }
    if full && !re_game("citadel/addons").is_match(foreign) && !re_game("citadel").is_match(foreign) {
        return Err(NO_PATH.into());
    }
    Ok(())
}

/// Все включённые параметры gameinfo.gi: имя -> значение.
pub fn cvar_count(text: &str) -> usize {
    cvar_map(text).len()
}

/// Только параметры в кавычках, как их пишет приложение; у чистого файла игры таких мало.
fn quoted_map(text: &str) -> std::collections::HashMap<String, String> {
    let kv = Regex::new(r#"(?m)^[ \t]*"([^"\s]+)"[ \t]+"([^"]*)""#).unwrap();
    kv.captures_iter(text).map(|c| (c[1].to_string(), c[2].to_string())).collect()
}

/// Параметры блока ConVars: имя -> значение, имя с кавычками или без (так пишет Valve и часть сборок).
/// Нет блока ConVars (просто список параметров): берутся все строки «имя "значение"».
fn cvar_map(text: &str) -> std::collections::HashMap<String, String> {
    let kv = Regex::new(r#"^[ \t]*"?([A-Za-z_][^\s"{}]*)"?[ \t]+"([^"]*)""#).unwrap();
    let (mut inb, mut depth, mut pend, mut seen) = (false, 0i32, false, false);
    let mut out = std::collections::HashMap::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with("//") {
            continue;
        }
        if !inb {
            let head = l.trim_end_matches('{').trim().trim_matches('"');
            if pend && l.starts_with('{') {
                (inb, depth, pend) = (true, 1, false);
            } else if head.eq_ignore_ascii_case("ConVars") {
                seen = true;
                if l.ends_with('{') {
                    (inb, depth) = (true, 1);
                } else {
                    pend = true;
                }
            } else {
                pend = false;
            }
            continue;
        }
        if l.starts_with('}') {
            depth -= 1;
            inb = depth > 0;
        } else if l.ends_with('{') {
            depth += 1;
        } else if let Some(c) = kv.captures(line) {
            out.insert(c[1].to_string(), c[2].to_string());
        }
    }
    if !seen {
        out = text.lines().filter(|l| !l.trim_start().starts_with("//")).filter_map(|l| kv.captures(l)).map(|c| (c[1].to_string(), c[2].to_string())).collect();
    }
    out
}

fn same_val(a: &str, b: &str) -> bool {
    a.trim() == b.trim() || a.trim().parse::<f64>().ok().zip(b.trim().parse::<f64>().ok()).is_some_and(|(x, y)| x == y)
}

/// Как "%g" в Python для масштаба рендера: 1 -> "1", 0.85 -> "0.85".
pub fn fmt_g(x: f64) -> String {
    let s = format!("{:.6}", x);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Settings Plus мешает нашим настройкам камеры. own: FOV и зум есть во вкладке VASU+ в игре, и у него они убираются.
/// Иначе остаются, но его выключенный зум не должен занимать прицел, а FOV до 90 обнулять r_aspectratio.
fn settings_plus_patch(files: &mut vpk::Files, own: bool) -> R<bool> {
    let edits: &[(&str, &str, &str)] = if own { &[
        ("sp_hud", "if(ctx._vindictaScopeFovBooted)return;ctx._vindictaScopeFovBooted=true;", "return;"),
        ("sp_video", "row=ctx.FindChildTraverse(\"CameraFOV\");", "row=ctx.FindChildTraverse(\"CameraFOV\");[row&&row.GetParent(),ctx.FindChildTraverse(\"SPVindictaScopeRow\")].forEach(function(p){if(p)p.visible=false});return;"),
    ] } else { &[
        ("sp_hud", "hud._vindictaScopeFovOwner", "hud._spScopeFovOwner"),
        ("sp_video", "if(ratio!==lastRatio)setValue(", "if(ratio!==lastRatio&&(ratio||lastRatio))setValue("),
    ] };
    let mut patched = false;
    for (name, from, to) in edits {
        let k = format!("panorama/scripts/{name}.vts_c");
        if let Some(d) = files.get(&k) {
            let d = vres::edit_data(d, |s| Ok(s.replace(from, to)))?;
            patched = true;
            files.insert(k, d);
        }
    }
    Ok(patched)
}

/// Камера в меню игры: FOV (r_aspectratio) и зум ульты Виндикты. 1.75 и меньше: FOV игры; 3.5: без зума.
const CAMERA_JS: &str = r##"function camera(h, s) {
    if (!ok(h)) return;
    var t = top(h);
    t.SetAttributeString("VasuZoom", String(s.camZoom < 3.5 ? s.camZoom : 10));
    t.SetAttributeString("VasuFov", String(s.camFov > 1.75 ? s.camFov : 0));
    var p = h.FindChildTraverse("VasuCamFov"), wait = 0;
    if (!ok(p)) {
      var box = $.CreatePanel("Panel", h, "VasuCam");
      box.hittest = false;
      box.style.visibility = "collapse";
      p = $.CreatePanel("CitadelSettingsSlider", box, "VasuCamFov", { convar: "r_aspectratio", min: "0", max: "10", snap: "0.01", percentage: "false", displayprecision: "2", textentry: "true", updateonvaluechange: "true" });
      wait = 0.3;
    }
    $.Schedule(wait, function () {
      var sl = ok(p) && p.FindChildTraverse("Slider");
      if (!sl) return;
      var v = Number(t.GetAttributeString("VasuFov", "0")) / 10;
      sl.value = v;
      $.DispatchEvent("SliderValueChanged", sl, v);
    });
  }

"##;

fn camera_tab(files: &mut vpk::Files, fov: f64, zoom: f64, vin: bool) -> R<()> {
    let mut script = |name: &str, f: &dyn Fn(String) -> R<String>| -> R<()> {
        let k = format!("panorama/scripts/{name}.vjs_c");
        let d = vres::edit_data(files.get(&k).ok_or_else(|| format!("в HUD++ нет {name}"))?, f)?;
        files.insert(k, d);
        Ok(())
    };
    script("hudpp_settings", &|s| {
        let s = swap(s, "var DEFAULTS = {", &format!("var DEFAULTS = {{\n    camFov: {fov:.2}, camZoom: {zoom:.2},"))?;
        let s = swap(s, "var STEPS = {", &format!("var STEPS = {{\n    camFov: {{ min: 1.75, max: {:.2}, step: 0.05 }},\n    camZoom: {{ min: 1, max: 3.5, step: 0.05 }},", fov.max(2.5)))?;
        let s = swap(s, "function apply(h, s) {", &format!("{CAMERA_JS}  function apply(h, s) {{\n    camera(h, s);"))?;
        swap(s, "function applyKey(h, s, k, old) {", "function applyKey(h, s, k, old) {\n    if (/^cam/.test(k)) { camera(h, s); return; }")
    })?;
    script("hudpp_menu", &|s| {
        let s = swap(s, "[\"dmg\", \"Damage\"]", "[\"dmg\", \"Damage\"], [\"fov\", \"FOV\"]")?;
        let s = swap(s, "t[0] === \"dmg\" || ", "t[0] === \"dmg\" || t[0] === \"fov\" || ")?;
        let s = swap(s, "var RESET = {", "var RESET = { fov: \"Reset camera\",")?;
        let s = swap(s, "var t = /", "var t = /^cam/.test(k) ? \"fov\" : /")?;
        let s = swap(s, "dmg: damageTab", "dmg: damageTab, fov: fovTab")?;
        let zoom_ui = if vin { r#"
    cameraRow(section(parent, "Vindicta ult zoom"), "camZoom", "Zoom", function (v) { return v >= 3.5 ? TR("Standard") : v.toFixed(2); },
      [[3.5, "Standard"], [1.55, "1.55"], [1.35, "1.35"], [1.15, "1.15"]]);"# } else { "" };
        swap(s, "function hudTab(parent) {", &format!(r#"function cameraRow(sec, key, title, fmt, presets) {{
    slideRow(sec, {{ key: key, title: title, fmt: fmt }});
    var bar = ui[key];
    choiceRow(sec, {{ key: key, title: "Presets", options: presets.map(function (p) {{ var v = {{}}; v[key] = p[0]; return [v, p[1]]; }}) }});
    var pick = ui[key];
    ui[key] = {{ sync: function () {{ bar.sync(); pick.sync(); }} }};
  }}
  function fovTab(parent) {{
    cameraRow(section(parent, "Field of view"), "camFov", "FOV", function (v) {{ return v <= 1.75 ? TR("Default") : v.toFixed(2); }},
      [[1.75, "Default"], [2, "2.0"], [2.25, "2.25"], [2.5, "2.5"]]);{zoom_ui}
  }}

  function hudTab(parent) {{"#))
    })?;
    let k = "panorama/styles/hudpp_menu.vcss_c";
    let d = style_patch(files.get(k).ok_or("в HUD++ нет стиля hudpp_menu")?, "\n.HudppTab_fov .HudppBodyFov { visibility: visible; }\n")?;
    files.insert(k.into(), d);
    Ok(())
}

// The scope script runs every 40 ms even outside the ult. Cache panel
// handles per HUD, never the live zoom, scope visibility or FOV.
fn cache_scope_panels(src: String) -> R<String> {
    [
        (r#"function checkScoped(hud) {"#, r#"function checkScoped(hud, st) {"#),
        (r#"const aliveHud = hud.FindChildTraverse("gameplay_hud_alive");"#, r#"if (!isValid(st.aliveHud)) {
            st.aliveHud = hud.FindChildTraverse("gameplay_hud_alive");
            st.effect = null;
        }
        const aliveHud = st.aliveHud;"#),
        (r#"const se = hud.FindChildTraverse("scope_screen_effect");"#, r#"if (!isValid(st.effect)) {
            st.effect = hud.FindChildTraverse("scope_screen_effect");
            st.inner = null;
        }
        const se = st.effect;"#),
        (r#"const innerScope = se.FindChildTraverse("scope");"#, r#"if (!isValid(st.inner)) st.inner = se.FindChildTraverse("scope");
        const innerScope = st.inner;"#),
        (r#"const ownCtrl = ensureOwnSlider(hud);"#, r#"if (!isValid(st.control)) st.control = ensureOwnSlider(hud);
                const ownCtrl = st.control;"#),
        (r#"const scoped = checkScoped(hud);"#, r#"const scoped = checkScoped(hud, st);"#),
    ].iter().try_fold(src, |s, (from, to)| swap(s, from, to))
}

// В прицелах AKella уже есть восстановление VasuFov, но удалено чтение зума.
fn akella_zoom_patch(data: &[u8]) -> R<Vec<u8>> {
    vres::edit_data(data, |src| {
        let src = cache_scope_panels(src)?;
        let src = swap(src, r#"const f = t.GetAttributeString("VasuFov", "");"#, r#"
                const z = Number(t.GetAttributeString("VasuZoom", ""));
                SCOPE_ASPECT = z > 0 ? z : Number(PRESET_LABEL);
                const f = t.GetAttributeString("VasuFov", "");"#)?;
        // У камеры диапазон до 10. При выходе нужно вернуть и FOV выше 3.5.
        let src = swap(src, r#"max: "3.5""#, r#"max: "10""#)?;
        // camera() пишет базовый FOV даже при изменении одного зума в открытом прицеле.
        swap(src, "} else if (!scoped && st.wasScoped) {", r#"} else if (scoped && VASU_BASE !== null && cur !== null) {
                    const zoomed = getEffectiveAspect(hud, VASU_BASE) > SCOPE_ASPECT + 0.02;
                    const target = zoomed ? SCOPE_ASPECT : VASU_BASE;
                    if (Math.abs(cur - target) > 0.015) commitOne(ownCtrl, target);
                    st.savedBase = VASU_BASE;
                    st.activeShift = zoomed;
                } else if (!scoped && st.wasScoped) {"#)
    })
}

/// Кратность прицела: SCOPE_ASPECT в скрипте. None: стандарт игры (порог выше любого значения).
fn zoom_patch(data: &[u8], zoom: Option<f64>) -> R<Vec<u8>> {
    vres::edit_data(data, |src| {
        let src = cache_scope_panels(src)?;
        let v = zoom.unwrap_or(3.5);
        let a = Regex::new(r"const SCOPE_ASPECT = [0-9.]+;").unwrap();
        let l = Regex::new(r#"const PRESET_LABEL = "[^"]*";"#).unwrap();
        if !a.is_match(&src) || !l.is_match(&src) {
            return Err("в скрипте прицела не нашлись SCOPE_ASPECT и PRESET_LABEL".into());
        }
        let src = a.replacen(&src, 1, format!("let SCOPE_ASPECT = {v:.4}; let VASU_BASE = null;").as_str()).into_owned();
        // значения из вкладки FOV меню VASU+ (атрибуты корня HUD) главнее вшитых
        let src = [
            ("const hud = resolveHud();", "const hud = resolveHud();\n            if (isValid(hud)) { let t = hud; while (t.GetParent()) t = t.GetParent(); const z = Number(t.GetAttributeString(\"VasuZoom\", \"\")); if (z > 0) SCOPE_ASPECT = z; const f = t.GetAttributeString(\"VasuFov\", \"\"); VASU_BASE = f === \"\" ? null : Number(f); }"),
            ("getEffectiveAspect(hud, baseToSave)", "getEffectiveAspect(hud, VASU_BASE === null ? baseToSave : VASU_BASE)"),
            ("commitOne(ownCtrl, st.savedBase)", "commitOne(ownCtrl, VASU_BASE === null ? st.savedBase : VASU_BASE)"),
        ].iter().try_fold(src, |s, (from, to)| swap(s, from, to))?;
        Ok(l.replacen(&src, 1, format!("const PRESET_LABEL = \"{v:.2}\";").as_str()).into_owned())
    })
}

/// Строки COMPLOCK и Sound Mixer удлиняют нижний блок меню паузы: поднимаем крупные кнопки над ним.
fn menu_patch(data: &[u8]) -> R<Vec<u8>> {
    style_patch(data, "\n#changehero { margin-bottom: 350px; }\n#HudppPlay { margin-bottom: 350px; }\n.CanChangeHero #HudppPlay { margin-bottom: 420px; }\n")
}

/// Замена строки в скрипте HUD++; если её там нет (пак обновился), установка останавливается с ошибкой.
fn swap(src: String, from: &str, to: &str) -> R<String> {
    if !src.contains(from) {
        return Err(format!("в скрипте HUD++ не нашлась строка «{from}»"));
    }
    Ok(src.replacen(from, to, 1))
}

/// Размеры цифр и «без анимации»: правила включаются классом на корне HUD, поэтому меняются прямо в игре.
fn damage_css() -> String {
    let rules = |prefix: &str, body: &str| {
        let sel: Vec<String> = ["bullet_damage_new", "ability_damage_new", "melee_damage_new", "pure_damage_new", "healing", "cumulative", "cumulative_final"]
            .iter().map(|c| format!("{prefix} .{c} .HudIndicatorContainer .HudIndicatorText")).collect();
        format!("\n{} {{ {body} }}", sel.join(", "))
    };
    let mut css: String = (30..=300).step_by(5).filter(|n| *n != 100).map(|n| rules(&format!(".HudppDS{n}"), &format!("ui-scale: {n}%;"))).collect();
    // длительность почти ноль: цвет сразу конечный, без «выпрыгивания»
    css += &rules(".HudppDmgStill", "animation-duration: 0.001s;");
    let totals = |tail: &str| [".WindowRoot.cumulative", ".WindowRoot.cumulative_final", ".cumulative .WindowRoot", ".cumulative_final .WindowRoot"]
        .map(|c| format!(".HudppDmgHits {c}{tail}")).join(", ");
    css += &format!("\n{} {{ width: 0px; height: 0px; overflow: clip; }}", totals(""));
    // лечение суммой остаётся, как у «скрытых»
    css += &format!("\n{} {{ width: 100px; height: 300px; overflow: squish; }}", totals(".healing"));
    css += "\n.HudppDmgStill .cumulative .HudIndicatorContainer, .HudppDmgStill .cumulative.emphasize .HudIndicatorContainer { animation-name: fade; animation-duration: 1.25s; }";
    css
}

/// Вкладка Damage в меню COMPLOCK: вид цифр (0 попадания, 1 суммой, 2 скрыты), размер и анимация.
fn damage_tab(files: &mut vpk::Files, mode: i32, size: i64, still: bool) -> R<()> {
    let mut script = |name: &str, f: &dyn Fn(String) -> R<String>| -> R<()> {
        let k = format!("panorama/scripts/{name}.vjs_c");
        let d = vres::edit_data(files.get(&k).ok_or_else(|| format!("в HUD++ нет {name}"))?, f)?;
        files.insert(k, d);
        Ok(())
    };
    script("hudpp_settings", &|s| {
        let s = swap(s, "var DEFAULTS = {", &format!("var DEFAULTS = {{\n    dmgMode: {mode}, dmgSize: {size}, dmgStill: {still},"))?;
        let s = swap(s, "var TOGGLES = {", "var TOGGLES = { dmgStill: \"HudppDmgStill\",")?;
        let s = swap(s, "var STEPS = {", "var STEPS = {\n    dmgMode: { min: 0, max: 2, step: 1 },\n    dmgSize: { min: 30, max: 300, step: 5 },")?;
        let s = swap(s, "function apply(h, s) {", r#"function damage(h, s) {
    if (!ok(h)) return;
    setClass(h, "HudppDmg", s.dmgMode !== 0);
    setClass(h, "HudppDmgHits", s.dmgMode === 0);
    for (var n = 30; n <= 300; n += 5) setClass(h, "HudppDS" + n, n !== 100 && n === s.dmgSize);
    setClass(h, "HudppDmgStill", !!s.dmgStill);
    $.DispatchEvent("CitadelConCommand", "citadel_damage_text_cumulative_mode " + (s.dmgMode === 2 ? 0 : 1));
  }

  function apply(h, s) {
    damage(h, s);"#)?;
        let s = swap(s, "function applyKey(h, s, k, old) {", "function applyKey(h, s, k, old) {\n    if (/^dmg/.test(k)) { damage(h, s); return; }")?;
        swap(s, "normalize: normalize,", "damage: damage, normalize: normalize,")
    })?;
    script("hudpp_hud", &|s| {
        let s = swap(s, "$.DispatchEvent(\"CitadelConCommand\", \"citadel_damage_text_cumulative_mode \" + S.damageMode);", "")?;
        swap(s, "var cur = S.session(root);", "var cur = S.session(root);\n  S.damage(root, cur || S.normalize(null));")
    })?;
    script("hudpp_menu", &|s| {
        let s = swap(s, "[\"xh\", \"Crosshair\"]]", "[\"xh\", \"Crosshair\"], [\"dmg\", \"Damage\"]]")?;
        let s = swap(s, "return t[0] === \"hud\" || ", "return t[0] === \"hud\" || t[0] === \"dmg\" || ")?;
        let s = swap(s, "var RESET = {", "var RESET = { dmg: \"Reset damage\",")?;
        let s = swap(s, "var t = xKey(k) ? ", "var t = /^dmg/.test(k) ? \"dmg\" : xKey(k) ? ")?;
        let s = swap(s, "xh: crosshairTab };", "xh: crosshairTab, dmg: damageTab };")?;
        swap(s, "function hudTab(parent) {", r#"function damageTab(parent) {
    var sec = section(parent, "Damage numbers");
    choiceRow(sec, { key: "dmgMode", title: "Numbers", options: [[{ dmgMode: 0 }, "Hits"], [{ dmgMode: 1 }, "Total"], [{ dmgMode: 2 }, "Hidden"]] });
    slideRow(sec, { key: "dmgSize", title: "Size", fmt: pct });
    toggleRow(sec, { key: "dmgStill", title: "No Animation", desc: "Numbers appear at once, without the pop." });
  }

  function hudTab(parent) {"#)
    })?;
    for (name, css) in [("hud_event_indicator", damage_css()), ("hudpp_menu", "\n.HudppTab_dmg .HudppBodyDmg { visibility: visible; }\n".into())] {
        let k = format!("panorama/styles/{name}.vcss_c");
        let d = style_patch(files.get(&k).ok_or_else(|| format!("в HUD++ нет стиля {name}"))?, &css)?;
        files.insert(k, d);
    }
    Ok(())
}

/// Русский язык меню COMPLOCK и переключатель RU/EN в шапке; выбор сохраняется вместе с настройками HUD++.
fn menu_ru(files: &mut vpk::Files, ru: bool) -> R<()> {
    let mut script = |name: &str, f: &dyn Fn(String) -> R<String>| -> R<()> {
        let k = format!("panorama/scripts/{name}.vjs_c");
        let d = vres::edit_data(files.get(&k).ok_or_else(|| format!("в HUD++ нет {name}"))?, f)?;
        files.insert(k, d);
        Ok(())
    };
    script("hudpp_settings", &|s| {
        let s = swap(s, "var DEFAULTS = {", &format!("var DEFAULTS = {{\n    uiLang: {},", ru as u8))?;
        swap(s, "var STEPS = {", "var STEPS = {\n    uiLang: { min: 0, max: 1, step: 1 },")
    })?;
    script("hudpp_menu", &|s| {
        let s = swap(s, "function label(parent, cl, text) {", &format!("{MENU_RU}\n  function label(parent, cl, text) {{"))?;
        let s = swap(s, "l.text = text;", "if (RU[text]) words.push([l, text]);\n    l.text = TR(text);")?;
        let s = swap(s, "status.text = text;", "status.text = TR(text);")?;
        let s = swap(s, "String(text).replace(", "String(TR(text)).replace(")?;
        let s = swap(s, "var t = undo ? \"Undo\" : RESET[scope()];", "var t = TR(undo ? \"Undo\" : RESET[scope()]);")?;
        // язык не относится ни к одной вкладке: «Сбросить» его не трогает
        let s = swap(s, "if (key !== \"v\" && key !== \"t\") {", "if (key !== \"v\" && key !== \"t\" && key !== \"uiLang\") {")?;
        let s = swap(s, "\"Classic\"]", "\"Vanilla\"]")?;
        let s = swap(s, "\"Detailed\"]", "\"Simple\"]")?;
        let s = swap(s, "var closeButton = button(", "langSwitch(head);\n    var closeButton = button(")?;
        let s = swap(s, "TITLE = \"COMPLOCK\"", "TITLE = \"VASU+\"")?;
        swap(s, "function label(parent, cl, text) {", "$.Schedule(0.1, function () {\n    var opener = $.GetContextPanel().FindChildTraverse(\"HudppMenuButton\");\n    if (opener && opener.GetChild(0)) opener.GetChild(0).text = \"VASU+\";\n  });\n\n  function label(parent, cl, text) {")
    })?;
    let k = "panorama/styles/hudpp_menu.vcss_c";
    let d = style_patch(files.get(k).ok_or("в HUD++ нет стиля hudpp_menu")?, "
.HudppLang { width: 76px; height: 28px; vertical-align: center; margin-right: 8px; }
.HudppRu .HudppTab { padding: 9px 9px 7px 9px; }
.HudppRu .HudppTabLabel { font-size: 14px; letter-spacing: 0px; }
.HudppRu .HudppSlideTitle { width: 118px; font-size: 14px; }
.HudppRu .HudppChoiceLabel { font-size: 13px; }
")?;
    files.insert(k.into(), d);
    Ok(())
}

/// Размер чисел патронов (слева текущие, справа магазин): ползунки в той же вкладке Damage.
/// Не во вкладке прицела: там HUD++ прячет патроны на время настройки.
fn ammo_size(files: &mut vpk::Files, theme: bool) -> R<()> {
    let mut script = |name: &str, f: &dyn Fn(String) -> R<String>| -> R<()> {
        let k = format!("panorama/scripts/{name}.vjs_c");
        let d = vres::edit_data(files.get(&k).ok_or_else(|| format!("в HUD++ нет {name}"))?, f)?;
        files.insert(k, d);
        Ok(())
    };
    script("hudpp_settings", &|s| {
        let s = swap(s, "var DEFAULTS = {", "var DEFAULTS = {\n    ammoCur: 100, ammoMax: 100,")?;
        swap(s, "var STEPS = {", "var STEPS = {\n    ammoCur: { min: 50, max: 250, step: 10, cls: \"HudppAC\" },\n    ammoMax: { min: 50, max: 250, step: 10, cls: \"HudppAM\" },")
    })?;
    script("hudpp_menu", &|s| {
        let s = swap(s, "var t = /^dmg/.test(k) ? ", "var t = /^(dmg|ammo)/.test(k) ? ")?;
        swap(s, "function hudTab(parent) {", "var damageOnly = damageTab;\n  damageTab = function (parent) {\n    damageOnly(parent);\n    var sec = section(parent, \"Ammo\");\n    slideRow(sec, { key: \"ammoCur\", title: \"Current\", fmt: pct });\n    slideRow(sec, { key: \"ammoMax\", title: \"Magazine\", fmt: pct });\n  };\n\n  function hudTab(parent) {")
    })?;
    // исходные размеры шрифта и ширины: у розовой темы они крупнее, чем в игре
    let (cur, cur_w, max, max_w) = if theme { (30, 60, 22, 70) } else { (16, 32, 16, 50) };
    let css: String = (50..=250).step_by(10).filter(|n| *n != 100).map(|n| {
        format!("\n.HudppAC{n} .weapon_ammo {{ font-size: {}px; width: {}px; }}\n.HudppAM{n} .weapon_ammo_max {{ font-size: {}px; width: {}px; }}", cur * n / 100, cur_w * n / 100, max * n / 100, max_w * n / 100)
    }).collect();
    let k = "panorama/styles/ability_hud_elements/element_gun.vcss_c";
    let d = style_patch(files.get(k).ok_or("в HUD++ нет стиля element_gun")?, &css)?;
    files.insert(k.into(), d);
    Ok(())
}

const MENU_RU: &str = r##"var RU = {
    "Combat": "Бой", "Top Bar": "Верхняя панель", "Stats": "Статы", "Style": "Вид", "Damage numbers": "Числа урона",
    "Passive Items Under Crosshair": "Пассивки под прицелом", "Passive item cooldowns below the crosshair.": "Перезарядка пассивных предметов под прицелом.",
    "Active Items In Passive Row": "Активки в ряду пассивок", "Also shows active items in the passive item row.": "Показывает в этом ряду и активные предметы.",
    "Ability Bars": "Полосы способностей", "Plain cast and channel bars instead of the animated text.": "Простые полосы применения вместо анимированного текста.",
    "Bar Style": "Стиль", "Vanilla": "Ванилла", "Simple": "Упрощённый", "Minimal": "Минимальный",
    "Fade Missing Heroes": "Затемнять пропавших", "Heroes not seen on the map fade in the top bar.": "Герои, которых не видно на карте, тускнеют наверху.",
    "Rift Timer": "Таймер разлома", "Unstable Rift spawn time under the enemy score.": "Время появления разлома под счётом врага.",
    "Player Names": "Имена игроков", "Player names over the hero portraits.": "Имена игроков над портретами героев.",
    "Purchase Popups": "Покупки игроков", "Items a player just bought, under their portrait.": "Только что купленные предметы под портретом.",
    "Hide Stats Always": "Всегда скрывать статы", "Never shows the stat gauges on the left, not even in the shop or on the scoreboard.": "Шкалы статов слева не показываются даже в магазине и таблице.",
    "Opacity": "Прозрачность", "Background": "Фон", "Size": "Размер", "Right margin": "Отступ справа", "Bottom margin": "Отступ снизу",
    "Hero Health": "Здоровье героев", "Health of the other heroes as a bar on their minimap icons.": "Здоровье других героев полоской на значках миникарты.",
    "Ult Status": "Готовность ульты", "A dot on the minimap icons of the other heroes: white when their ult is ready, black when it is not.": "Точка на значке героя: белая, если ульта готова, чёрная, если нет.",
    "Ally Health Color": "Цвет союзников", "Enemy Health Color": "Цвет врагов",
    "Custom Crosshair": "Свой прицел", "HUD++ crosshair and hit markers. Off shows the crosshair of the game, as set in its Settings.": "Прицел и отметки HUD++. Если выключить, будет прицел из настроек игры.",
    "Duration": "Длительность", "Length": "Длина", "Width": "Толщина", "Gap": "Зазор", "Scale": "Масштаб", "Border": "Обводка", "Border opacity": "Альфа обводки",
    "Headshot glow": "Свечение в голову", "Red glow around the lines on a headshot.": "Красное свечение линий при попадании в голову.",
    "Hit flash": "Вспышка прицела", "The crosshair flashes in the hit color on a hit.": "Прицел вспыхивает цветом попадания.",
    "Hit marker lines": "Линии попадания", "Marks around the crosshair on a hit.": "Отметки вокруг прицела при попадании.",
    "Body shot": "В тело", "Head shot": "В голову", "Headshot": "В голову", "Color": "Цвет",
    "White": "Белый", "Red": "Красный", "Orange": "Оранжевый", "Yellow": "Жёлтый", "Green": "Зелёный", "Cyan": "Голубой", "Magenta": "Пурпурный", "Pink": "Розовый",
    "Crosshair": "Прицел", "Hit markers": "Попадания", "Minimap": "Миникарта", "Damage": "Урон",
    "Reset HUD": "Сбросить HUD", "Reset minimap": "Сбросить миникарту", "Reset crosshair": "Сбросить прицел", "Reset hit markers": "Сбросить отметки", "Reset damage": "Сбросить урон",
    "Undo": "Отменить", "Reset": "Сброс", "Back to the game": "Вернуться в игру", "Close the color bar": "Закрыть палитру", "Any color: opens the color bar": "Любой цвет: открыть палитру", "By": "Авторы",
    "Colors": "Цвета", "Health frame": "Рамка здоровья", "Health fill": "Заливка здоровья", "Killstreak": "Килстрик", "Status icons": "Значки статуса", "Reload ring": "Кольцо перезарядки", "Damage numbers": "Числа урона", "Soul drops": "Души (выпадение)", "Sinner": "Sinner и нейтралы","Reset colors": "Сбросить цвета", "Abilities": "Способности", "Stamina": "Стамина", "Upgrades": "Прокачка",
    "Ammo": "Патроны", "Current": "Текущие", "Magazine": "Магазин",
    "Field of view": "Угол обзора", "Presets": "Пресеты", "Default": "Стандарт", "Standard": "Стандарт", "Vindicta ult zoom": "Зум ульты Виндикты", "Zoom": "Зум", "Reset camera": "Сбросить камеру",
    "Numbers": "Цифры", "Hits": "Попадания", "Total": "Суммой", "Hidden": "Скрыты", "No Animation": "Без анимации", "Numbers appear at once, without the pop.": "Цифры появляются сразу, без эффекта.",
    "Not saved": "Не сохранено", "Saved": "Сохранено", "Saving...": "Сохраняю...", "Not saved yet": "Пока не сохранено", "Not loaded": "Не загружено", "Kept until the game closes": "До выхода из игры",
    "Not saved, kept until the game closes": "Не сохранено, действует до выхода из игры",
    "The saved settings are still loading: changes are kept and saved once they are here": "Настройки ещё загружаются: изменения сохранятся после загрузки"
  };
  var words = [];
  function TR(t) {
    if (!s || s.uiLang !== 1 || !t) return t;
    if (RU[t]) return RU[t];
    return String(t).replace(/^Needs (.*)$/, function (m, a) { return "Нужно: " + (RU[a] || a); })
      .replace(/^Reset to /, "Сбросить до ")
      .replace(/^Not saved \((.*)\), kept until the game closes$/, "Не сохранено ($1), действует до выхода из игры")
      .replace(/^Saved settings not loaded \((.*)\):.*$/, "Настройки не загружены ($1): изменения сохранятся после загрузки");
  }
  function translate() {
    words.forEach(function (w) { if (ok(w[0])) w[0].text = TR(w[1]); });
    if (ok(status) && statusKey) status.text = TR(statusKey.split("|")[1]);
    resetText = "";
    syncReset();
    cls(panel, "HudppRu", s.uiLang === 1);
  }
  function langSwitch(parent) {
    var b = segment(parent, "HudppLang", [[1, "RU"], [0, "EN"]], function (v) { set("uiLang", v); });
    ui.uiLang = { sync: function () { cls(b[1], "HudppSelected", s.uiLang === 1); cls(b[0], "HudppSelected", s.uiLang === 0); translate(); } };
  }
"##;

fn style_patch(data: &[u8], css: &str) -> R<Vec<u8>> {
    let mut bl = vres::blocks(data);
    let d = &mut bl.iter_mut().find(|(k, _)| k == "DATA").ok_or("в стиле нет блока DATA")?.1;
    // DATA стиля: crc32 текста, u16 число картинок (здесь 0), текст
    if d.len() < 6 || d[4..6] != [0, 0] {
        return Err("неожиданный заголовок стиля".into());
    }
    d.extend_from_slice(css.as_bytes());
    let crc = crc32fast::hash(&d[6..]);
    d[..4].copy_from_slice(&crc.to_le_bytes());
    Ok(vres::container(data, &bl))
}

/// Розовая тема для очков прокачки: плашки цены, полоска над способностями, счётчик очков. В игре они зелёные.
const PINK: [(&str, &str); 3] = [
    ("citadel_hud_ability_upgrade_pips", "
@keyframes 'IconClickable' { 0% { wash-color: #ff9ec080; } 50% { wash-color: #ff9ec0; } 100% { wash-color: #ff9ec080; } }
@keyframes 'IconHover' { 0% { wash-color: #ff9ec0; } 100% { wash-color: #ff9ec0; } }
.hasAbilityUpgrade.abilityUpgradeContainer, .isReadOnly .hasAbilityUpgrade.abilityUpgradeContainer, .isReadOnly .hasAbilityUpgrade.abilityUpgradeContainer:hover, .isReadOnly .abilityUpgradeContainer { background-color: #7a3f55; }
"),
    ("hud_abilities", "
#hud_signature:hover .hud_abilities, .gScoreboardOpen:not(.gShopOpen) #hud_signature .hud_abilities, .gDetailView #hud_signature .hud_abilities { border-top: 6px solid #ff9ec0; }
"),
    ("hud", "
.APCurrencyIcon { wash-color: #ff9ec0; }
.APCurrencyAmount { color: #ff9ec0; }
#hudAPInfinite { wash-color: #ff9ec0cc; }
.unlockMessage, .upgradeMessage { background-color: #c2457a; }
@keyframes 'unlockAvailable' { 0% { pre-transform-scale2d: 1.2; background-color: #ff9ec0; } 50% { pre-transform-scale2d: 1; background-color: #c2457a; } 100% { pre-transform-scale2d: 1.2; background-color: #ff9ec0; } }
"),
];

fn pink_points(files: &mut vpk::Files, game_pak: &str) {
    let names: Vec<String> = PINK.iter().map(|(n, _)| format!("panorama/styles/{n}.vcss_c")).collect();
    let game = vpk::read_game(game_pak, &names.iter().map(String::as_str).collect::<Vec<_>>()).unwrap_or_default();
    for (k, (_, css)) in names.into_iter().zip(PINK) {
        // косметика: если игра изменила формат стиля, остаётся её цвет, а не ошибка «Применить»
        if let Some(d) = files.get(&k).or_else(|| game.get(&k)).and_then(|d| no_images(d).and_then(|d| style_patch(&d, css).ok())) {
            files.insert(k, d);
        }
    }
}

/// Починка HUD, магазина и быстрой покупки для 4:3 и 5:4: правила под классы HudCompactAspect и HudAspect5x4, которые ставит движок.
/// Стили взяты из мода Hemlock (GameBanana 750355). На других пропорциях правила не срабатывают.
fn aspect_fix(files: &mut vpk::Files, game_pak: &str) {
    let fixes = [
        ("hud", include_str!("aspect/hud.css")),
        ("hud_quickbuy", include_str!("aspect/quickbuy.css")),
        ("citadel_hud_hero_shop", include_str!("aspect/shop.css")),
    ];
    let names: Vec<String> = fixes.iter().map(|(n, _)| format!("panorama/styles/{n}.vcss_c")).collect();
    let game = vpk::read_game(game_pak, &names.iter().map(String::as_str).collect::<Vec<_>>()).unwrap_or_default();
    for (k, (_, css)) in names.into_iter().zip(fixes) {
        // косметика, как в pink_points: при смене формата стиля остаётся стиль игры
        if let Some(d) = files.get(&k).or_else(|| game.get(&k)).and_then(|d| no_images(d).and_then(|d| style_patch(&d, &format!("\n{css}\n")).ok())) {
            files.insert(k, d);
        }
    }
}

const HP_STYLE: &str = "panorama/styles/unit_status_v2.vcss_c";
/// Число HP над врагом вместо имени, как в облегчённых полосках jcStani (его правила). Свой только translateY: стандартная полоса стоит
/// в самом верху блока здоровья (его опущена на 25.77), поэтому число поднято над блоком, туда, где было имя.
const HP_NUMBERS: &str = "
.player #UnitStatus, .player #InfoHealthContainer, .player #UnitHealthbarsContainer { overflow: noclip; }
.player #UnitHealthbarValue { visibility: visible; opacity: 1; transition-property: none; transition-delay: 0s; margin: 7.73px 0px 0px 6.07px; padding: 0px; horizontal-align: center; vertical-align: top; text-align: center; font-family: numericBlock; font-weight: bold; font-size: 15px; text-shadow: 0px 0px 1px 4.0 #000000; color: #FFFFFF; wash-color: #FFFFFF; ui-scale: 100%; transform: translateX(-8.95px) translateY(-22px); }
.player.enemy #UnitHealthbarValue, .player .enemy #UnitHealthbarValue, .enemy .player #UnitHealthbarValue { color: #FFFFFF; wash-color: #FFFFFF; }
.player.friend #UnitHealthbarValue, .player .friend #UnitHealthbarValue, .friend .player #UnitHealthbarValue { visibility: collapse; }
.player.enemy #name, .player .enemy #name, .enemy .player #name { visibility: collapse; }
.GameStatePreGame.player #name { visibility: visible; }
.GameStatePreGame.player.HideName #name { visibility: collapse; }
";

/// Прямоугольная маска из lib и, если numbers, стиль из самой игры с числом HP.
fn rect_bar(mask: &str, game_pak: &str, numbers: bool) -> R<vpk::Files> {
    let mut files = vpk::read(mask)?;
    if numbers {
        let game = vpk::read_game(game_pak, &[HP_STYLE]).unwrap_or_default();
        // косметика, как в pink_points: при смене формата стиля остаётся только полоска
        if let Some(d) = game.get(HP_STYLE).and_then(|d| no_images(d).and_then(|d| style_patch(&d, HP_NUMBERS).ok())) {
            files.insert(HP_STYLE.into(), d);
        }
    }
    Ok(files)
}

/// У стилей из самой игры перед текстом список картинок (путь\0, 8 байт); style_patch ждёт пустой.
fn no_images(data: &[u8]) -> Option<Vec<u8>> {
    let mut bl = vres::blocks(data);
    let d = &mut bl.iter_mut().find(|(k, _)| k == "DATA")?.1;
    let mut p = 6;
    for _ in 0..u16::from_le_bytes([*d.get(4)?, *d.get(5)?]) {
        p += d.get(p..)?.iter().position(|&c| c == 0)? + 9;
    }
    d.get(p..)?;
    d.drain(6..p);
    d[4..6].fill(0);
    Some(vres::container(data, &bl))
}

const PINK_HEX: &str = "#ff9ec0";
/// Оттенки розовой темы, как они записаны в стилях: основной, средний, тусклый, фон, самый тёмный.
const SHADES: [&str; 5] = ["ff9ec0", "c2457a", "7a3f55", "35101f", "1a070f"];

fn rgb(s: &str) -> [u8; 3] {
    let s = s.trim_start_matches('#');
    let n = u32::from_str_radix(if s.len() == 6 { s } else { &PINK_HEX[1..] }, 16).unwrap_or(0xff9ec0);
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

/// Заменяет розовые оттенки на оттенки выбранного цвета; сам розовый остаётся как был.
fn tint(css: &str, c: [u8; 3]) -> String {
    if c == rgb(PINK_HEX) {
        return css.into();
    }
    SHADES.iter().zip([100u32, 70, 48, 22, 10]).fold(css.to_string(), |css, (old, pct)| {
        let [r, g, b] = c.map(|v| v as u32 * pct / 100);
        css.replace(&format!("#{old}"), &format!("#{r:02x}{g:02x}{b:02x}"))
    })
}

/// Цвета темы: настройка в VASU+, класс и ключ в меню игры, название строки, стили.
const THEME_COLORS: [(&str, &str, &str, &str, &[&str]); 4] = [
    ("theme.abil", "HudppCA", "colAbil", "Abilities", &["hud_ability_icon", "hud_ability_icon_active", "hud_ability_icon_passive"]),
    ("theme.stam", "HudppCS", "colStam", "Stamina", &["ability_hud_elements/element_charges"]),
    ("theme.ammo", "HudppCM", "colAmmo", "Ammo", &["ability_hud_elements/element_gun"]),
    ("theme.points", "HudppCP", "colPts", "Upgrades", &["citadel_hud_ability_upgrade_pips", "hud_abilities", "hud"]),
];

/// Перекрашивает файлы розовой темы в выбранные в VASU+ цвета.
fn paint(files: &mut vpk::Files, cols: &[[u8; 3]; 4]) -> R<()> {
    for ((.., styles), c) in THEME_COLORS.iter().zip(cols) {
        for name in *styles {
            let k = format!("panorama/styles/{name}.vcss_c");
            if let Some(d) = files.get(&k) {
                let d = &no_images(d).ok_or_else(|| format!("не разобрал стиль {k}"))?;
                let mut bl = vres::blocks(d);
                let data = &mut bl.iter_mut().find(|(k, _)| k == "DATA").ok_or("в стиле нет блока DATA")?.1;
                let text = tint(std::str::from_utf8(data.get(6..).ok_or("пустой стиль")?).map_err(|e| format!("{k}: {e}"))?, *c);
                data.truncate(6);
                data.extend_from_slice(text.as_bytes());
                let crc = crc32fast::hash(&data[6..]);
                data[..4].copy_from_slice(&crc.to_le_bytes());
                let d = vres::container(d, &bl);
                files.insert(k, d);
            }
        }
    }
    Ok(())
}

/// Та же шкала, что у палитры в меню HUD++ (BAR): чёрный, радуга, белый.
fn bar_color(t: f32) -> [u8; 3] {
    const BAR: [(f32, [f32; 3]); 9] = [(0.0, [0., 0., 0.]), (0.08, [255., 0., 0.]), (0.22, [255., 255., 0.]), (0.36, [0., 255., 0.]), (0.5, [0., 255., 255.]),
        (0.64, [0., 0., 255.]), (0.78, [255., 0., 255.]), (0.92, [255., 0., 0.]), (1.0, [255., 255., 255.])];
    let i = (1..BAR.len() - 1).find(|&i| t <= BAR[i].0).unwrap_or(BAR.len() - 1);
    let (a, b) = (BAR[i - 1], BAR[i]);
    let f = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    [0, 1, 2].map(|c| (a.1[c] + (b.1[c] - a.1[c]) * f).round() as u8)
}

/// Номера цветов в меню игры: 0..50 это полоса bar_color, дальше 12 тонов по 4 яркости по 6 насыщенностей (colOf в menu_colors.js).
const COLOR_MAX: u32 = 50 + 12 * 24;

/// Квадратики палитры (номера color_of), два ряда по 15; -1 = как было.
pub const SWATCHES: [i32; 30] = [-1, 51, 63, 56, 80, 104, 128, 152, 176, 200, 224, 248, 272, 296, 320, 69, 57, 62, 53, 77, 101, 125, 149, 173, 197, 221, 245, 269, 293, 317];

pub fn color_of(n: u32) -> [u8; 3] {
    if n <= 50 {
        return bar_color(n as f32 / 50.0);
    }
    let i = n - 51;
    let (h, s, v) = ((i / 24 * 30) as f32, (i % 6) as f32 / 5.0, [1.0, 0.75, 0.55, 0.35][(i % 24 / 6) as usize]);
    [5.0, 3.0, 1.0].map(|o: f32| {
        let k = (o + h / 60.0) % 6.0;
        (255.0 * (v - v * s * k.min(4.0 - k).clamp(0.0, 1.0))).round() as u8
    })
}

/// Правила одной группы цвета под классом на корне HUD: меню игры включает их без перезапуска.
fn live_css(group: usize, n: u32) -> String {
    let p = format!(".{}{n}", THEME_COLORS[group].1);
    let rules: &[(&str, &str)] = match group {
        0 => &[("#hud_signature .ability_bg, #hud_signature .ability_ring", "wash-color: #35101f;"),
               ("#hud_signature .ability_image, #hud_signature .image_container .ability_image, #hud_signature .ability_key_container", "wash-color: #ff9ec0;"),
               ("#hud_signature .ability_upgradable .ability_bg", "wash-color: #c2457a;"),
               ("#hud_signature .cooling_down .ability_bg", "wash-color: #1a070f;"),
               ("#hud_signature .cooling_down .ability_image, #hud_signature .ability_not_ready .ability_image", "wash-color: #7a3f55;"),
               ("#hud_signature .active .ability_bg, #hud_signature .channeling .ability_bg", "wash-color: #ff9ec0;"),
               ("#hud_signature .active .ability_image, #hud_signature .channeling .ability_image", "wash-color: #35101f;")],
        1 => &[(".charge_fg", "border-color: #ff9ec0;")],
        2 => &[(".weapon_ammo", "color: #ff9ec0;"), (".weapon_ammo_max", "color: #ff9ec099;"), ("#clip_progress_bar, #clip_bullet.bullet_present", "border-color: #ff9ec0;")],
        _ => &[(".hasAbilityUpgrade.abilityUpgradeContainer, .isReadOnly .abilityUpgradeContainer", "background-color: #7a3f55;"),
               ("#hud_signature:hover .hud_abilities, .gScoreboardOpen #hud_signature .hud_abilities, .gDetailView #hud_signature .hud_abilities", "border-top: 6px solid #ff9ec0;"),
               (".APCurrencyIcon, #hudAPInfinite", "wash-color: #ff9ec0;"),
               (".APCurrencyAmount", "color: #ff9ec0;"),
               (".unlockMessage, .upgradeMessage", "background-color: #c2457a;")],
    };
    let mut css: String = rules.iter().map(|(sel, body)| {
        let sel: Vec<String> = sel.split(',').map(|s| format!("{p} {}", s.trim())).collect();
        format!("\n{} {{ {body} }}", sel.join(", "))
    }).collect();
    if group == 3 {
        // мигание плашки задано анимацией, поэтому у каждого цвета своя
        css += &format!("\n@keyframes 'VasuPts{n}' {{ 0% {{ wash-color: #ff9ec080; }} 50% {{ wash-color: #ff9ec0; }} 100% {{ wash-color: #ff9ec080; }} }}\n{p} .canAffordUpgrade .upgradeReadyFlash, {p} .ability_upgrade_available:hover .canAffordUpgrade .upgradeReadyFlash {{ animation-name: VasuPts{n}; }}");
    }
    tint(&css, color_of(n))
}

/// Своя полоска здоровья: класс и ключ в меню, строка, цвет игры для образца.
/// Здоровье, килстрик (огонь у портрета), значки статуса под прицелом и кольцо перезарядки: у всех шкала цвета 0-50 и -1 = как в игре.
const HP_COLORS: [(&str, &str, &str, &str); 5] = [("HudppHF", "colHpF", "Health frame", "#142304"), ("HudppHL", "colHpL", "Health fill", "#FFEFD7"),
    ("HudppKS", "colKs", "Killstreak", "#F69431"), ("HudppSI", "colSi", "Status icons", "#FFFFFF"), ("HudppRL", "colRl", "Reload ring", "#FFFFFF")];

/// Верхняя панель, души и колба уровня внизу слева: класс и ключ в меню, строка, цвет игры для образца, стиль и правила ({c} = цвет).
const STAT_COLORS: [(&str, &str, &str, &str, &str, &[(&str, &str)]); 6] = [
    ("HudppT1", "colT1", "Left team plates", "#D4860B", "citadel_hud_top_bar", &[(".team1 CitadelHudTopBarPlayer:not(.KillStreak) .SoulsValueContainer", "background-color: {c};"), (".team1 .ScoreBG", "wash-color: {c};")]),
    ("HudppT2", "colT2", "Right team plates", "#4D75C3", "citadel_hud_top_bar", &[(".team2 CitadelHudTopBarPlayer:not(.KillStreak) .SoulsValueContainer", "background-color: {c};"), (".team2 .ScoreBG", "wash-color: {c};")]),
    ("HudppSO", "colSo", "Souls counter", "#99FFD6", "hud_gold_and_ap_container", &[("#hudGoldContainer .CurrencyLabel", "color: {c};"), ("#hudCurGoldIcon", "wash-color: {c};")]),
    ("HudppLV", "colLv", "Level jar", "#99FFD6", "citadel_hud_player_level", &[("#SoulsFrame", "wash-color: {c};"), ("#SoulsFill", "wash-color: {c}; opacity: 0.8;")]),
    ("HudppB1", "colB1", "Left team portraits", "#D4860B", "citadel_hud_top_bar", &[(".team1 CitadelHudTopBarPlayer:not(.Dead) .HeroContentsCoinBackground", "wash-color: {c}; brightness: 1.2;"), (".team1 .HeroContentsCoinInnerBorder", "wash-color: {c};"), (".team1 CitadelHudTopBarPlayer:not(.healthLow) CitadelHeroBadge.TopBar .HeroImageBackground", "background-color: {c};")]),
    ("HudppB2", "colB2", "Right team portraits", "#4D75C3", "citadel_hud_top_bar", &[(".team2 CitadelHudTopBarPlayer:not(.Dead) .HeroContentsCoinBackground", "wash-color: {c}; brightness: 1.2;"), (".team2 .HeroContentsCoinInnerBorder", "wash-color: {c};"), (".team2 CitadelHudTopBarPlayer:not(.healthLow) CitadelHeroBadge.TopBar .HeroImageBackground", "background-color: {c};")]),
];

/// Номера цветов, для которых нужны стили.
fn levels() -> impl Iterator<Item = u32> {
    (0..=50).chain(SWATCHES.iter().filter_map(|&n| u32::try_from(n).ok().filter(|n| *n > 50)))
}

/// app: цвета из VASU+ по порядку STAT_COLORS. Они без класса (перебивают игру), выбор в меню игры с классом перебивает их.
fn stat_css(style: &str, app: &[Option<[u8; 3]>; 6]) -> String {
    let mut css = String::new();
    let mut rule = |prefix: String, c: [u8; 3], rules: &[(&str, &str)]| {
        for (sel, body) in rules {
            css += &format!("\n{prefix}{sel} {{ {} }}", body.replace("{c}", &format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])));
        }
    };
    for (s, c) in STAT_COLORS.iter().zip(app).filter(|(s, _)| s.4 == style) {
        if let Some(c) = c {
            rule(String::new(), *c, s.5);
        }
    }
    for n in levels() {
        for s in STAT_COLORS.iter().filter(|s| s.4 == style) {
            rule(format!(".{}{n} ", s.0), color_of(n), s.5);
        }
    }
    css
}

/// Килстрик, значки парирования/прыжка/рывка и кольцо перезарядки. Огонь поворачивается по оттенку (у игры он зелёный: красный = 202°), серый и белый обесцвечиваются.
fn extra_css() -> String {
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    levels().map(|n| {
        let c @ [r, g, b] = color_of(n);
        let mix = |k: f32| hex(c.map(|v| (v as f32 + (255.0 - v as f32) * k).round() as u8));
        let (mx, mn) = (r.max(g).max(b) as f32, r.min(g).min(b) as f32);
        let [fr, fg, fb] = c.map(|v| v as f32);
        let flame = if mx - mn < 40.0 {
            format!("saturation: 0; brightness: {:.2};", 0.3 + 1.2 * mx / 255.0)
        } else {
            let d = mx - mn;
            let h = if mx == fr { ((fg - fb) / d).rem_euclid(6.0) } else if mx == fg { (fb - fr) / d + 2.0 } else { (fr - fg) / d + 4.0 } * 60.0;
            format!("hue-rotation: {}deg;", (h + 202.0).round() as i32 % 360)
        };
        let (k, si, rl, h, coin) = (format!(".HudppKS{n}"), format!(".HudppSI{n}"), format!(".HudppRL{n}"), hex(c), mix(0.4));
        let who = ["LocalPlayer", "SpectatorTarget", "IsInLocalPlayerLane"].map(|w| format!("{k} CitadelHudTopBarPlayer.KillStreak.{w}:not(.Dead) .HeroContentsCoinBackground")).join(", ");
        format!("\n{k} #KillStreakParticlePanel {{ {flame} }}\n{who} {{ wash-color: {coin}; }}\n{k} CitadelHudTopBarPlayer.KillStreak .SoulsValueContainer {{ background-color: {}; }}\n{k} #KillStreakText .KillStreakNum, {k} #KillStreakText .KillStreakLabel {{ color: {h}; }}\n{si} #gun_data #parry_unavailable, {si} #air_jumps.depleted .air_move_icon--jump, {si} #air_dashes.depleted .air_move_icon--dash {{ wash-color: {h}; }}\n{rl} .reloading #attack_delayed_progress_bar {{ border-color: {h}; }}\n{rl} #attackDelayedReloading {{ wash-color: {h}; }}", mix(0.55))
    }).collect()
}

/// Рамка (с плашкой у числа) и заливка. Мало HP: рамка остаётся красной, как в игре.
fn hp_css() -> String {
    levels().map(|n| {
        let [r, g, b] = color_of(n);
        let (f, l) = (format!(".HudppHF{n}"), format!(".HudppHL{n}"));
        format!("\n{f} #health_bar_frame, {f} .healthBacker {{ wash-color: #{r:02x}{g:02x}{b:02x}; }}\n{f} .healthLow #health_bar_frame {{ wash-color: #cc340a; }}\n{l} #health_bar .ProgressBarLeft {{ background-image: none; background-color: #{r:02x}{g:02x}{b:02x}; }}")
    }).collect()
}

/// Окно HUD++ шире и крупнее: в оригинале 400px и подписи 11-16px, читать тяжело. Дописывается в конец, поэтому перебивает.
const BIG_MENU: &str = "
#HudppPanel { width: 540px; }
.HudppTabLabel, .HudppRu .HudppTabLabel { font-size: 15px; }
.HudppSectionTitle { font-size: 16px; }
.HudppRow { height: 42px; }
.HudppRowTitle { font-size: 20px; }
.HudppSlideTitle { width: 140px; font-size: 19px; }
.HudppRu .HudppSlideTitle { width: 170px; font-size: 18px; }
.HudppSlideValue { max-width: 72px; font-size: 19px; }
.HudppSlideReset { font-size: 14px; }
.HudppChoiceLabel, .HudppRu .HudppChoiceLabel, .HudppSegLabel { font-size: 17px; }
.HudppColorTitle { width: 180px; font-size: 18px; }
.HudppChip { width: 30px; height: 30px; }
.HudppStatus { font-size: 16px; }
.HudppTextButton { width: 210px; height: 34px; }
.HudppTextButtonLabel { font-size: 17px; }
.HudppDrawer.HudppDrawerOpen { height: 46px; }
.VasuSwatches { width: 100%; flow-children: right; padding: 4px 8px 4px 12px; }
.VasuSwatchTitle { width: fill-parent-flow( 1.0 ); vertical-align: center; }
.VasuGrid { flow-children: down; }
.VasuLine { flow-children: right; }
.VasuChip { width: 20px; height: 20px; padding: 1px; border-radius: 5px; border: 2px solid #00000000; }
.VasuChip:hover { brightness: 1.25; }
.VasuChip.VasuSel { border: 2px solid #ffffff; }
.VasuChipColor { width: 100%; height: 100%; border-radius: 3px; }
.VasuGhost { border: 2px solid #5FE69E; border-radius: 8px; background-color: #0B0B0966; }
";

/// Вкладка «Цвета» в меню игры. -1 (по умолчанию) = цвет, выбранный в VASU+, у здоровья цвет игры.
/// cols = None: тема выключена, на вкладке только здоровье. Стилей здоровья в HUD++ нет, они берутся из игры.
fn colors_tab(files: &mut vpk::Files, cols: Option<&[[u8; 3]; 4]>, stat: &[Option<[u8; 3]>; 6], game_pak: &str) -> R<()> {
    let names = ["panorama/styles/hud_health.vcss_c", "panorama/styles/hud_health_container.vcss_c", "panorama/styles/hud.vcss_c"];
    let game = vpk::read_game(game_pak, &names).unwrap_or_default();
    let (hp, extra) = (hp_css(), extra_css());
    for (k, css) in names.into_iter().zip([&hp, &hp, &extra]) {
        // косметика: если игра изменила формат стиля, остаётся её цвет, а не ошибка «Применить»
        if let Some(d) = files.get(k).or_else(|| game.get(k)).and_then(|d| no_images(d).and_then(|d| style_patch(&d, css).ok())) {
            files.insert(k.into(), d);
        }
    }
    let styles = ["citadel_hud_top_bar", "hud_gold_and_ap_container", "citadel_hud_player_level"];
    let names = styles.map(|n| format!("panorama/styles/{n}.vcss_c"));
    let game = vpk::read_game(game_pak, &names.each_ref().map(String::as_str)).unwrap_or_default();
    for (k, style) in names.iter().zip(styles) {
        if let Some(d) = files.get(k).or_else(|| game.get(k)).and_then(|d| no_images(d).and_then(|d| style_patch(&d, &stat_css(style, stat)).ok())) {
            files.insert(k.clone(), d);
        }
    }
    let theme: &[_] = if cols.is_some() { &THEME_COLORS } else { &[] };
    let keys = || theme.iter().map(|c| (c.2, c.1, c.3)).chain(HP_COLORS.iter().map(|c| (c.1, c.0, c.2))).chain(STAT_COLORS.iter().map(|c| (c.1, c.0, c.2)));
    let mut script = |name: &str, f: &dyn Fn(String) -> R<String>| -> R<()> {
        let k = format!("panorama/scripts/{name}.vjs_c");
        let d = vres::edit_data(files.get(&k).ok_or_else(|| format!("в HUD++ нет {name}"))?, f)?;
        files.insert(k, d);
        Ok(())
    };
    script("hudpp_settings", &|s| {
        let defs: String = keys().map(|c| format!(" {}: -1,", c.0)).collect();
        let steps: String = keys().map(|c| format!("\n    {}: {{ min: -1, max: {COLOR_MAX}, step: 1, cls: \"{}\" }},", c.0, c.1)).collect();
        let s = swap(s, "var DEFAULTS = {", &format!("var DEFAULTS = {{\n   {defs}"))?;
        swap(s, "var STEPS = {", &format!("var STEPS = {{{steps}"))
    })?;
    script("hudpp_menu", &|s| {
        let mut app: Vec<String> = theme.iter().zip(cols.into_iter().flatten()).map(|(t, [r, g, b])| format!("{}: \"#{r:02X}{g:02X}{b:02X}\"", t.2)).collect();
        app.extend(HP_COLORS.iter().map(|c| format!("{}: \"{}\"", c.1, c.3)));
        app.extend(STAT_COLORS.iter().zip(stat).map(|(s, c)| match c {
            Some([r, g, b]) => format!("{}: \"#{r:02X}{g:02X}{b:02X}\"", s.1),
            None => format!("{}: \"{}\"", s.1, s.3),
        }));
        let rows: String = keys().map(|c| format!("\n    colorRow(sec, \"{}\", \"{}\");", c.0, c.2)).collect();
        let s = swap(s, "[\"dmg\", \"Damage\"]]", "[\"dmg\", \"Damage\"], [\"col\", \"Colors\"]]")?;
        let s = swap(s, "t[0] === \"dmg\" || ", "t[0] === \"dmg\" || t[0] === \"col\" || ")?;
        let s = swap(s, "var RESET = {", "var RESET = { col: \"Reset colors\",")?;
        let s = swap(s, "var t = /^(dmg|ammo)/", "var t = /^col[A-Z]/.test(k) ? \"col\" : /^(dmg|ammo)/")?;
        let s = swap(s, "dmg: damageTab };", "dmg: damageTab, col: colorsTab };")?;
        let s = swap(s, "if (tab === \"xh\") hues.forEach(hueTrack);", "if (tab === \"xh\" || tab === \"col\") hues.forEach(hueTrack);")?;
        let s = swap(s, "PRESETS.forEach(function (p) {", "(/^col[A-Z]/.test(key) ? COLPRE : PRESETS).forEach(function (p) {")?;
        let s = swap(s, "style.backgroundColor = barColor(p[0] / 50);", "style.backgroundColor = p[0] < 0 ? APPCOL[key] : barColor(p[0] / 50);")?;
        // последняя плитка всегда градиент: белый, выбранный цвет, чёрный; щелчок открывает полосу тона и яркости
        let s = swap(s, "if (!preset && seen !== v) { seen = v; swatch.style.backgroundColor = barColor(v / 50); }", "if (seen !== v) { seen = v; var cc = v < 0 ? APPCOL[key] : colOf(v); try { swatch.style.backgroundColor = \"gradient( linear, 0% 0%, 100% 0%, from( #FFFFFF ), color-stop( 0.5, \" + cc + \" ), to( #000000 ) )\"; } catch (x) {} }")?;
        let s = swap(s, "function colorRow(parent, key, title) {", "function colorRow(parent, key, title) {\n    if (/^col[A-Z]/.test(key)) return vasuSwatches(parent, key, title, SWATCHES);\n    if (/^x[A-Z]/.test(key)) return vasuSwatches(parent, key, title, XSWATCHES);")?;
        let s = swap(s, "var head = make(\"Panel\", panel, \"\", \"HudppHead\");", "var head = make(\"Panel\", panel, \"\", \"HudppHead\"); vasuDrag(head);")?;
        let s = swap(s, "var titles = make(\"Panel\", head, \"\", \"HudppTitles\");", "var titles = make(\"Panel\", head, \"\", \"HudppTitles\"); titles.hittest = false;")?;
        let s = swap(s, "var RU = {", "var RU = { \"Default (VASU+)\": \"Своё из VASU+\", \"Left team plates\": \"Плашки левой команды\", \"Right team plates\": \"Плашки правой команды\", \"Souls counter\": \"Счётчик душ\", \"Level jar\": \"Колба уровня\", \"Left team portraits\": \"Портреты левой команды\", \"Right team portraits\": \"Портреты правой команды\",")?;
        swap(s, "function hudTab(parent) {", &format!("  var SWATCHES = {:?};\n  var XSWATCHES = [50, 0, 4, 7, 11, 14, 18, 22, 25, 29, 32, 36, 39, 42, 46];\n{}var COLPRE = [[50, \"White\"], [-1, \"Default (VASU+)\"], [4, \"Red\"], [7, \"Orange\"], [11, \"Yellow\"], [18, \"Green\"], [25, \"Cyan\"], [39, \"Magenta\"]];\n  var APPCOL = {{ {} }};\n  function colorsTab(parent) {{\n    var sec = section(parent, \"Colors\");{rows}\n  }}\n\n  function hudTab(parent) {{", SWATCHES, include_str!("menu_colors.js"), app.join(", ")))
    })?;
    let all: Vec<String> = (0..theme.len()).map(|g| levels().map(|n| live_css(g, n)).collect()).collect();
    for (g, (.., styles)) in theme.iter().enumerate() {
        for name in *styles {
            let k = format!("panorama/styles/{name}.vcss_c");
            if let Some(d) = files.get(&k) {
                let d = style_patch(d, &all[g])?;
                files.insert(k, d);
            }
        }
    }
    let k = "panorama/styles/hudpp_menu.vcss_c";
    let d = style_patch(files.get(k).ok_or("в HUD++ нет стиля hudpp_menu")?, &format!("{}{BIG_MENU}", "\n.HudppTab_col .HudppBodyCol { visibility: visible; }\n.HudppChipCustom.HudppIsPreset .HudppChipHue { visibility: collapse; }\n.HudppChipCustom.HudppIsPreset .HudppChipColor { visibility: visible; opacity: 1.0; }\n.HudppRu .HudppTab { padding: 9px 6px 7px 6px; }\n.HudppRu .HudppTabLabel { font-size: 13px; }\n"))?;
    files.insert(k.into(), d);
    Ok(())
}

fn hud_patch(data: &[u8], want: &[(String, bool)]) -> R<Vec<u8>> {
    vres::edit_data(data, |src| {
        let m = Regex::new(r"(?s)var DEFAULTS = \{(.*?)\};").unwrap().captures(&src).ok_or("в скрипте HUD++ не нашёлся список DEFAULTS")?.get(1).unwrap();
        let mut block = m.as_str().to_string();
        for (k, v) in want {
            let re = Regex::new(&format!(r"\b{}: (?:true|false)", regex::escape(k))).unwrap();
            if !re.is_match(&block) {
                return Err(format!("в DEFAULTS HUD++ нет параметра {k}"));
            }
            block = re.replacen(&block, 1, format!("{k}: {v}").as_str()).into_owned();
        }
        Ok(format!("{}{}{}", &src[..m.start()], block, &src[m.end()..]))
    })
}

/// В скрипте все четыре напоминания: какие молчат, решают переключатели в ESC-меню (классы на HUD).
fn voice_script(data: &[u8], lead: i64) -> R<Vec<u8>> {
    vres::edit_data(data, |src| {
        let ent: Vec<String> = VOICE.iter().map(|(t, ev, _)| format!("    {}: \"{ev}\"", (t - lead).max(1))).collect();
        let re = Regex::new(r"(?s)var TRIGGERS = \{.*?\};").unwrap();
        if !re.is_match(&src) {
            return Err("в скрипте озвучки не нашёлся список TRIGGERS".into());
        }
        let src = re.replacen(&src, 1, regex::NoExpand(&format!("var TRIGGERS = {{\n{}\n}};", ent.join(",\n")))).into_owned();
        let src = swap(src, "if (enabled) PlayTriggerSound(", "if (enabled && !HudppMuted(TRIGGERS[key])) PlayTriggerSound(")?;
        Ok(src + r#"
function HudppMuted(name) {
    var p = $.GetContextPanel();
    while (p.GetParent()) p = p.GetParent();
    var h = p.BHasClass("HudppHud") ? p : p.FindChildrenWithClassTraverse("HudppHud")[0];
    return !!h && (h.BHasClass("HudppNoVoice") || h.BHasClass("HudppNoV" + name.split("_")[1]));
}
"#)
    })
}

/// Полоска HP на значках миникарты: вид и цвета (союзники, враги) из VASU+. Селекторы те же, что у цвета HUD++ по умолчанию,
/// поэтому второй и третий цвет, выбранные в меню игры, перебивают их.
fn ring_css(bar: &str, colors: [Option<[u8; 3]>; 2]) -> String {
    let sel = |who: &str, id: &str| format!(".HudppRings .map_button.player{who}.HudppRing:not(.PlayerDead) #{id}");
    let (fill, back) = (sel("", "HudppRingBar"), sel("", "HudppRingBack"));
    let mut css = match bar {
        "thin" => format!("\n{fill} {{ height: 2px; border: 0px solid #000000; }}\n{back} {{ height: 2px; }}"),
        "thick" => format!("\n{fill}, {back} {{ height: 7px; }}"),
        "round" => format!("\n{fill}, {back} {{ height: 7px; border-radius: 3px; }}"),
        _ => format!("\n{fill}, {back} {{ height: 5px; }}"),
    };
    for (who, c) in ["", ".enemy"].iter().zip(colors) {
        if let Some([r, g, b]) = c {
            css += &format!("\n{} {{ background-color: #{r:02X}{g:02X}{b:02X}; }}", sel(who, "HudppRingBar"));
        }
    }
    css
}

/// Вкладка «Миникарта»: упрощённая (HUD++) или обычная карта игры. Все стили упрощённой висят на классе HudppCleanMM.
fn minimap_style(files: &mut vpk::Files, clean: bool, bar: &str, colors: [Option<[u8; 3]>; 2]) -> R<()> {
    let css = ring_css(bar, colors);
    if !css.is_empty() {
        let k = "panorama/styles/hud_minimap.vcss_c";
        let d = style_patch(files.get(k).ok_or("в HUD++ нет стиля hud_minimap")?, &css)?;
        files.insert(k.into(), d);
    }
    let mut script = |name: &str, f: &dyn Fn(String) -> R<String>| -> R<()> {
        let k = format!("panorama/scripts/{name}.vjs_c");
        let d = vres::edit_data(files.get(&k).ok_or_else(|| format!("в HUD++ нет {name}"))?, f)?;
        files.insert(k, d);
        Ok(())
    };
    script("hudpp_settings", &|s| {
        let s = swap(s, "var DEFAULTS = {", &format!("var DEFAULTS = {{\n    mmClean: {clean},"))?;
        swap(s, "var TOGGLES = {", "var TOGGLES = { mmClean: \"HudppCleanMM\",")
    })?;
    script("hudpp_menu", &|s| {
        // первый квадратик цвета в меню игры = цвет из VASU+
        let mut s = s;
        for (key, old, c) in [("mmRingF", "#FFFFFF", colors[0]), ("mmRingE", "#FF0000", colors[1])] {
            if let Some([r, g, b]) = c {
                s = swap(s, &format!("[{{ {key}: 0 }}, \"{old}\"]"), &format!("[{{ {key}: 0 }}, \"#{r:02X}{g:02X}{b:02X}\"]"))?;
            }
        }
        let s = swap(s, "var RU = {", "var RU = { \"Map\": \"Карта\", \"Simplified\": \"Упрощённая\", \"Original\": \"Обычная\",")?;
        swap(s, "function minimapTab(parent) {", "function minimapTab(parent) {\n    choiceRow(section(parent, \"\"), { key: \"mmClean\", title: \"Map\", options: [[{ mmClean: true }, \"Simplified\"], [{ mmClean: false }, \"Original\"]] });")
    })
}
/// Убирает вкладки из игровой панели: список вкладок один, остальное в скрипте не трогаем.
fn hide_tabs(files: &mut vpk::Files, hidden: &[&str]) -> R<()> {
    if hidden.is_empty() {
        return Ok(());
    }
    let k = "panorama/scripts/hudpp_menu.vjs_c";
    let d = vres::edit_data(files.get(k).ok_or("в HUD++ нет hudpp_menu")?, &|s| {
        let list = hidden.iter().map(|h| format!("{h}: true")).collect::<Vec<_>>().join(", ");
        swap(s, "var RESET = {", &format!("TABS = TABS.filter(function (t) {{ return !({{ {list} }})[t[0]]; }});\n  var RESET = {{"))
    })?;
    files.insert(k.into(), d);
    Ok(())
}
/// Вкладка «Тайминги» в ESC-меню: напоминания включаются и выключаются прямо в игре.
fn voice_menu(files: &mut vpk::Files, trig: &[(i64, bool)]) -> R<()> {
    let mut script = |name: &str, f: &dyn Fn(String) -> R<String>| -> R<()> {
        let k = format!("panorama/scripts/{name}.vjs_c");
        let d = vres::edit_data(files.get(&k).ok_or_else(|| format!("в HUD++ нет {name}"))?, f)?;
        files.insert(k, d);
        Ok(())
    };
    // ключи «выключено»: vNo0200 и т.д., номер из имени звука
    let ids: Vec<&str> = VOICE.iter().map(|(_, ev, _)| ev.split('_').nth(1).unwrap_or_default()).collect();
    script("hudpp_settings", &|s| {
        let off: String = ids.iter().zip(trig).map(|(id, t)| format!(" vNo{id}: {},", !t.1)).collect();
        let cls: String = ids.iter().map(|id| format!(" vNo{id}: \"HudppNoV{id}\",")).collect();
        let s = swap(s, "var DEFAULTS = {", &format!("var DEFAULTS = {{\n    vNoAll: false,{off}"))?;
        swap(s, "var TOGGLES = {", &format!("var TOGGLES = {{ vNoAll: \"HudppNoVoice\",{cls}"))
    })?;
    // строки английские, как во всём меню: русские берутся из словаря RU, и переключатель RU/EN их меняет
    script("hudpp_menu", &|s| {
        let en = ["2:00 Small camps", "3:00 Boxes and statues", "5:00 Bridge buff, near troopers", "8:00 Sinners, large camps"];
        let rows: String = ids.iter().zip(en).map(|(id, en)| format!("[\"vNo{id}\", \"{en}\"], ")).collect();
        let words: String = VOICE.iter().zip(en).map(|((_, _, ru), en)| format!(" \"{en}\": \"{ru}\",")).collect();
        let tip = "A voice tells you ahead of time what is about to appear on the map.";
        let s = swap(s, "var RU = {", &format!("var RU = {{ \"Timings\": \"Тайминги\", \"Voice Reminders\": \"Голосовые напоминания\", \"All Reminders\": \"Все напоминания\", \"Reset timings\": \"Сбросить тайминги\", \"{tip}\": \"Голос заранее говорит, что скоро появится на карте.\",{words}"))?;
        let s = swap(s, "[\"fov\", \"FOV\"]", "[\"fov\", \"FOV\"], [\"vo\", \"Timings\"]")?;
        let s = swap(s, "t[0] === \"fov\" || ", "t[0] === \"fov\" || t[0] === \"vo\" || ")?;
        let s = swap(s, "var RESET = {", "var RESET = { vo: \"Reset timings\",")?;
        let s = swap(s, "var t = /", "var t = /^vNo/.test(k) ? \"vo\" : /")?;
        let s = swap(s, "fov: fovTab", "fov: fovTab, vo: voiceTab")?;
        swap(s, "function hudTab(parent) {", &format!(r#"function voiceTab(parent) {{
    var sec = section(parent, "Voice Reminders");
    [["vNoAll", "All Reminders"], {rows}].forEach(function (r) {{
      toggleRow(sec, {{ key: r[0], invert: true, title: r[1], desc: "{tip}" }});
    }});
  }}

  function hudTab(parent) {{"#))
    })?;
    // семь вкладок в ряд: ужимаем, а если всё равно не влезли — ряд прокручивается, а не обрезается в «..»
    let k = "panorama/styles/hudpp_menu.vcss_c";
    let d = style_patch(files.get(k).ok_or("в HUD++ нет стиля hudpp_menu")?, "
.HudppTab_vo .HudppBodyVo { visibility: visible; }
.HudppTabs { padding: 0px 4px; overflow: scroll squish; }
.HudppTab { padding: 9px 4px 7px 4px; }
.HudppRu .HudppTab { padding: 9px 4px 7px 4px; }
.HudppTabLabel { letter-spacing: 0px; }
")?;
    files.insert(k.into(), d);
    Ok(())
}
#[cfg(test)]
mod t {
    #[test]
    fn export_cfg_zips_gameinfo_and_video() {
        let d = std::env::temp_dir().join("vasu_export_cfg").to_string_lossy().replace('\\', "/");
        fs::create_dir_all(format!("{d}/cfg")).unwrap();
        fs::write(format!("{d}/gameinfo.gi"), "gi").unwrap();
        fs::write(format!("{d}/cfg/video.txt"), "v").unwrap();
        let e = Engine { state: json!({}), pack: Value::Null, game: None, steam: None, citadel: d.clone(), addons: d.clone(), gi: format!("{d}/gameinfo.gi"), store_dir: d.clone() };
        let out = format!("{d}/out.zip");
        e.export_cfg(Path::new(&out)).unwrap();
        let z = zip::ZipArchive::new(fs::File::open(&out).unwrap()).unwrap();
        let mut n: Vec<String> = z.file_names().map(|n| n.unwrap().into_owned()).collect();
        n.sort();
        assert_eq!(n, ["README.txt", "citadel/cfg/video.txt", "citadel/gameinfo.gi"]);
        let _ = fs::remove_dir_all(d);
    }

    use super::*;
    #[test]
    fn aspect_css_is_whole() {
        for (css, mark) in [(include_str!("aspect/hud.css"), "#health_and_abilities_container"), (include_str!("aspect/quickbuy.css"), "ui-scale:78%"), (include_str!("aspect/shop.css"), "AffectedAbilitiesContainer{width:340px;}")] {
            assert!(css.contains(mark) && css.matches('{').count() == css.matches('}').count());
        }
    }
    #[test]
    fn extra_colors() {
        let css = extra_css();
        // шаг 4 = красный, 11 = жёлтый (у Hemlock 202° и 262°), 50 = белый
        assert!(css.contains(".HudppKS4 #KillStreakParticlePanel { hue-rotation: 202deg; }"));
        assert!(css.contains(".HudppKS11 #KillStreakParticlePanel { hue-rotation: 262deg; }"));
        assert!(css.contains(".HudppKS50 #KillStreakParticlePanel { saturation: 0; brightness: 1.50; }"));
        assert!(css.contains(".HudppRL4 #attackDelayedReloading { wash-color: #ff0000; }"));
    }
    #[test]
    fn color_grid() {
        assert_eq!(color_of(0), bar_color(0.0));
        assert_eq!(color_of(51 + 5), [255, 0, 0]);
        assert_eq!(color_of(51), [255, 255, 255]);
        assert_eq!(color_of(COLOR_MAX), [89, 0, 45]);
        // такие конструкции в дописанном стиле роняли игру при загрузке верхней панели
        let css = stat_css("citadel_hud_top_bar", &[Some([1, 2, 3]); 6]);
        assert!(!css.contains("url(") && !css.lines().any(|l| l.matches(":not(").count() > 1));
        assert!(stat_css("citadel_hud_top_bar", &[Some([1, 2, 3]), None, None, None, None, None]).contains("\n.team1 .ScoreBG { wash-color: #010203; }"));
    }
    /// на настоящем HUD++: VASU_TEST_MOD=hud.vpk VASU_TEST_OUT=папка cargo test -- --ignored voice_in_game
    #[test]
    #[ignore]
    fn voice_in_game() {
        let out = std::env::var("VASU_TEST_OUT").unwrap();
        let mut files = vpk::read(&std::env::var("VASU_TEST_MOD").unwrap()).unwrap();
        menu_ru(&mut files, true).unwrap();
        damage_tab(&mut files, 0, 100, false).unwrap();
        ammo_size(&mut files, false).unwrap();
        colors_tab(&mut files, None, &[None; 6], &std::env::var("VASU_TEST_GAME").unwrap()).unwrap();
        assert!(files.contains_key("panorama/styles/hud_health.vcss_c") && files.contains_key("panorama/styles/hud_health_container.vcss_c"));
        for (style, cls) in [("citadel_hud_top_bar", ".HudppT150"), ("hud_gold_and_ap_container", ".HudppSO0"), ("citadel_hud_player_level", ".HudppLV7")] {
            let d = &files[&format!("panorama/styles/{style}.vcss_c")];
            assert!(String::from_utf8_lossy(d).contains(cls), "{style}");
        }
        let hud = vres::blocks(&files["panorama/styles/hud.vcss_c"]).into_iter().find(|(k, _)| k == "DATA").unwrap().1;
        assert!(String::from_utf8_lossy(&hud).contains(".HudppKS50 #KillStreakText"), "в hud.vcss_c нет стилей килстрика");
        camera_tab(&mut files, 1.75, 1.35, true).unwrap();
        minimap_style(&mut files, false, "thin", [Some([1, 2, 3]), None]).unwrap();
        assert!(String::from_utf8_lossy(&files["panorama/styles/hud_minimap.vcss_c"]).contains("#010203"));
        aspect_fix(&mut files, &std::env::var("VASU_TEST_GAME").unwrap());
        for k in ["hud", "hud_quickbuy", "citadel_hud_hero_shop"] {
            let d = vres::blocks(&files[&format!("panorama/styles/{k}.vcss_c")]).into_iter().find(|(k, _)| k == "DATA").unwrap().1;
            assert!(String::from_utf8_lossy(&d).contains("HudCompactAspect"), "в {k} нет правил 4:3");
        }
        voice_menu(&mut files, &[(120, true), (180, false), (300, true), (480, true)]).unwrap();
        hide_tabs(&mut files, &["mm", "fov"]).unwrap();
        let mut v = vpk::read("lib/voice_hud.vpk").unwrap();
        let k = "panorama/scripts/timer_audio.vjs_c";
        v.insert(k.into(), voice_script(&v[k], 20).unwrap());
        files.extend(v);
        for name in ["hudpp_menu", "hudpp_settings", "hudpp_hud", "timer_audio"] {
            let d = vres::blocks(&files[&format!("panorama/scripts/{name}.vjs_c")]).into_iter().find(|(k, _)| k == "DATA").unwrap().1;
            std::fs::write(format!("{out}/{name}.js"), &d[6..]).unwrap();
        }
    }
#[test]
    fn ring_css_looks() {
        // последняя высота в стиле = подложка, то есть вся полоска; в самом HUD++ она 4px
        let h = |bar: &str| ring_css(bar, [None, None]).rsplit("height: ").next().unwrap().split("px").next().unwrap().to_string();
        assert_eq!(["thin", "std", "thick", "round"].map(h), ["2", "5", "7", "7"]);
        let css = ring_css("thin", [None, Some([255, 224, 0])]);
        assert!(css.contains(".player.enemy.HudppRing:not(.PlayerDead) #HudppRingBar { background-color: #FFE000; }"));
        assert_eq!(css.matches("background-color").count(), 1);
    }
#[test]
    fn menu_patch_updates_crc() {
        let src = vres::container(&[0u8; 16], &[("DATA".into(), b"\0\0\0\0\0\0a{}".to_vec())]);
        let d = vres::blocks(&menu_patch(&src).unwrap()).remove(0).1;
        assert_eq!(d[..4], crc32fast::hash(&d[6..]).to_le_bytes());
        assert!(d.ends_with(b"margin-bottom: 420px; }\n"));
    }
    /// скрипт прицела из lib: VASU_TEST_LIB=lib VASU_TEST_OUT=out.js cargo test -- --ignored zoom_live
    #[test]
    #[ignore]
    fn zoom_live() {
        let files = vpk::read(&format!("{}/vin_core.vpk", std::env::var("VASU_TEST_LIB").unwrap())).unwrap();
        let d = zoom_patch(&files["panorama/scripts/vindicta_scope_fov/vindicta_scope_fov.vjs_c"], Some(1.35)).unwrap();
        let src = vres::blocks(&d).into_iter().find(|(k, _)| k == "DATA").unwrap().1;
        std::fs::write(std::env::var("VASU_TEST_OUT").unwrap(), src).unwrap();
    }
    /// на настоящем моде: VASU_TEST_MOD=pak.vpk cargo test -- --ignored settings_plus
    #[test]
    #[ignore]
    fn settings_plus() {
        let files = vpk::read(&std::env::var("VASU_TEST_MOD").unwrap()).unwrap();
        let out = std::env::var("VASU_TEST_OUT").unwrap();
        for (own, marks) in [(false, ["hud._spScopeFovOwner", "(ratio||lastRatio)"]), (true, ["\"use strict\";const SCOPE_ASPECT=1.4;", "p.visible=false});return;"])] {
            let mut f = files.clone();
            assert!(settings_plus_patch(&mut f, own).unwrap());
            for (k, mark) in ["sp_hud", "sp_video"].iter().zip(marks) {
                let text = String::from_utf8_lossy(&f[&format!("panorama/scripts/{k}.vts_c")]).into_owned();
                assert!(text.contains(mark), "{k} {own}");
            }
            if own {
                vpk::write(&out, &f).unwrap();
            }
        }
    }
    /// на настоящем паке: VASU_TEST_HUD=hud.vpk VASU_TEST_OUT=out.vpk cargo test -- --ignored damage
    #[test]
    #[ignore]
    fn damage() {
        let mut files = vpk::read(&std::env::var("VASU_TEST_HUD").unwrap()).unwrap();
        damage_tab(&mut files, 1, 150, true).unwrap();
        menu_ru(&mut files, true).unwrap();
        ammo_size(&mut files, true).unwrap();
        let lib = std::env::var("VASU_TEST_LIB").unwrap();
        files.extend(vpk::read(&format!("{lib}/theme_pink.vpk")).unwrap());
        pink_points(&mut files, &std::env::var("VASU_TEST_GAME").unwrap());
        let cols = [[0, 128, 255], rgb(PINK_HEX), rgb("#00ff00"), rgb("bad")];
        paint(&mut files, &cols).unwrap();
        colors_tab(&mut files, Some(&cols), &[Some([1, 2, 3]), None, None, None, None, None], &std::env::var("VASU_TEST_GAME").unwrap()).unwrap();
        camera_tab(&mut files, 2.35, 1.35, true).unwrap();
        vpk::write(&std::env::var("VASU_TEST_OUT").unwrap(), &files).unwrap();
    }
    /// на настоящей игре: VASU_TEST_GAME=.../citadel/pak01_dir.vpk cargo test -- --ignored pink
    #[test]
    #[ignore]
    fn pink() {
        let mut files = vpk::Files::new();
        pink_points(&mut files, &std::env::var("VASU_TEST_GAME").unwrap());
        assert_eq!(files.len(), 3, "{:?}", files.keys());
        for d in files.values() {
            let t = vres::blocks(d).into_iter().find(|(k, _)| k == "DATA").unwrap().1;
            assert_eq!(t[..4], crc32fast::hash(&t[6..]).to_le_bytes());
            assert!(!t[6..40].starts_with(b"panorama/") && t.ends_with(b"}\n"));
        }
    }
    #[test]
    fn rebase() {
        let template = "ConVars\n\t{\n\t\t// CompLock Pack Builder\n\t\t\"a\" \"1\"\n\t\t\"rate\"\n\t}\n";
        let stock = "SearchPaths\n\t{\n\t\t\tGame\tcitadel_*LANGUAGE*\n\t\t\tGame\t\t\tcitadel\n\t}\nConVars\n\t{\n\t\t\"new\" \"1\"\n\t}\n";
        let t = rebase_gameinfo(stock, template).unwrap();
        assert!(t.contains("citadel/addons\n\t\t\tGame\t\t\tcitadel\n") && t.contains("\"new\" \"1\""));
        assert!(t.contains("// CompLock Pack Builder\n\t\t\"a\" \"1\"\n") && !t.contains("\"rate\"\n\t\t\"new\""));
        assert!(rebase_gameinfo("nothing", template).is_err());
    }
    /// конфиг автора, который уезжает внутри exe, ставится и читается (lib нет в git: без него пропуск)
    #[test]
    fn own_cfg() {
        let read = |f: &str| fs::read_to_string(format!("{}/lib/{f}", env!("CARGO_MANIFEST_DIR"))).ok();
        let (Some(gi), Some(sel)) = (read("emvasu_cfg.gi"), read("emvasu_sel.json")) else { return };
        cfg_check(&gi).unwrap();
        assert!(!serde_json::from_str::<Sel>(&sel).unwrap().is_empty());
    }
    #[test]
    fn config_swap() {
        let d = std::env::temp_dir().join(format!("vasu-cfg-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let d = slash(&d);
        if P.read().unwrap().is_none() {
            let lib = format!("{}/lib", env!("CARGO_MANIFEST_DIR"));
            *P.write().unwrap() = Some(Paths { app: d.clone(), embedded: false, home: d.clone(), lib, data: d.clone(), pointer: String::new() });
        }
        let gi = format!("{d}/gameinfo.gi");
        let pack = json!({"option": [{"id": "x", "title": "X", "gameinfo": {"r_test": "1"}},
            {"id": "gone", "gameinfo": {"r_gone": "1"}}, {"id": "packed", "pak": "p", "gameinfo": {"r_gone2": "1"}}]});
        let mut e = Engine { state: json!({}), pack, game: None, steam: None, citadel: d.clone(), addons: d.clone(), gi: gi.clone(), store_dir: d.clone() };
        let mine = "mine\n\tConVars\n\t{\n\t\t// CompLock Pack Builder\n\t\t\"r_test\" \"1\"\n\t}\n";
        fs::write(&gi, mine).unwrap();
        let theirs = "SearchPaths\n\t{\n\t\t\tGame\t\t\tcitadel\n\t}\nConVars\n\t{\n\t\t\"r_test\" \"2\"\n\t}\n";
        let mut sel = Sel::new();
        sel.insert("opt.x".into(), true.into());
        assert!(e.cfg_put("не конфиг", "bad", &sel, json!([])).is_err() && fs::read_to_string(&gi).unwrap() == mine, "мусор не ставится");
        let cheat = theirs.replace("\"r_test\" \"2\"", "\"sv_cheats\" \"1\"");
        assert!(e.cfg_put(&cheat, "cheat", &sel, json!([])).is_err() && fs::read_to_string(&gi).unwrap() == mine, "читы не ставятся");
        sel.insert("opt.gone".into(), true.into());
        sel.insert("opt.packed".into(), true.into());
        let off = e.cfg_put(theirs, "pro", &sel, json!([{"gb": "Mod/1", "name": "A"}])).unwrap();
        assert_eq!(e.cfg_match("\"r_test\" \"1\"\n"), vec!["opt.x".to_string()], "файл уже содержит пункт целиком");
        assert!(e.cfg_match("\"r_test\" \"5\"\n").is_empty());
        assert_eq!(e.cfg_values("\"r_farz\" \"7000\"\n"), vec![("view.dist".to_string(), Value::from(7000))]);
        let gone = ("opt.gone".to_string(), Value::Bool(true));
        assert_eq!((e.cfg_says("opt.x"), e.cfg_says("opt.gone"), e.cfg_says("opt.packed")), (Some(false.into()), Some(false.into()), None));
        assert!(off.contains(&("opt.x".to_string(), Value::Bool(true))) && off.contains(&gone), "спорный и отсутствующий в файле пункты выключаются: {off:?}");
        assert!(!off.iter().any(|o| o.0 == "opt.packed"), "пункт с паком остаётся");
        let t = fs::read_to_string(&gi).unwrap();
        assert!(t.contains("\"r_test\" \"2\"") && t.contains(MARK) && t.contains("citadel/addons"));
        assert_eq!(e.cfg_name().as_deref(), Some("pro"));
        // приложение его значение не перетирает, даже если пункт выключен
        sel.insert("opt.x".into(), false.into());
        let (_, text, fresh) = e.next_gameinfo(&sel).unwrap();
        assert!(!fresh && text.contains("\"r_test\" \"2\""), "{text}");
        e.state["applied"] = json!({"opt.x": true});
        e.cfg_synced(&["opt.new".to_string()], &Sel::from_iter([("opt.x".to_string(), Value::Bool(false))]));
        assert_eq!(e.state["applied"]["opt.x"], Value::Bool(false));
        let mut back = e.cfg_back().unwrap();
        back.sort_by(|a, b| a.0.cmp(&b.0));
        let mut want = off.clone();
        want.push(("opt.new".to_string(), false.into()));
        want.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(back, want, "возврат включает всё, что выключали");
        assert_eq!(fs::read_to_string(&gi).unwrap(), mine, "свой файл вернулся байт в байт");
        assert!(e.cfg_name().is_none());
        // набор параметров без блока ConVars вносится в текущий файл
        e.cfg_put("\"r_a\" \"1\"\n\"r_b\" \"2\"\n\"r_c\" \"3\"\n", "snip", &sel, json!([])).unwrap();
        let t = fs::read_to_string(&gi).unwrap();
        assert!(t.starts_with("mine") && t.contains("\"r_a\" \"1\"") && t.contains("\"r_c\" \"3\""), "{t}");
        e.cfg_back().unwrap();
        // «Вернуть моё»: пункты и video.txt как до конфига; повторная установка память не затирает
        fs::create_dir_all(format!("{d}/cfg")).unwrap();
        let video = format!("{d}/cfg/video.txt");
        fs::write(&video, "mine").unwrap();
        let first = e.snapshot(&sel);
        e.keep_snapshot(first);
        fs::write(&video, "theirs").unwrap();
        let second = e.snapshot(&Sel::new());
        e.keep_snapshot(second);
        e.cfg_put(theirs, "emvasu", &sel, json!([])).unwrap();
        assert_eq!(e.take_snapshot().unwrap(), Some(sel.clone()));
        assert!(fs::read_to_string(&gi).unwrap() == mine && e.cfg_name().is_none());
        assert_eq!(fs::read_to_string(&video).unwrap(), "mine");
        assert_eq!(e.take_snapshot().unwrap(), None);
        // автору «Вернуть моё» не нужно, остальным остаётся
        for owner in [false, true] {
            e.state["owner"] = owner.into();
            let mine = e.snapshot(&sel);
            e.cfg_put(theirs, "EMVASU cfg", &sel, json!([])).unwrap();
            e.own_cfg_done(mine);
            assert_eq!((e.has_snapshot(), e.cfg_name().is_some()), (!owner, !owner));
        }
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn reset_gives_stock_gameinfo() {
        init_paths();
        let d = std::env::temp_dir().join(format!("vasu-reset-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let d = slash(&d);
        let gi = format!("{d}/gameinfo.gi");
        let mut e = Engine { state: json!({}), pack: Value::Null, game: None, steam: None, citadel: d.clone(), addons: d.clone(), gi: gi.clone(), store_dir: d.clone() };
        let stock = "ConVars\n{\n}\n";
        let ours = format!("ConVars\n{{\n{MARK}\n}}\n");
        fs::write(format!("{gi}.mylock-bak"), stock).unwrap();
        fs::write(&gi, &ours).unwrap();
        e.gi_reset(&|_| {}).unwrap();
        assert_eq!(fs::read_to_string(&gi).unwrap(), stock);
        // в копии чужие правки: ставится вшитый файл игры
        if let Ok(own) = fs::read_to_string(format!("{}/gameinfo_stock.gi", lib())) {
            assert!(stock_gi(&own));
            fs::write(&gi, &own).unwrap();
            assert!(e.gi_foreign().is_none(), "чистый файл после сброса не чужой");
            fs::write(format!("{gi}.mylock-bak"), "ConVars\n{\n}\nGame citadel/addons\n").unwrap();
            fs::write(&gi, &ours).unwrap();
            e.gi_reset(&|_| {}).unwrap();
            assert_eq!(fs::read_to_string(&gi).unwrap(), own);
        }
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn wiped() {
        let d = std::env::temp_dir().join(format!("vasu-wiped-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let d = slash(&d);
        let gi = format!("{d}/gameinfo.gi");
        let mut e = Engine { state: json!({}), pack: Value::Null, game: None, steam: None, citadel: d.clone(), addons: d.clone(), gi: gi.clone(), store_dir: d.clone() };
        fs::write(&gi, "stock").unwrap();
        assert!(!e.wiped(), "ничего не ставили");
        e.state["owned"] = json!({"1": {}});
        fs::write(e.slot_path(1), "x").unwrap();
        assert!(e.wiped(), "обновление заменило gameinfo.gi");
        fs::write(&gi, MARK).unwrap();
        assert!(!e.wiped());
        fs::remove_file(e.slot_path(1)).unwrap();
        assert!(e.wiped(), "пропал пак");
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn broken_shop() {
        let d = std::env::temp_dir().join(format!("vasu-shop-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let d = slash(&d);
        let mut e = Engine { state: json!({}), pack: Value::Null, game: None, steam: None, citadel: d.clone(), addons: d.clone(), gi: format!("{d}/gameinfo.gi"), store_dir: d.clone() };
        e.state["owned"] = json!({"1": {}});
        let mut files = vpk::Files::new();
        files.insert("panorama/scripts/hudpp_settings.vjs_c".into(), b"x".to_vec());
        vpk::write(&e.slot_path(1), &files).unwrap();
        assert!(!e.broken_shop(), "HUD++ без файлов магазина");
        files.insert(SHOP_FILES[0].into(), b"x".to_vec());
        vpk::write(&e.slot_path(1), &files).unwrap();
        assert!(e.broken_shop(), "HUD++ со старым магазином");
        files.remove(SHOP_FILES[0]);
        vpk::write(&e.slot_path(1), &files).unwrap();
        e.state["custom"] = json!([{"id": "f", "name": HIT_FLASH}]);
        e.state["owned"] = json!({"1": {"key": "cus|f|old"}});
        assert!(e.broken_shop(), "Hit Flash прежней версии");
        e.state["owned"] = json!({"1": {"key": format!("cus|f|x{}|[0, 0, 0]", e.game_stamp_flash())}});
        assert!(!e.broken_shop(), "Hit Flash от этой игры");
        fs::remove_dir_all(&d).unwrap();
    }
    /// пересборка на настоящем файле без записи в игру: VASU_APP, MYLOCK_DATA, VASU_TEST_GAME, VASU_TEST_OUT
    #[test]
    #[ignore]
    fn gameinfo_live() {
        init_paths();
        let var = |k: &str| std::env::var(k).unwrap();
        let read = |p: String| -> Value { serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap() };
        let state = read(format!("{}/mylock.json", data()));
        let pack = read(format!("{}/pack-data.json", data()));
        let mut sel: Sel = state["applied"].as_object().unwrap().clone();
        derive(&mut sel);
        let stock = fs::read_to_string(var("VASU_TEST_GAME")).unwrap().replace("\r\n", "\n");
        let template = fs::read_to_string(format!("{}/gameinfo_template.gi", lib())).unwrap().replace("\r\n", "\n");
        let mut text = rebase_gameinfo(&stock, &template).unwrap();
        for (k, v) in gameinfo_cvars(&pack, &sel, state["custom"].as_array().unwrap()) {
            text = set_cvar(&text, &k, v.as_deref());
        }
        fs::write(var("VASU_TEST_OUT"), text.replace('\n', "\r\n")).unwrap();
    }
    #[test]
    fn fog_lines() {
        assert_eq!(fog("\t\tCubemapFog 1\n\t\tVolumetricFog\t1\n\t\tFogCachedShadowTileSizeTools 128", true), "\t\tCubemapFog 0\n\t\tVolumetricFog\t0\n\t\tFogCachedShadowTileSizeTools 128");
        assert_eq!(fog("CubemapFog 0", false), "CubemapFog 1");
        assert!(catalog::fps_groups().len() == catalog::FPS_GROUPS.len());
        let mut s = Sel::new();
        s.insert("opt.brighterlighting".into(), true.into());
        s.insert("fps.light".into(), true.into());
        assert_eq!(exclude(&mut s, "fps.light"), Some("opt.brighterlighting"));
        assert!(!b(&s, "opt.brighterlighting") && b(&s, "fps.light"));
        assert_eq!(exclude(&mut s, "fps.light"), None);
    }
    #[test]
    fn colors() {
        assert_eq!(tint("a #ff9ec099 #35101f", rgb(PINK_HEX)), "a #ff9ec099 #35101f");
        assert_eq!(tint("a #ff9ec099 #35101f", [0, 200, 100]), "a #00c86499 #002c16");
        assert_eq!((bar_color(0.0), bar_color(0.5), bar_color(1.0)), ([0, 0, 0], [0, 255, 255], [255, 255, 255]));
        assert!(live_css(2, 25).contains(".HudppCM25 .weapon_ammo { color: #00ffff; }"));
    }
    #[test]
    fn text() {
        assert_eq!(pct(Some("7.9%")), 0.079);
        assert_eq!(pct(Some("+7.9%")), 0.079);
        assert_eq!(pct(Some("\u{2212}1.5%")), -0.015);
        assert_eq!(pct(Some("—")), 0.0);
        let t = "ConVars\n{\n\t// CompLock Pack Builder\n\t\"a\" \"1\"\n\t// \"b\" \"2\"\n}\n";
        let t = set_cvar(t, "a", None);
        assert!(t.contains("// \"a\" \"1\""));
        let t = set_cvar(&t, "b", Some("5"));
        assert!(t.contains("\t\"b\" \"5\"") && !t.contains("// \"b\""));
        let t = set_cvar(&t, "c", Some("9"));
        assert!(t.find("\"c\" \"9\"").unwrap() < t.find("// \"a\"").unwrap());
        assert_eq!(set_video("{\n\t\"setting.x\"\t\t\"1\"\r\n}", "x", "2").matches("\"2\"").count(), 1);
        assert_eq!(set_video("{\n\t\"setting.x\"\t\t\"1\"\r\n}", "y", "3").matches("\"setting.y\"").count(), 1);
        assert_eq!(fmt_g(1.0), "1");
        assert_eq!(fmt_g(0.85), "0.85");
    }
}

#[cfg(test)]
mod extras_test {
    /// В зеркале лежат все паки из lib/pack-data.json и сходятся по CRC (сеть, ~125 МБ).
    #[test]
    #[ignore]
    fn mirror_complete() {
        use std::io::Read;
        let pack: serde_json::Value = serde_json::from_str(include_str!("../lib/pack-data.json")).unwrap();
        for (name, f) in pack["files"].as_object().unwrap() {
            let mut raw = Vec::new();
            for u in f["parts"][0]["url"].as_array().cloned().unwrap_or_else(|| vec![f["parts"][0]["url"].clone()]) {
                raw.extend(super::http_bytes(&super::mirror(u.as_str().unwrap()), 600, &mut |_, _| {}).unwrap_or_else(|e| panic!("{name}: {e}")));
            }
            let mut data = Vec::new();
            flate2::read::DeflateDecoder::new(&raw[..]).read_to_end(&mut data).unwrap();
            assert_eq!(Some(crc32fast::hash(&data) as u64), f["parts"][0]["crc"].as_u64(), "{name}");
        }
    }

    #[test]
    fn extras_and_bundled_are_seeds() {
        assert!(super::EXTRAS.iter().all(|n| super::SEEDS.iter().any(|s| s.2 == *n)));
        assert!(super::BUNDLED.iter().all(|b| super::SEEDS.iter().any(|s| s.0 == b.0)));
    }
}

#[cfg(test)]
mod real_presets {
    use super::*;

    /// Скачанные готовые конфиги (папка в VASU_PRESETS) ставятся и откатываются; без переменной тест пропускается.
    /// на настоящей игре: VASU_TEST_GAME=.../citadel/pak01_dir.vpk cargo test -- --ignored rect_numbers
    #[test]
    #[ignore]
    fn rect_numbers() {
        let game = std::env::var("VASU_TEST_GAME").unwrap();
        let mask = concat!(env!("CARGO_MANIFEST_DIR"), "/lib/hpbar_rect.vpk");
        let files = super::rect_bar(mask, &game, true).unwrap();
        assert_eq!(files.len(), 2);
        let d = vres::blocks(&files[super::HP_STYLE]).into_iter().find(|(k, _)| k == "DATA").unwrap().1;
        assert_eq!(d[..4], crc32fast::hash(&d[6..]).to_le_bytes());
        assert!(String::from_utf8_lossy(&d).contains("#UnitHealthbarValue"));
        assert_eq!(super::rect_bar(mask, &game, false).unwrap().len(), 1);
    }
    #[test]
    fn install_each() {
        let Ok(dir) = std::env::var("VASU_PRESETS") else { return };
        let d = std::env::temp_dir().join(format!("vasu-real-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let d = slash(&d);
        if P.read().unwrap().is_none() {
            let lib = format!("{}/lib", env!("CARGO_MANIFEST_DIR"));
            *P.write().unwrap() = Some(Paths { app: d.clone(), embedded: false, home: d.clone(), lib, data: d.clone(), pointer: String::new() });
        }
        let gi = format!("{d}/gameinfo.gi");
        let mine = "mine\n\tSearchPaths\n\t{\n\t\tGame\t\tcitadel\n\t}\n\tConVars\n\t{\n\t\t// CompLock Pack Builder\n\t\t\"r_test\" \"1\"\n\t}\n";
        let mut e = Engine { state: json!({}), pack: json!({}), game: None, steam: None, citadel: d.clone(), addons: d.clone(), gi: gi.clone(), store_dir: d.clone() };
        for f in fs::read_dir(dir).unwrap().flatten() {
            fs::write(&gi, mine).unwrap();
            let t = fs::read_to_string(f.path()).unwrap();
            let r = e.cfg_put(&t, "x", &Sel::new(), json!([]));
            let name = f.file_name().to_string_lossy().into_owned();
            println!("{name}: install={:?}", r.as_ref().map(|o| o.len()));
            r.unwrap();
            let now = fs::read_to_string(&gi).unwrap();
            assert!(now.contains(MARK) && now.contains("citadel/addons"), "{name}");
            e.cfg_back().unwrap();
            assert_eq!(fs::read_to_string(&gi).unwrap(), mine, "{name}");
        }
        fs::remove_dir_all(&d).unwrap();
    }
}
