//! База модов GameBanana для Deadlock: список с фильтрами, картинки и скачивание файла мода.
use crate::engine::http_bytes;
use serde_json::Value;
use std::fs;

const GAME: i64 = 20948;
const API: &str = "https://gamebanana.com/apiv11/";
pub const MOD_CATS: &[(i64, &str)] = &[(0, "Все"), (33295, "Скины"), (31713, "HUD"), (33154, "Модели"), (47611, "Анимации"), (33331, "Геймплей"),
    (37225, "Карты"), (46154, "QoL"), (31710, "Прочее")];
pub const SOUND_CATS: &[(i64, &str)] = &[(0, "Все"), (6270, "Способности"), (6271, "Оружие"), (6282, "Озвучка"), (5843, "Килзвуки"), (5842, "Музыка"),
    (6309, "Предметы"), (6308, "Паки"), (6368, "Движение"), (6310, "События"), (5815, "Прочее")];
pub const SORTS: &[(&str, &str)] = &[("Generic_MostDownloaded", "По скачиваниям"), ("Generic_Newest", "Новые"), ("Generic_LatestUpdated", "Обновлённые")];
/// герои = подкатегории «Скины»; id нужны для фильтра, имена идут и в текстовый поиск
pub const HEROES: &[(i64, &str)] = &[(33306, "Abrams"), (42673, "Apollo"), (49632, "Baba"), (33307, "Bebop"), (41491, "Billy"), (41649, "Calico"), (42672, "Celeste"),
    (49630, "Deadman Danny"), (40060, "Doorman"), (41492, "Drifter"), (33308, "Dynamo"), (42674, "Graves"), (33310, "Grey Talon"),
    (33311, "Haze"), (36472, "Holliday"), (33312, "Infernus"), (33313, "Ivy"), (33314, "Kelvin"), (33315, "Lady Geist"),
    (33316, "Lash"), (33317, "McGinnis"), (41313, "Mina"), (33318, "Mirage"), (33319, "Mo & Krill"), (49633, "Nurse Harrow"),
    (39672, "Paige"), (33320, "Paradox"), (33321, "Pocket"), (49629, "Rat King"), (42675, "Rem"), (33322, "Seven"),
    (33323, "Shiv"), (42671, "Silver"), (36529, "Sinclair"), (49634, "Solomon"), (42676, "Venator"), (39980, "Victor"),
    (33324, "Vindicta"), (49631, "Violet"), (33325, "Viscous"), (33330, "Vyper"), (33326, "Warden"), (33327, "Wraith"), (33328, "Yamato")];

type R<T> = Result<T, String>;

pub fn get(url: &str) -> R<Vec<u8>> {
    http_bytes(url, 30, &mut |_, _| {})
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

pub fn api(path: &str, q: &[(&str, String)]) -> R<Value> {
    let qs: Vec<String> = q.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect();
    serde_json::from_slice(&get(&format!("{API}{path}?{}", qs.join("&")))?).map_err(|e| e.to_string())
}

fn one(kind: &str, cat: i64, hero: i64, text: &str, sort: &str, page: i64, per: i64) -> R<(Vec<Value>, i64)> {
    let mut q = vec![("_nPage", page.to_string()), ("_nPerpage", per.to_string())];
    let r = if !text.is_empty() {
        q.extend([("_sSearchString", text.to_string()), ("_sModelName", kind.to_string()), ("_idGameRow", GAME.to_string())]);
        api("Util/Search/Results", &q)?
    } else {
        q.extend([("_aFilters[Generic_Game]", GAME.to_string()), ("_sSort", sort.to_string())]);
        if hero != 0 || cat != 0 {
            q.push(("_aFilters[Generic_Category]", if hero != 0 { hero } else { cat }.to_string()));
        }
        api(&format!("{kind}/Index"), &q)?
    };
    let recs = r["_aRecords"].as_array().cloned().unwrap_or_default();
    Ok((recs, r["_aMetadata"]["_nRecordCount"].as_i64().unwrap_or(0)))
}

fn sortkey(sort: &str) -> &'static str {
    match sort {
        "Generic_Newest" => "_tsDateAdded",
        "Generic_LatestUpdated" => "_tsDateUpdated",
        _ => "_nViewCount",
    }
}

/// kind: "Mod" или "Sound"; heroes: id героев (несколько = объединение). -> (записи, всего).
pub fn search(kind: &str, cat: i64, heroes: &[i64], text: &str, sort: &str, page: i64, per: i64, adult: bool) -> R<(Vec<Value>, i64)> {
    let skins = kind == "Mod" && (cat == 0 || cat == 33295);
    let (mut recs, mut total) = (Vec::new(), 0);
    if heroes.is_empty() {
        (recs, total) = one(kind, cat, 0, text, sort, page, per)?;
    } else {
        let each = if heroes.len() > 1 { (per / heroes.len() as i64 + 1).max(3) } else { per };
        for h in heroes {
            let (r, n) = if skins && text.is_empty() {
                one(kind, 0, *h, "", sort, page, each)?
            } else {
                let name = HEROES.iter().find(|x| x.0 == *h).map(|x| x.1).unwrap_or("");
                one(kind, cat, 0, format!("{name} {text}").trim(), sort, page, each)?
            };
            recs.extend(r);
            total += n;
        }
        if skins && text.is_empty() {
            let k = sortkey(sort);
            recs.sort_by_key(|x| std::cmp::Reverse(x[k].as_i64().unwrap_or(0)));
        }
    }
    let mut seen = std::collections::HashSet::new();
    let out = recs.into_iter().filter(|x| (adult || !x["_bHasContentRatings"].as_bool().unwrap_or(false)) && seen.insert(x["_idRow"].as_i64().unwrap_or(0))).collect();
    Ok((out, total))
}

/// Миниатюра записи в файл dst; false, если у мода нет картинки.
pub fn thumb(rec: &Value, dst: &str) -> R<bool> {
    let Some(im) = rec["_aPreviewMedia"]["_aImages"].as_array().and_then(|a| a.first()) else { return Ok(false) };
    let file = im["_sFile530"].as_str().or(im["_sFile"].as_str()).unwrap_or("");
    let u = format!("{}/{file}", im["_sBaseUrl"].as_str().unwrap_or(""));
    fs::write(dst, get(&u)?).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Первая картинка из профиля мода в файл dst.
pub fn shot(kind: &str, rid: i64, dst: &str) -> R<()> {
    if thumb(&api(&format!("{kind}/{rid}/ProfilePage"), &[])?, dst)? { Ok(()) } else { Err("нет картинки".into()) }
}

/// Файлы мода: [(имя, размер, ссылка)].
pub fn files(kind: &str, rid: i64) -> R<Vec<(String, u64, String)>> {
    let p = api(&format!("{kind}/{rid}/ProfilePage"), &[])?;
    Ok(p["_aFiles"].as_array().map(|a| a.iter().map(|f| (f["_sFile"].as_str().unwrap_or("").to_string(), f["_nFilesize"].as_u64().unwrap_or(0),
        f["_sDownloadUrl"].as_str().unwrap_or("").to_string())).collect()).unwrap_or_default())
}

pub fn download(url: &str, dst: &str, prog: &mut dyn FnMut(u64, u64)) -> R<()> {
    fs::write(dst, http_bytes(url, 600, prog)?).map_err(|e| e.to_string())
}
