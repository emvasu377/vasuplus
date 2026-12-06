//! Прослушивание звуков из модов: достаёт mp3 из vsnd_c и играет через Windows MCI.
use crate::{engine, vpk, win};
use std::collections::HashMap;
use std::sync::Mutex;

const BR1: [u32; 16] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0];
const BR2: [u32; 16] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0];

/// Длина кадра mp3 layer 3 в позиции i или 0.
fn frame(b: &[u8], i: usize) -> usize {
    if i + 4 > b.len() || b[i] != 0xFF || (b[i + 1] & 0xE0) != 0xE0 {
        return 0;
    }
    let (ver, layer) = ((b[i + 1] >> 3) & 3, (b[i + 1] >> 1) & 3);
    let (br, sr, pad) = ((b[i + 2] >> 4) as usize, ((b[i + 2] >> 2) & 3) as usize, ((b[i + 2] >> 1) & 1) as usize);
    if ver == 1 || layer != 1 || br == 0 || br == 15 || sr == 3 {
        return 0;
    }
    let rate = if ver == 3 { BR1[br] } else { BR2[br] } as usize * 1000;
    let srate = match ver { 3 => [44100, 48000, 32000][sr], 2 => [22050, 24000, 16000][sr], _ => [11025, 12000, 8000][sr] };
    (if ver == 3 { 144 * rate / srate } else { 72 * rate / srate }) + pad
}

/// Звук после служебных блоков (их размер в первых 4 байтах): mp3 или несжатый 16-бит моно.
pub fn payload(vsnd: &[u8]) -> (&'static str, Vec<u8>) {
    let off = u32::from_le_bytes([vsnd[0], vsnd[1], vsnd[2], vsnd[3]]) as usize;
    let data = &vsnd[off.min(vsnd.len())..];
    let (mut j, mut n) = (0, 0);
    while n < 3 {
        let l = frame(data, j);
        if l == 0 {
            break;
        }
        j += l;
        n += 1;
    }
    if n == 3 {
        return ("mp3", data.to_vec());
    }
    let head = &vsnd[..off.min(vsnd.len())];
    let rate = [48000u32, 44100, 32000, 24000, 22050, 16000].into_iter().find(|r| head.windows(4).any(|w| w == r.to_le_bytes())).unwrap_or(44100);
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for v in [16u32] { out.extend_from_slice(&v.to_le_bytes()); }
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    ("wav", out)
}

pub fn from_lib(vpk_name: &str, path: &str) -> Result<Vec<u8>, String> {
    vpk::read(&format!("{}/{vpk_name}", engine::lib()))?.remove(path).ok_or_else(|| "в моде нет такого звука".into())
}

/// Стандартный звук игры из pak01: послушать «как было».
pub fn from_game(citadel: Option<&str>, path: &str) -> Result<Vec<u8>, String> {
    static C: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None);
    if let Some(d) = C.lock().unwrap().get_or_insert_with(HashMap::new).get(path) {
        return Ok(d.clone());
    }
    let cache = format!("{}/preview/{}", engine::data(), path.replace('/', "_"));
    let data = if let Ok(d) = std::fs::read(&cache) {
        d
    } else {
        let c = citadel.ok_or("папка игры не найдена")?;
        let d = vpk::read_game(&format!("{c}/pak01_dir.vpk"), &[path])?.remove(path).ok_or("в игре нет такого звука")?;
        let _ = std::fs::create_dir_all(format!("{}/preview", engine::data()));
        let _ = std::fs::write(&cache, &d);
        d
    };
    C.lock().unwrap().as_mut().unwrap().insert(path.into(), data.clone());
    Ok(data)
}

pub fn play(vsnd: &[u8]) -> Result<(), String> {
    let (k, d) = payload(vsnd);
    play_raw(k, &d)
}

enum Cmd {
    Play(String, Vec<u8>),
    Stop,
}

/// Все вызовы MCI из одного потока: устройство с псевдонимом живёт в потоке, который его открыл.
fn tx() -> std::sync::mpsc::Sender<Cmd> {
    static T: Mutex<Option<std::sync::mpsc::Sender<Cmd>>> = Mutex::new(None);
    T.lock().unwrap().get_or_insert_with(|| {
        let (t, r) = std::sync::mpsc::channel::<Cmd>();
        std::thread::spawn(move || {
            for c in r {
                win::mci("stop emv");
                win::mci("close emv");
                if let Cmd::Play(kind, data) = c {
                    let p = std::env::temp_dir().join(format!("vasu_preview.{kind}"));
                    if std::fs::write(&p, &data).is_ok() {
                        // mpegvideo (DirectShow) играет и wav, и только он умеет setaudio volume
                        if win::mci(&format!("open \"{}\" type mpegvideo alias emv", p.display())) == 0 {
                            win::mci("setaudio emv volume to 350");
                            win::mci("play emv");
                        }
                    }
                }
            }
        });
        t
    }).clone()
}

pub fn play_raw(kind: &str, data: &[u8]) -> Result<(), String> {
    tx().send(Cmd::Play(kind.into(), data.to_vec())).map_err(|e| e.to_string())
}

pub fn stop() {
    let _ = tx().send(Cmd::Stop);
}
