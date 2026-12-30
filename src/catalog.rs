//! Перечни и русские описания: части HUD++, группы движка, частицы, ткань героев.
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// HUD++: (ключ, ключ в скрипте HUD++, название, описание, по умолчанию)
pub const HUD_FEATS: &[(&str, &str, &str, &str, bool)] = &[
    ("passives", "passives", "Пассивные предметы под прицелом", "Откаты пассивных предметов показываются под прицелом, а не только в нижней панели.", false),
    ("actives", "actives", "Активные предметы в том же ряду", "Ряд под прицелом показывает и активные предметы. Работает вместе с предыдущим пунктом.", false),
    ("oldbars", "oldBars", "Полоски каста вместо анимации", "Простые полоски заклинания и канала вместо анимированного текста. Легче для отрисовки.", false),
    ("missing", "missing", "Гасить героев, пропавших с карты", "Героев, которых давно не видно на карте, в верхней панели затемняет.", false),
    ("rift", "rift", "Таймер Нестабильного разлома", "Время появления разлома под счётом врагов.", false),
    ("names", "names", "Имена игроков", "Имена над портретами героев в верхней панели.", false),
    ("buys", "buys", "Всплывающие покупки", "Предмет, который игрок только что купил, показывается под его портретом.", false),
    ("gaugesoff", "gaugesOff", "Всегда скрывать шкалы статов", "Шкалы характеристик слева не показываются никогда, даже в магазине и на таблице счёта. Меньше отрисовки.", false),
    ("rings", "mmRings", "Здоровье героев на миникарте", "Полоска здоровья других героев на их значках на миникарте.", false),
    ("mmult", "mmUlt", "Готовность ульты на миникарте", "Точка на значках других героев: белая, если ультимейт готов, чёрная, если нет.", false),
    ("xh", "xCustom", "Свой прицел HUD++", "Прицел и маркеры попаданий из HUD++, 15+ стилей любого цвета. Выключено: прицел самой игры из её настроек.", true),
    ("xflash", "xFlash", "Вспышка прицела при попадании", "Прицел на миг окрашивается в цвет попадания.", false),
    ("xnolines", "xNoLines", "Скрыть линии вокруг прицела при попадании", "Штрихи вокруг прицела при попадании по цели не показываются.", false),
    ("xglow", "xGlow", "Красное свечение при хедшоте", "Красное свечение линий прицела при попадании в голову.", false),
];
/// Режимы HUD++: включённые пункты, стиль полосок, вид урона.
pub fn hud_mode(m: &str) -> Option<(&'static [&'static str], &'static str, &'static str)> {
    match m {
        "min" => Some((&["gaugesoff", "xh"], "min", "hidden")),
        "std" => Some((&["xh"], "min", "cumulative")),
        "max" => Some((&["passives", "actives", "oldbars", "missing", "rift", "names", "buys", "rings", "mmult", "xh", "xglow"], "min", "cumulative")),
        _ => None,
    }
}
pub const HUD_MODES: &[&str] = &["min", "std", "max"];

pub const HUD_NOTE: &str = "Эти настройки задают начальные значения HUD++. Если вы уже изменили их в игре, используются значения из игрового меню.";

/// Группы gameinfo.gi: (id, заголовок раздела в шаблоне, название, описание)
pub const ENG_GROUPS: &[(&str, &str, &str, &str)] = &[
    ("anim", "Animation", "Анимация: IK и фиксация ног",
     "Отключает обратную кинематику (ноги и руки подстраиваются под склоны, ступени и цели) и фиксацию ступней, замедление на склонах, лицевую мимику и сглаживание нормалей. \
Кости считаются только для текущего уровня детализации модели. Герои двигаются чуть проще, зато меньше работы процессора."),
    ("view", "View distance", "Дальность и камера",
     "Дальность прорисовки и размер карты (значение выбирается ниже), камера героя без покачивания и без мягкого столкновения со стенами, \
модели перед камерой полностью растворяются, полоски здоровья видны на большой дистанции. Угол обзора настраивается отдельно выше."),
    ("world", "World detail", "Детали мира",
     "Бюджет текстур и фильтрация, малое разрешение декалей персонажей, выключены трава, мелкий мусор на земле, ветер у травы и деревьев, \
декоративные верёвки и провода (зиплайны не затрагиваются), волосы, 3D-небо на мониторах."),
    ("fx", "Effects and particles", "Мелкие эффекты", "Всплески воды и искры от металла выключены, стандартное направление следов попаданий."),
    ("outline", "Outlines", "Контуры", "Контур и свечение у крипов остаются, свечение у стражей, ходоков и Патрона выключено."),
    ("ui", "HUD and UI", "Кэш интерфейса",
     "Неиспользуемые слои интерфейса живут в кэше 4 секунды. Отсечение скрытых панелей выключено \
(без этого 30-герцовая перерисовка HUD++ мигает). Лимит памяти скриптов интерфейса, размер маркеров направления урона, частота обновления подсказок действий."),
    ("ent", "Entity updates", "Обновление сущностей",
     "Для близких объектов, которые не менялись, пропускаются обработчики обновления. Меньше нагрузки в больших схватках."),
    ("audio", "Audio", "Звук: удержание «смотрю на урон»",
     "Динамический микс не удерживает и не плавно гасит параметр «урон, на который вы смотрите». Звук реагирует мгновенно."),
];
const ENG_SKIP: &[&str] = &["r_aspectratio", "cl_disable_ragdolls", "cloth_update", "props_break_max_pieces_perframe"];

pub type Groups = BTreeMap<String, Vec<(String, String)>>;

/// id группы -> [(параметр, значение)] из шаблона gameinfo.gi.
pub fn eng_groups(lib: &str) -> &'static Groups {
    static C: OnceLock<Groups> = OnceLock::new();
    C.get_or_init(|| {
        let t = std::fs::read_to_string(format!("{lib}/gameinfo_template.gi")).unwrap_or_default().replace("\r\n", "\n");
        let head = regex::Regex::new(r"(?m)^\t\t// ---- (.+?) -+\n").unwrap();
        let kv = regex::Regex::new(r#"(?m)^\s*(?://\s*)?"([^"]+)"\s+"([^"]*)"\s*$"#).unwrap();
        let heads: Vec<_> = head.captures_iter(&t).map(|c| (c.get(0).unwrap().end(), c.get(0).unwrap().start(), c[1].to_string())).collect();
        let mut out = Groups::new();
        for (i, (body_start, _, name)) in heads.iter().enumerate() {
            let end = heads.get(i + 1).map(|h| h.1).unwrap_or(t.len());
            let Some(g) = ENG_GROUPS.iter().find(|g| name.starts_with(g.1)) else { continue };
            let body = t[*body_start..end].split("\"rate\"").next().unwrap_or("");
            let vals = kv.captures_iter(body).filter(|c| !ENG_SKIP.contains(&&c[1])).map(|c| (c[1].to_string(), c[2].to_string())).collect();
            out.insert(g.0.to_string(), vals);
        }
        out
    })
}

/// Настройки из fps.cvars, ключ выбора fps.<id>: (id, название, описание)
pub const FPS_GROUPS: &[(&str, &str, &str)] = &[
    ("shadow", "Убрать тени", "Тени от солнца и ламп не рисуются, остатки в низком разрешении. Картинка заметно более плоская."),
    ("light", "Урезать освещение и постобработку", "Выключены блум, цветокоррекция, затенение углов, глубина резкости, лишние проходы света."),
    ("fx", "Убрать часть частиц и следов", "Меняет вид скиллов: частицы упрощены, часть эффектов пропадает. Выключены следы пуль и эффекты попаданий, может измениться и вид зиплайна."),
    ("detail", "Урезать детали и геометрию", "Меньше памяти под текстуры, раньше отсекаются мелкие объекты, упрощены верёвки и волосы."),
    ("phys", "Урезать физику, ткань и анимацию", "Меньше тел и обломков, ткань не симулируется, физика считается в нескольких потоках."),
    ("ui", "Облегчить интерфейс", "Без размытия и переходов в меню, реже обновляется миникарта, нет 3D-портрета и субтитров."),
    ("sound", "Упростить звук", "Без отражений и перегородок, звук считается в отдельных потоках."),
    ("cpu", "Разгрузить процессор и сеть", "Реже думают боты и крипы, чтение сетевых пакетов в несколько потоков, низкая задержка ввода."),
];

pub fn fps_groups() -> Groups {
    let mut out = Groups::new();
    let mut id = String::new();
    for l in include_str!("fps.cvars").lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        match l.strip_prefix('[') {
            Some(h) => id = h.trim_end_matches(']').to_string(),
            None => if let Some((k, v)) = l.split_once(' ') {
                out.entry(id.clone()).or_default().push((k.to_string(), v.to_string()));
            },
        }
    }
    out
}

/// Частицы: (id, название, описание, префиксы путей)
pub const PGROUPS: &[(&str, &str, &str, &[&str])] = &[
    ("abil", "Способности героев", "Меньше свечения, вспышек, искр и дыма у способностей, сами скиллы остаются видны. Формы и предупреждающие кольца на месте.",
     &["particles/abilities/", "particles/heroes/", "particles/familiar/", "particles/flamethrower/", "models/heroes_wip/"]),
    ("items", "Предметы и усиления", "Эффекты активных предметов, улучшений и модификаторов на героях: вспышки при срабатывании и фоновое свечение.",
     &["particles/items/", "particles/upgrades/", "particles/modifiers/"]),
    ("weap", "Оружие и трассеры", "Вспышки выстрелов, гильзы, трассеры пуль. Что именно остаётся от трасс, выбирается переключателем выше.", &["particles/weapon_fx/"]),
    ("hit", "Попадания, кровь, обломки", "Следы пуль на стенах, облака пыли и осколки, кровь, горение и огонь.",
     &["particles/blood_", "particles/impact", "particles/melee_impact", "particles/burning_fx/", "particles/fire/"]),
    ("map", "Карта и погода", "Туман, пар, дым и блики уличных фонарей, пыль при движении, декорации: остаётся вдвое меньше частиц.",
     &["particles/environment", "particles/event/", "particles/hideout/", "particles/endgame/", "particles/vehicle/", "particles/entity/"]),
    ("npc", "Крипы, боссы, нейтралы", "Эффекты солдат, нейтральных лагерей и боссов; у боссов убирается только когда они стоят или умирают.",
     &["particles/npc/", "particles/creatures/", "particles/trooper/"]),
    ("misc", "Общие и интерфейс", "Общие библиотечные эффекты и частицы интерфейса, которые используют остальные группы.", &[]),
];

pub fn ptracer(id: &str) -> (&'static str, &'static str) {
    match id {
        "stock" => ("Обычные трассы", "Стандартные трассы пуль, без крови и обломков от попаданий по героям."),
        _ => ("Слабые трассы", "Бледные трассы. Нет следов от пуль, крови и эффектов хедшота."),
    }
}

pub fn pgroup(path: &str) -> &'static str {
    PGROUPS.iter().find(|g| g.3.iter().any(|p| path.starts_with(p))).map(|g| g.0).unwrap_or("misc")
}

/// Ткань героев: (имя файла модели, русское имя)
pub const HEROES: &[(&str, &str)] = &[
    ("archer", "Серый Коготь"), ("bebop", "Бибоп"), ("chrono", "Парадокс"), ("magician", "Синклер"), ("mirage", "Мираж"),
    ("nano", "Калико"), ("shiv", "Шив"), ("warden", "Надзиратель"), ("yamato", "Ямато"), ("abrams", "Абрамс"),
    ("dynamo", "Динамо"), ("familiar", "Рем"), ("fencer", "Аполлон"), ("geist", "Леди Гейст"), ("mcginnis", "Макгиннис"),
    ("pocket", "Покет"), ("unicorn", "Селеста"), ("wraith", "Врайт"),
];

/// id значка героя (lib/heroes) для ключа ткани.
pub fn hero_icon(k: &str) -> i64 {
    match k {
        "archer" => 33310, "bebop" => 33307, "chrono" => 33320, "magician" => 36529, "mirage" => 33318, "nano" => 41649, "shiv" => 33323,
        "warden" => 33326, "yamato" => 33328, "abrams" => 33306, "dynamo" => 33308, "familiar" => 42675, "fencer" => 42673, "geist" => 33315,
        "mcginnis" => 33317, "pocket" => 33321, "unicorn" => 42672, _ => 33327,
    }
}

/// id героя для файла пака без ткани или None (служебные файлы).
pub fn cloth_hero(path: &str) -> Option<&'static str> {
    let n = path.strip_suffix(".vmdl_c")?;
    let n = n.rsplit('/').next().unwrap_or(n);
    if n.contains("cloneturret") {
        return Some("magician");
    }
    let n = n.strip_suffix("_wip").unwrap_or(n);
    HEROES.iter().find(|h| h.0 == n).map(|h| h.0)
}

#[cfg(test)]
mod t {
    #[test]
    fn groups() {
        assert_eq!(super::pgroup("particles/items/a.vpcf_c"), "items");
        assert_eq!(super::pgroup("particles/zzz.vpcf_c"), "misc");
        assert_eq!(super::cloth_hero("models/heroes/archer_wip.vmdl_c"), Some("archer"));
        assert_eq!(super::cloth_hero("models/x/cloneturret_a.vmdl_c"), Some("magician"));
        assert_eq!(super::cloth_hero("models/x/a.vmat_c"), None);
    }
}

/// Старые ключи tab.* нужны для чтения сохранённых профилей.
pub const HUD_TABS: &[(&str, &str, &str)] = &[
    ("mm", "Вкладка «Карта»", "Настройки карты в игровом меню HUD++."),
    ("xh", "Вкладка «Прицел»", "Вкладка Прицел и попадания в игровой панели HUD++. Выключено: вкладки в игре нет."),
    ("fov", "Вкладка «FOV»", "Вкладка FOV и зум Виндикты в игровой панели HUD++. Выключено: угол обзора берётся отсюда."),
    ("vo", "Вкладка «Тайминги»", "Вкладка Тайминги в игровой панели HUD++. Выключено: голосовые напоминания настраиваются только здесь."),
    ("col", "Вкладка «Цвета»", "Вкладка Цвета в игровой панели HUD++. Выключено: цвета берутся из приложения."),
];

/// Названия пунктов выбора, у которых нет своей группы в перечнях выше (для списка неприменённого).
const TITLES: &[(&str, &str)] = &[
    ("hud", "HUD++"),
    ("hud.mode", "Общий режим"),
    ("hud.barstyle", "Стиль полосок каста"),
    ("fov", "Угол обзора"),
    ("fov.auto", "Свой угол обзора (FOV)"),
    ("view.dist", "Дальность прорисовки"),
    ("particles", "Урезанные частицы"),
    ("hpbar", "Полоска здоровья"),
    ("fog.off", "Убрать туман"),
    ("phys.props", "Ломающиеся предметы без обломков"),
    ("keep.tex", "Не ухудшать текстуры"),
    ("keep.rugs", "Оставить детали ковров"),
    ("mm.clean", "Упрощённая миникарта"),
    ("mm.bar", "Полоска здоровья на миникарте"),
    ("col.mmF", "Здоровье союзников на миникарте"),
    ("col.mmE", "Здоровье врагов на миникарте"),
    ("col.flash", "Цвет вспышки"),
    ("vin", "Скин и оружие"),
    ("vin.skin", "Скин Виндикты"),
    ("vin.fire", "Выстрелы"),
    ("vin.reload", "Перезарядка Izanagi"),
    ("vin.ult", "Ульта Izanagi"),
    ("vin.aim", "Прицеливание Izanagi"),
    ("vin.scope", "Прицел ульты"),
    ("vin.zoom", "Кратность прицела"),
    ("vin.zoom.std", "Кратность прицела"),
    ("mod.haze", "Хейза: скин"),
    ("mod.haze.voice", "Хейза: озвучка"),
    ("mod.venator", "Венатор: скин"),
    ("mod.violet", "Виолет: мод"),
    ("snow.off", "Убрать снегопад"),
    ("snow.ground", "Снег на земле"),
    ("theme", "Custom HUD colors"),
    ("theme.abil", "Цвет способностей"),
    ("theme.stam", "Цвет стамины"),
    ("theme.ammo", "Цвет патронов"),
    ("theme.points", "Цвет прокачки способностей"),
    ("col.orb", "Цвет летящих душ"),
    ("col.colT1", "Цвет плашек левой команды"),
    ("col.colT2", "Цвет плашек правой команды"),
    ("col.colSo", "Цвет душ"),
    ("col.colLv", "Цвет колбы уровня"),
    ("col.colB1", "Фон портретов левой команды"),
    ("col.colB2", "Фон портретов правой команды"),
    ("voice", "Напоминания о таймерах"),
    ("voice.lead", "За сколько секунд напоминать"),
    ("dmg.size", "Числа урона"),
    ("dmg.still", "Числа урона"),
    ("gfx.preset", "Готовые наборы"),
    ("gfx.scale", "Масштаб рендера"),
    ("gfx.r_citadel_upscaling", "Масштабирование и сглаживание"),
    ("gfx.r_citadel_dlss_settings_mode", "Масштабирование и сглаживание"),
];

/// Пункт выбора по ключу: (раздел или "", название). None: названия нет или оно лежит в данных паков (opt.*).
pub fn title(key: &str) -> Option<(&'static str, &'static str)> {
    if let Some(t) = TITLES.iter().find(|t| t.0 == key) {
        return Some(("", t.1));
    }
    let (kind, id) = key.split_once('.')?;
    let voice = || crate::engine::VOICE.iter().find(|v| v.0.to_string() == id).map(|v| ("Напоминания о таймерах", v.2));
    match kind {
        "hud" => HUD_FEATS.iter().find(|x| x.0 == id).map(|x| ("", x.2)),
        "eng" => ENG_GROUPS.iter().find(|x| x.0 == id).map(|x| ("", x.2)),
        "fps" => FPS_GROUPS.iter().find(|x| x.0 == id).map(|x| ("", x.1)),
        "part" => PGROUPS.iter().find(|x| x.0 == id).map(|x| ("Частицы", x.1)),
        "cloth" => HEROES.iter().find(|x| x.0 == id).map(|x| ("Ткань", x.1)),
        "tab" => HUD_TABS.iter().find(|x| x.0 == id).map(|x| ("", x.1)),
        "gfx" => crate::engine::GFX.iter().find(|x| x.0 == id).map(|x| ("Графика", x.1)),
        "voice" => voice(),
        _ => None,
    }
}

#[test]
fn every_item_has_title() {
    crate::engine::init_paths();
    let mut keys: Vec<String> = crate::engine::off_sel().into_iter().map(|x| x.0).collect();
    if let Ok(t) = std::fs::read_to_string(format!("{}/lib/emvasu_sel.json", env!("CARGO_MANIFEST_DIR"))) {
        keys.extend(serde_json::from_str::<crate::engine::Sel>(&t).unwrap().into_iter().map(|x| x.0));
    }
    let bad: Vec<_> = keys.iter().filter(|k| !k.starts_with("opt.") && *k != "hpbar_rect" && title(k).is_none()).collect();
    assert!(bad.is_empty(), "без названия: {bad:?}");
}
