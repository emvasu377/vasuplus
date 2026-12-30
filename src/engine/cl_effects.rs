//! Panorama can recolour panels live. Only the desktop app can rebuild particles
//! and generic_data. Import two requested colours, never commands or file names.
use super::{Engine, Sel};
use std::io::{Read, Seek, SeekFrom};
use std::time::{SystemTime, UNIX_EPOCH};

fn request(line: &str) -> Option<(u64, &str, &str)> {
    let (prefix, payload) = line.split_once("[PanoramaScript] [VASU+ Effects] ")?;
    if !prefix.bytes().all(|b| b.is_ascii_digit() || b"/ :.-".contains(&b)) { return None; }
    let mut args = payload.split_ascii_whitespace();
    let id = args.next()?.parse().ok()?;
    let colour = |s| match s {
        "-" => Some(""),
        _ if s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|c| c.is_ascii_hexdigit()) => Some(s),
        _ => None,
    };
    let orb = colour(args.next()?)?;
    let flash = colour(args.next()?)?;
    if args.next().is_some() { return None; }
    Some((id, orb, flash))
}

fn read_request(dir: &str, last: u64) -> Option<(u64, String, String)> {
    if dir.is_empty() { return None; }
    let mut file = std::fs::File::open(std::path::Path::new(dir).join("console.log")).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(4 << 20))).ok()?;
    let mut bytes = Vec::new();
    file.take(4 << 20).read_to_end(&mut bytes).ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
    let text = String::from_utf8_lossy(&bytes);
    let (id, orb, flash) = text.lines().rev().filter_map(request)
        .find(|(id, _, _)| *id > last && *id <= now && now - id < 7 * 86_400_000)?;
    Some((id, orb.to_owned(), flash.to_owned()))
}

impl Engine {
    pub(crate) fn take_hud_effects(&mut self, sel: &mut Sel) -> bool {
        let last = self.state["hud_effects_at"].as_u64().unwrap_or(0);
        let Some((id, orb, flash)) = read_request(&self.citadel, last) else { return false };
        self.state["hud_effects_at"] = id.into();
        sel.insert("col.orb".into(), orb.into());
        sel.insert("col.flash".into(), flash.into());
        true
    }
}

#[test]
fn only_two_colours_from_panorama() {
    let line = "12/30 20:48:41 [PanoramaScript] [VASU+ Effects] 1798640151001 #F471aB -";
    assert_eq!(request(line), Some((1798640151001, "#F471aB", "")));
    for bad in ["#123", "#FFFFFF ignored", "1234567", "#AAZZ11", "#01234567"] {
        assert!(request(&line.replace("#F471aB", bad)).is_none());
    }
    assert!(request(&format!("[Chat] {line}")).is_none());
    assert!(request(&line.replace(" -", "")).is_none());
}
