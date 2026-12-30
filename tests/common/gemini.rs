//! Tiruan suara Gemini untuk tes. Bentuknya mengikuti dokumen Google 31 Desember 2026. Tidak menyentuh internet.
#![allow(dead_code)]
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const KUNCI: &str = "AQ.kunci-uji_0123456789abcdef";

#[derive(Clone)]
pub enum Balas {
    /// Suara sepanjang ini, dalam detik.
    Suara(f64),
    /// PCM tanpa kepala WAV.
    Mentah(f64),
    Tolak(u16, &'static str, &'static str),
    /// Berhasil, tetapi isinya tidak ada suaranya.
    Kosong,
    /// Suaranya terpotong batas model.
    Terpotong,
    /// Bukan suara, walaupun mengaku WAV.
    Rusak,
    /// Sambungan putus di tengah jawaban.
    Putus,
    /// Baru menjawab setelah sekian detik.
    Lambat(f64),
}
pub struct Permintaan {
    pub baris: String,
    pub kepala: String,
    pub isi: Value,
}
#[derive(Clone)]
pub struct Tiruan {
    pub url: String,
    pub lihat: Arc<Mutex<Vec<Permintaan>>>,
    pub balas: Arc<Mutex<Vec<Balas>>>,
    /// Jawaban untuk pemeriksaan kunci: status dan isi `error`. Kosong = diterima.
    pub periksa: Arc<Mutex<Option<(u16, Value)>>>,
}
impl Tiruan {
    /// Balasan dipakai berurutan; setelah habis, suara satu detik.
    pub fn baru(balas: Vec<Balas>) -> Tiruan {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let t = Tiruan { url: format!("http://{}/v1beta", l.local_addr().unwrap()), lihat: Default::default(), balas: Arc::new(Mutex::new(balas)), periksa: Default::default() };
        let me = t.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let me = me.clone();
                std::thread::spawn(move || me.layani(s.unwrap()));
            }
        });
        t
    }
    /// Teks yang diminta untuk diucapkan, berurutan.
    pub fn teks(&self) -> Vec<String> {
        self.lihat.lock().unwrap().iter().filter(|p| p.baris.starts_with("POST")).map(|p| p.isi["input"][0]["content"][0]["text"].as_str().unwrap().to_string()).collect()
    }
    fn layani(&self, mut s: std::net::TcpStream) {
        let mut r = BufReader::new(s.try_clone().unwrap());
        let (mut baris, mut kepala, mut len) = (String::new(), String::new(), 0);
        if r.read_line(&mut baris).unwrap_or(0) == 0 {
            return;
        }
        loop {
            let mut l = String::new();
            r.read_line(&mut l).unwrap();
            if l.trim().is_empty() {
                break;
            }
            if let Some(v) = l.to_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap();
            }
            kepala += &l;
        }
        let mut b = vec![0; len];
        r.read_exact(&mut b).unwrap();
        let benar = kepala.lines().any(|l| l.split_once(':').is_some_and(|(k, v)| k.eq_ignore_ascii_case("x-goog-api-key") && v.trim() == KUNCI));
        let periksa = baris.starts_with("GET");
        self.lihat.lock().unwrap().push(Permintaan { baris, kepala, isi: serde_json::from_slice(&b).unwrap_or_default() });
        let balas = if !benar {
            Balas::Tolak(401, "authentication", "The API key is missing, invalid, or expired.")
        } else if periksa {
            return match self.periksa.lock().unwrap().clone() {
                Some((st, e)) => kirim(&mut s, st, &json!({"error": e}).to_string()),
                None => kirim(&mut s, 200, &json!({"models": []}).to_string()),
            };
        } else {
            let mut v = self.balas.lock().unwrap();
            if v.is_empty() { Balas::Suara(1.0) } else { v.remove(0) }
        };
        let jawab = |mime: &str, data: &[u8], status: &str| json!({"id": "", "status": status, "steps": [{"type": "model_output", "content": [{"type": "audio", "mime_type": mime, "data": cancut::llm::base64(data)}]}]}).to_string();
        let isi = match balas {
            Balas::Suara(d) => jawab("audio/wav", &wav(d), "completed"),
            Balas::Mentah(d) => jawab("audio/l16", &wav(d)[44..], "completed"),
            Balas::Terpotong => jawab("audio/wav", &wav(1.0), "incomplete"),
            Balas::Rusak => jawab("audio/wav", b"RIFFbukan suara", "completed"),
            Balas::Kosong => json!({"status": "completed", "steps": [{"type": "model_output", "content": [{"type": "text", "text": "maaf"}]}]}).to_string(),
            Balas::Lambat(d) => {
                std::thread::sleep(Duration::from_secs_f64(d));
                jawab("audio/wav", &wav(1.0), "completed")
            }
            Balas::Tolak(st, kode, pesan) => return kirim(&mut s, st, &json!({"error": {"code": kode, "message": pesan}}).to_string()),
            Balas::Putus => {
                let j = jawab("audio/wav", &wav(1.0), "completed");
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", j.len(), &j[..j.len() / 2]);
                return;
            }
        };
        kirim(&mut s, 200, &isi);
    }
}
fn kirim(s: &mut std::net::TcpStream, st: u16, isi: &str) {
    let _ = write!(s, "HTTP/1.1 {st} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{isi}", isi.len());
}
/// Nada 440 Hz, 24 kHz mono 16 bit, dengan kepala WAV 44 byte.
pub fn wav(detik: f64) -> Vec<u8> {
    let n = (24000.0 * detik) as u32;
    let mut b = vec![];
    b.extend(b"RIFF");
    b.extend((36 + n * 2).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    b.extend(24000u32.to_le_bytes());
    b.extend(48000u32.to_le_bytes());
    b.extend(b"\x02\0\x10\0data");
    b.extend((n * 2).to_le_bytes());
    for i in 0..n {
        b.extend((((i as f32 * 440.0 * std::f32::consts::TAU / 24000.0).sin() * 12000.0) as i16).to_le_bytes());
    }
    b
}
