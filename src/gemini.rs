//! Suara Gemini untuk "Teks jadi suara", memakai API key milik pengguna sendiri.
//! Kuncinya terpisah dari kunci Agent AI dan hanya dikirim lewat kepala permintaan.
//! Bentuk permintaan: https://aistudio.google.com/docs/speech-generation (dibaca 31 Desember 2026).
use crate::model::{TPS, Ticks};
use crate::secrets;
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

pub const MODEL: &str = "gemini-3.8-flash-tts";
pub const NAMA_KUNCI: &str = "suara-gemini";
pub const HALAMAN_KUNCI: &str = "https://aistudio.google.com/apikey";
const ALAMAT: &str = "https://generativelanguage.googleapis.com/v1beta";
/// Panjang satu permintaan. Batas model 16.384 token keluaran, sekitar 10 menit suara.
const PANJANG: usize = 3000;

/// Suara bawaan Gemini dan sifatnya menurut Google.
pub const SUARA: [(&str, &str); 30] = [
    ("Kore", "tegas"),
    ("Puck", "riang"),
    ("Zephyr", "cerah"),
    ("Charon", "informatif"),
    ("Fenrir", "bersemangat"),
    ("Leda", "muda"),
    ("Orus", "tegas"),
    ("Aoede", "ringan"),
    ("Callirrhoe", "santai"),
    ("Autonoe", "cerah"),
    ("Enceladus", "lirih"),
    ("Iapetus", "jernih"),
    ("Umbriel", "santai"),
    ("Algieba", "halus"),
    ("Despina", "halus"),
    ("Erinome", "jernih"),
    ("Algenib", "serak"),
    ("Rasalgethi", "informatif"),
    ("Laomedeia", "riang"),
    ("Achernar", "lembut"),
    ("Alnilam", "tegas"),
    ("Schedar", "rata"),
    ("Gacrux", "dewasa"),
    ("Pulcherrima", "lugas"),
    ("Achird", "ramah"),
    ("Zubenelgenubi", "kasual"),
    ("Vindemiatrix", "kalem"),
    ("Sadachbia", "lincah"),
    ("Sadaltager", "berwawasan"),
    ("Sulafat", "hangat"),
];
/// Nama gaya dan isi kolom `style`. Google menyarankan gaya yang pendek, atau kosong.
pub const GAYA: [(&str, &str); 9] = [
    ("Biasa", ""),
    ("Ceria", "cheerful and friendly"),
    ("Tenang", "calm and relaxed"),
    ("Semangat", "energetic and enthusiastic"),
    ("Hangat", "warm and reassuring"),
    ("Serius", "serious and steady"),
    ("Sedih", "sad and quiet"),
    ("Berbisik", "whispering"),
    ("Seperti pembaca berita", "clear, professional news delivery"),
];
/// Kalimat untuk tombol dengar contoh.
pub const CONTOH: &str = "Halo, ini contoh suara untuk video kamu.";

fn nama_kunci() -> String {
    // Hanya di versi uji, supaya tes tidak menyentuh kunci pengguna.
    if cfg!(debug_assertions)
        && let Ok(n) = std::env::var("CANCUT_SUARA_GEMINI_KUNCI")
    {
        return n;
    }
    NAMA_KUNCI.into()
}
fn alamat() -> String {
    // Hanya di versi uji: di versi rilis, kunci tidak boleh bisa dibelokkan ke alamat lain.
    if cfg!(debug_assertions)
        && let Ok(u) = std::env::var("CANCUT_SUARA_GEMINI_URL")
    {
        return u;
    }
    ALAMAT.into()
}
pub fn ada_kunci() -> bool {
    secrets::load(&nama_kunci()).is_some()
}
pub fn hapus_kunci() -> Result<()> {
    secrets::delete(&nama_kunci())
}
/// Teks dari papan klip yang bentuknya masuk akal sebagai API key. Yang lain ditolak di sini,
/// supaya isi papan klip yang salah salin tidak ikut terkirim.
pub fn rapikan_kunci(s: &str) -> Result<String> {
    let s = s.trim();
    let ok = (20..=300).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) && s.bytes().any(|b| b.is_ascii_digit());
    ensure!(ok, "Yang disalin bukan API key. Salin kuncinya di Google AI Studio, lalu tekan Tempel lagi.");
    Ok(s.into())
}

/// Tag suara Gemini memakai `<...>` dan `|...|`; tanda itu dibuang supaya isi teks hanya dibaca.
fn polos(teks: &str) -> String {
    teks.replace(['<', '>', '|'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Potong teks panjang di akhir kalimat, atau di antara kata bila kalimatnya terlalu panjang.
fn potong(teks: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut sisa = teks;
    while let Some((batas, _)) = sisa.char_indices().nth(PANJANG) {
        let s = &sisa[..batas];
        let spasi = |f: &dyn Fn(&str) -> bool| s.rmatch_indices(' ').map(|x| x.0).find(|i| *i > 0 && f(&s[..*i]));
        let i = spasi(&|a| a.ends_with(['.', '!', '?', '…', ':', ';'])).or_else(|| spasi(&|_| true)).unwrap_or(batas);
        out.push(s[..i].into());
        sisa = sisa[i..].trim_start();
    }
    if !sisa.is_empty() {
        out.push(sisa.into());
    }
    out
}
/// Gabungkan baris subtitle sampai kalimatnya selesai, supaya satu video tidak menghabiskan jatah.
/// Tiap gabungan tetap mulai pada waktu baris pertamanya: (mulai, ruang yang tersedia, teks).
pub fn kelompok(v: &[(Ticks, Option<Ticks>, String)]) -> Vec<(Ticks, Option<Ticks>, String)> {
    let mut out: Vec<(Ticks, Option<Ticks>, String)> = vec![];
    let mut sambung = false;
    for (at, ruang, teks) in v {
        let teks = teks.split_whitespace().collect::<Vec<_>>().join(" ");
        match out.last_mut().filter(|_| sambung) {
            Some(g) => {
                g.2 = format!("{} {teks}", g.2);
                g.1 = ruang.map(|r| at + r - g.0);
            }
            None => out.push((*at, *ruang, teks)),
        }
        let g = out.last().unwrap();
        sambung = !g.2.ends_with(['.', '!', '?', '…']) && ruang.is_some_and(|r| r < TPS * 4) && g.1.is_some_and(|r| r < TPS * 8);
    }
    out
}

/// Sambungan ke Gemini. Sengaja tanpa `Debug`, supaya kuncinya tidak bisa tercetak.
#[derive(Clone)]
pub struct Gemini {
    alamat: String,
    kunci: String,
}
impl Gemini {
    pub fn di(alamat: &str, kunci: &str) -> Gemini {
        Gemini { alamat: alamat.trim_end_matches('/').into(), kunci: kunci.into() }
    }
    pub fn tersimpan() -> Option<Gemini> {
        Some(Self::di(&alamat(), &secrets::load(&nama_kunci())?))
    }
    /// Periksa kunci ke Google, dan simpan hanya bila diterima.
    pub fn pasang(kunci: &str, batal: &AtomicBool) -> Result<()> {
        let kunci = rapikan_kunci(kunci)?;
        Self::di(&alamat(), &kunci).periksa(batal)?;
        secrets::save(&nama_kunci(), &kunci)
    }
    /// Daftar model hanya memeriksa kuncinya; tidak memakai jatah.
    pub fn periksa(&self, batal: &AtomicBool) -> Result<()> {
        self.kirim("models?pageSize=1", None, batal).map(|_| ())
    }

    fn kirim(&self, jalur: &str, isi: Option<Value>, batal: &AtomicBool) -> Result<Value> {
        let (url, kunci) = (format!("{}/{jalur}", self.alamat), self.kunci.clone());
        let periksa = isi.is_none();
        let (tx, rx) = std::sync::mpsc::channel();
        // Di utas sendiri, supaya Batal langsung berlaku walaupun Google belum menjawab.
        std::thread::spawn(move || {
            let r = (|| -> Result<(u16, Vec<u8>)> {
                // Pengalihan tidak diikuti, supaya kunci dan teks tidak pindah ke alamat lain.
                let a: ureq::Agent = ureq::Agent::config_builder().https_only(url.starts_with("https://")).max_redirects(0).http_status_as_error(false).timeout_connect(Some(Duration::from_secs(15))).timeout_global(Some(Duration::from_secs(600))).build().into();
                let r = match &isi {
                    Some(b) => a.post(&url).header("x-goog-api-key", &kunci).send_json(b),
                    None => a.get(&url).header("x-goog-api-key", &kunci).call(),
                };
                let mut r = r.map_err(|_| anyhow!("Tidak bisa terhubung ke Google. Periksa sambungan internet, lalu coba lagi."))?;
                let b = r.body_mut().with_config().limit(100 << 20).read_to_vec().map_err(|_| anyhow!("Sambungan terputus sebelum jawabannya selesai diterima. Coba lagi."))?;
                Ok((r.status().as_u16(), b))
            })();
            let _ = tx.send(r);
        });
        let (st, b) = loop {
            if batal.load(Relaxed) {
                bail!("Dibatalkan");
            }
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(r) => break r?,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => bail!("Permintaan ke Google gagal dijalankan"),
            }
        };
        let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        if !(200..300).contains(&st) || v["error"].is_object() {
            bail!(galat(st, &v["error"], periksa));
        }
        Ok(v)
    }

    /// Ucapkan `teks` ke file WAV di `dir`. Yang sudah pernah dibuat diambil dari simpanan.
    pub fn ucapkan(&self, dir: &Path, teks: &str, suara: &str, gaya: &str, batal: &AtomicBool) -> Result<PathBuf> {
        let teks = polos(teks);
        ensure!(!teks.is_empty(), "Tulis dulu kalimatnya");
        std::fs::create_dir_all(dir)?;
        let bagian = potong(&teks);
        if let [satu] = &bagian[..] {
            return self.bagian(dir, satu, suara, gaya, batal);
        }
        let out = dir.join(nama(&["gabung", suara, gaya, &teks]));
        if !out.exists() {
            let (mut pcm, mut laju) = (vec![], 0);
            for b in &bagian {
                let f = std::fs::read(self.bagian(dir, b, suara, gaya, batal)?)?;
                let (l, d) = baca_wav(&f).context("Suara di simpanan rusak")?;
                ensure!(laju == 0 || laju == l, "Bagian suaranya tidak sejenis");
                laju = l;
                pcm.extend_from_slice(d);
            }
            simpan_wav(&out, laju, &pcm)?;
        }
        Ok(out)
    }
    fn bagian(&self, dir: &Path, teks: &str, suara: &str, gaya: &str, batal: &AtomicBool) -> Result<PathBuf> {
        let out = dir.join(nama(&["satu", suara, gaya, teks]));
        if out.exists() {
            return Ok(out);
        }
        let mut isi = json!({"type": "text", "text": teks});
        if !gaya.is_empty() {
            isi["annotations"] = json!([{"type": "speech_metadata", "style": gaya}]);
        }
        let v = self.kirim(
            "interactions",
            Some(json!({
                "model": MODEL,
                // Tidak perlu disimpan di riwayat API pengguna.
                "store": false,
                "input": [{"type": "user_input", "content": [isi]}],
                "response_format": {"type": "audio"},
                "generation_config": {"speech_config": [{"voice": suara}]},
            })),
            batal,
        )?;
        ensure!(v["status"] != "incomplete", "Suaranya terpotong karena teksnya terlalu panjang. Pendekkan teksnya.");
        let kosong = "Gemini tidak mengirim suara untuk teks ini. Ubah sedikit teksnya, lalu coba lagi.";
        let a = v["steps"].as_array().into_iter().flatten().filter(|s| s["type"] == "model_output").flat_map(|s| s["content"].as_array().into_iter().flatten()).filter(|c| c["type"] == "audio").last().context(kosong)?;
        let b = a["data"].as_str().and_then(dari_base64).context(kosong)?;
        let (laju, pcm) = match baca_wav(&b) {
            Some(x) => x,
            None if a["mime_type"].as_str().is_some_and(|m| m.to_lowercase().starts_with("audio/l16")) => (24000, &b[..]),
            None => bail!(kosong),
        };
        // Di bawah seperduapuluh detik berarti tidak ada ucapannya.
        ensure!(pcm.len() as u32 / 2 > laju / 20, kosong);
        simpan_wav(&out, laju, pcm)?;
        Ok(out)
    }
}

/// Pesan untuk pengguna. Pesan asli Google tidak ikut ditampilkan, karena bisa memuat isi teks.
fn galat(st: u16, e: &Value, periksa: bool) -> String {
    // Bentuk lama Google: `code` berupa angka dan namanya di `status`, dengan huruf besar.
    let kode = e["code"].as_str().or(e["status"].as_str()).unwrap_or("").to_lowercase();
    let pesan = e["message"].as_str().unwrap_or("").to_lowercase();
    let tolak = "API key ditolak Google. Salin lagi kuncinya. Kunci yang baru dibuat kadang butuh satu menit sampai aktif.";
    match (st, &kode[..]) {
        (401, _) => tolak.into(),
        // Didahulukan: kuncinya benar, jadi pengguna jangan disuruh menyalinnya lagi.
        (400, k) if k == "failed_precondition" || pesan.contains("location is not supported") => "Google menolak akun atau wilayah ini. Suara Gemini gratis tidak tersedia di semua negara.".into(),
        (400, _) if periksa || pesan.contains("api key") => tolak.into(),
        (403, _) => "API key ini tidak diizinkan memakai Gemini. Periksa proyeknya di Google AI Studio.".into(),
        (402, _) => "Saldo Gemini di akun Google Anda habis. Isi saldonya, atau pakai suara perangkat.".into(),
        (429, "quota_exceeded") => "Jatah Gemini hari ini habis. Coba lagi besok, atau pakai suara perangkat.".into(),
        (429, _) if pesan.contains("per day") || pesan.contains("perday") => "Jatah Gemini hari ini habis. Coba lagi besok, atau pakai suara perangkat.".into(),
        (429, _) => "Terlalu banyak permintaan ke Gemini. Tunggu satu menit, lalu coba lagi. Yang sudah jadi tidak diminta ulang.".into(),
        (404, _) => "Model suara Gemini tidak ditemukan. Perbarui CanCut.".into(),
        (_, "safety" | "recitation" | "language" | "prohibited_content" | "spii" | "blocklist" | "content_blocked") => format!("Gemini menolak membacakan teks ini ({kode}). Ubah teksnya, atau pakai suara perangkat."),
        (300..=399, _) => "Google mengalihkan ke alamat lain, jadi permintaannya dihentikan.".into(),
        (500.., _) => "Layanan Gemini sedang bermasalah. Coba lagi nanti.".into(),
        _ => format!("Gemini menolak permintaan ini ({st}{}{kode}).", if kode.is_empty() { "" } else { ", " }),
    }
}

fn nama(v: &[&str]) -> String {
    let h = Sha256::digest(format!("{MODEL}\0{}", v.join("\0")));
    format!("gemini-{}.wav", h[..12].iter().map(|b| format!("{b:02x}")).collect::<String>())
}
fn dari_base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut n, mut bit) = (0u32, 0);
    for b in s.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=') {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        n = n << 6 | v as u32;
        bit += 6;
        if bit >= 8 {
            bit -= 8;
            out.push((n >> bit) as u8);
        }
    }
    Some(out)
}
/// Laju dan isi PCM dari WAV mono 16 bit; yang lain dianggap bukan suara dari Gemini.
fn baca_wav(b: &[u8]) -> Option<(u32, &[u8])> {
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut i, mut laju) = (12, None);
    loop {
        let (id, n) = (b.get(i..i + 4)?, u32::from_le_bytes(b.get(i + 4..i + 8)?.try_into().ok()?) as usize);
        let isi = &b[i + 8..];
        match id {
            b"fmt " => {
                let u = |k: usize| Some(u16::from_le_bytes(isi.get(k..k + 2)?.try_into().ok()?));
                if (u(0)?, u(2)?, u(14)?) != (1, 1, 16) {
                    return None;
                }
                laju = Some(u32::from_le_bytes(isi.get(4..8)?.try_into().ok()?)).filter(|l| (8000..=192_000).contains(l));
            }
            b"data" => return Some((laju?, &isi[..n.min(isi.len()) & !1])),
            _ => {}
        }
        i = i.checked_add(8 + n + (n & 1))?;
    }
}
/// Ditulis ke nama sementara dulu, supaya simpanan tidak pernah berisi file setengah jadi.
fn simpan_wav(out: &Path, laju: u32, pcm: &[u8]) -> Result<()> {
    let n = pcm.len() as u32;
    let mut b = Vec::with_capacity(pcm.len() + 44);
    b.extend(b"RIFF");
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    b.extend(laju.to_le_bytes());
    b.extend((laju * 2).to_le_bytes());
    b.extend(b"\x02\0\x10\0data");
    b.extend(n.to_le_bytes());
    b.extend(pcm);
    let tmp = out.with_extension(format!("{}.part", crate::store::new_id()));
    std::fs::write(&tmp, b)?;
    std::fs::rename(&tmp, out).inspect_err(|_| drop(std::fs::remove_file(&tmp)))?;
    Ok(())
}
