//! Перенос отдельных правил HUD++ в ресурсы CustomLock 1.52.
use super::*;

const CONTEXT: &str = "panorama/layout/citadel_ui_context_menu_player.vxml_c";
const GUN: &str = "panorama/styles/ability_hud_elements/element_gun.vcss_c";
const TOP: &str = "panorama/styles/citadel_hud_top_bar.vcss_c";
const MAP: &str = "panorama/styles/hud_minimap.vcss_c";
const DAMAGE: &str = "panorama/styles/hud_event_indicator.vcss_c";
const HUD: &str = "panorama/styles/hud.vcss_c";

/// Толщина полоски здоровья на миникарте: номер в меню игры = место в списке.
pub(super) const BARS: [&str; 4] = ["thin", "std", "thick", "round"];

// Прицел HUD++ ставит скрипт: размеры, цвета и картинка у панелей свои. Здесь
// только когда что видно. Без класса HudppXh ничего своего не показываем.
const XHAIR: &str = "
.VasuHitTint #hit_markers .hit_marker { wash-color: #FFFFFF; }
.VasuHitBody, .VasuHitHead { visibility: collapse; width: 100%; height: 100%; }
.VasuHitTint .show_hit_marker .VasuHitBody { visibility: visible; }
.VasuHitTint .show_crit_hit_marker .VasuHitHead { visibility: visible; }
#HudppXhBox, #HudppXhFlash, #HudppXhFlashCrit { visibility: collapse; }
.HudppXh #HudppXhBox { visibility: visible; }
.HudppXh #hit_markers { pre-transform-scale2d: 1; }
.excluded #HudppXhDot, .attack_disabled #HudppXhDot, .disarmed #HudppXhDot, .stunned #HudppXhDot { visibility: collapse; }
";
// Упрощённая карта без размеров и места из HUD++: их задаёт HUD Drag.
const CLEAN_MAP: &str = "
.HudppCleanMM #HudMinimapContainer { background-color: #00000000; world-blur: none; }
.HudppCleanMM #hud_minimap { background-color: #00000000; border-radius: 0%; }
.HudppCleanMM #minimap_blur, .HudppCleanMM #minimap_frame, .HudppCleanMM #minimap_frame_lanes { visibility: collapse; }
";

// Карту двигает CustomLock. Берём из HUD++ только таймеры мостов, без размеров
// и положения самой карты. Остальные цели идут одной строкой у верхнего края.
const MAP_TIMERS: &str = "
#CMTimersRoot { width: 100%; height: 100%; }
#CMTimerLeft { margin-left: -36%; }
#CMTimerRight { margin-left: 36%; }
#CMTimersRoot .CMTimerLabel, #HudppTimes Label { text-shadow: 0px 0px 0px 3.0 #10130D; }
#HudppTimes { horizontal-align: center; vertical-align: top; flow-children: right; z-index: 9999; }
#HudppTimes .HudppTime { flow-children: right; margin: 0px 2px; padding: 1px 4px; background-color: #10130DBB; border-radius: 4px; }
#HudppTimes .HudppTimeIcon { width: 14px; height: 14px; vertical-align: center; background-size: contain; background-repeat: no-repeat; background-position: center; }
#HudppTimes Label { margin-left: 3px; font-size: 13px; font-weight: bold; color: #FFFFFF; vertical-align: center; }
#HudppTimes .yellow Label { color: #FFD24D; }
#HudppTimes .red Label { color: #FF5A4A; }
#HudppTimes.HudppTimesOff, #minimap_persp.gDetailView #HudppTimes, #minimap_persp.gScoreboardOpen #HudppTimes, #minimap_persp.gAbilityUpgradeMenu #HudppTimes { visibility: collapse; }
";

fn resource<'a>(files: &'a vpk::Files, path: &str) -> R<&'a [u8]> {
    files.get(path).map(Vec::as_slice).ok_or_else(|| format!("CustomLock: нет {path}"))
}

// Перед текстом DATA идут CRC, число картинок и пары (путь с нулём, 8 байт).
// Оставляем таблицу, RERL и остальные блоки исходного ресурса без изменений.
fn css_start(data: &[u8]) -> Option<usize> {
    let count = u16::from_le_bytes(data.get(4..6)?.try_into().ok()?);
    let mut pos = 6;
    for _ in 0..count {
        pos += data.get(pos..)?.iter().position(|&b| b == 0)? + 9;
    }
    (pos <= data.len()).then_some(pos)
}

fn css(data: &[u8]) -> R<String> {
    let (_, bytes) = vres::blocks(data).into_iter().find(|(k, _)| k == "DATA").ok_or("в стиле нет DATA")?;
    let start = css_start(&bytes).ok_or("повреждена таблица картинок стиля")?;
    String::from_utf8(bytes[start..].to_vec()).map_err(|e| e.to_string())
}

fn write_css(data: &[u8], rules: &str, append: bool) -> R<Vec<u8>> {
    let mut blocks = vres::blocks(data);
    let (_, bytes) = blocks.iter_mut().find(|(k, _)| k == "DATA").ok_or("в стиле нет DATA")?;
    let start = css_start(bytes).ok_or("повреждена таблица картинок стиля")?;
    if append {
        bytes.push(b'\n');
    } else {
        bytes.truncate(start);
    }
    bytes.extend_from_slice(rules.as_bytes());
    let crc = crc32fast::hash(&bytes[start..]);
    bytes[..4].copy_from_slice(&crc.to_le_bytes());
    Ok(vres::container(data, &blocks))
}

fn append(files: &mut vpk::Files, path: &str, rules: &str) -> R<()> {
    let patched = write_css(resource(files, path)?, rules, true)?;
    files.insert(path.into(), patched);
    Ok(())
}

fn tail<'a>(text: &'a str, marker: &str) -> R<&'a str> {
    text.find(marker).map(|i| &text[i..]).ok_or_else(|| format!("в стиле HUD++ нет {marker}"))
}

fn between<'a>(text: &'a str, from: &str, to: &str) -> R<&'a str> {
    let part = tail(text, from)?;
    part.find(to).map(|i| &part[..i]).ok_or_else(|| format!("в стиле HUD++ нет {to}"))
}

// Из hitmarker_d22d8 нужны только размеры, тени и положение четырёх штрихов.
// Цвета, прицел и правила оружия остаются у CustomLock.
fn hit_geometry(data: &[u8]) -> R<String> {
    let mut out = String::new();
    let source = css(data)?;
    for rule in source.split('}') {
        let Some((selector, body)) = rule.split_once('{') else { continue };
        let selector = selector.trim();
        let corner = match selector {
            ".show_hit_marker .hit_marker" | ".show_crit_hit_marker .hit_marker" => false,
            "#TopLeftHitMarker.hit_marker" | "#TopRightHitMarker.hit_marker"
            | "#BottomLeftHitMarker.hit_marker" | "#BottomRightHitMarker.hit_marker" => true,
            _ => continue,
        };
        out.push_str(&format!("\n{selector} {{"));
        for decl in body.split(';') {
            let Some((key, value)) = decl.split_once(':') else { continue };
            if matches!((corner, key.trim()), (true, "transform") | (false, "width" | "height" | "box-shadow")) {
                out.push_str(&format!(" {}: {};", key.trim(), value.trim()));
            }
        }
        out.push_str(" }");
    }
    if out.is_empty() {
        return Err("hitmarker: не найдены правила .hit_marker".into());
    }
    Ok(out)
}

// layouts::fix переносит именованные узлы. Временная копия защищает рабочий
// макет: fix удаляет его из карты, если не смог прочитать одно из деревьев.
fn merge_layout(path: &str, base: &[u8], donor: Vec<u8>) -> R<Vec<u8>> {
    let mut dst = vpk::Files::from([(path.into(), base.to_vec())]);
    let src = vpk::Files::from([(path.into(), donor)]);
    let (added, removed) = crate::layouts::fix(&mut dst, &src);
    if removed != 0 || added == 0 {
        return Err(format!("CustomLock: не удалось объединить {path}"));
    }
    dst.remove(path).ok_or_else(|| format!("CustomLock: нет {path}"))
}

pub(super) fn add(
    files: &mut vpk::Files,
    hud: &mut vpk::Files,
    sel: &Sel,
    rank: Option<Vec<u8>>,
    hit: Option<Vec<u8>>,
) -> R<()> {
    if let Some(rank) = rank {
        let merged = merge_layout(CONTEXT, resource(files, CONTEXT)?, rank)?;
        files.insert(CONTEXT.into(), merged);
    }
    if b(sel, "hpbar_rect") {
        append(files, HP_STYLE, HP_NUMBERS)?;
    }

    let mut gun = match hit {
        Some(data) => hit_geometry(&data)?,
        None => String::new(),
    };
    // Размеры шрифта и ширины при 100% взяты из element_gun CustomLock.
    for n in (50..=250).step_by(10).filter(|&n| n != 100) {
        gun += &format!("\n.HudppAC{n} .weapon_ammo {{ font-size: {}px; width: {}px; }}", 16 * n / 100, 32 * n / 100);
        gun += &format!("\n.HudppAM{n} .weapon_ammo_max {{ font-size: {}px; width: {}px; }}", 16 * n / 100, 50 * n / 100);
    }
    let cross = css(resource(hud, GUN)?)?;
    gun += XHAIR;
    gun += between(&cross, ".HudppXh #Dot,", ".HudppXh #HudppXhDot, .HudppXh #HudppXhFlash, .HudppXh #HudppXhFlashCrit { background-image")?;
    append(files, GUN, &gun)?;
    for n in 1..=29 {
        let path = format!("panorama/images/crosshair/styles/style_{n:02}.vtex_c");
        let image = resource(hud, &path)?.to_vec();
        files.insert(path, image);
    }
    files.insert(DAMAGE.into(), write_css(resource(hud, DAMAGE)?, &damage_css(), true)?);

    let top = css(resource(hud, TOP)?)?;
    let mut player = top.lines().filter(|s| s.trim_start().starts_with(".HudppMissing ")).collect::<Vec<_>>().join("\n");
    if player.is_empty() {
        return Err("HUD++: нет правил HudppMissing".into());
    }
    let clean = css(resource(hud, "panorama/styles/clean_topbar.vcss_c")?)?;
    player.push('\n');
    player.push_str(tail(&clean, ".HudppName {")?);
    append(files, TOP, &player)?;

    let map = css(resource(hud, MAP)?)?;
    let mut rings = tail(&map, "#HudppRingBar, #HudppRingBack {")?.to_owned();
    for (n, bar) in BARS.iter().enumerate() {
        rings += &ring_css(bar, [None, None]).replace(".HudppRings", &format!(".HudppRB{n}.HudppRings"));
    }
    rings += CLEAN_MAP;
    rings += between(&map, ".HudppCleanMM .HudMinimap .midImage", ".HudppMB0 ")?;
    append(files, MAP, &rings)?;
    let minimap = css(resource(hud, "panorama/styles/clean_minimap.vcss_c")?)?;
    let bridge = between(&minimap, "#CMTimersRoot{", "#gameplay_hud #HudppMMGhost {")?;
    // Не распространять утилитарный класс .cm-hidden на всю панель HUD.
    let bridge = bridge.replace(".cm-hidden{", "#CMTimersRoot.cm-hidden, #CMTimersRoot .cm-hidden{");
    append(files, HUD, &format!("{CLEAN_MAP}\n{bridge}\n{MAP_TIMERS}"))?;
    // Keep native CustomLock ability layouts intact. Mixing HUD++ cast bars
    // into element_progress_bar_text makes Source 2 abort during HUD load.
    Ok(())
}
