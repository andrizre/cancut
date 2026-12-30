//! Pemeriksaan proyek yang dihitung sendiri oleh CanCut, tanpa AI: apa yang salah, sebabnya, dan jalan keluarnya.
//! Hasilnya dipakai tombol "Periksa proyek" dan ikut diberikan ke Agent AI.
use crate::agent::Keadaan;
use crate::media::Library;
use crate::model::*;
use crate::scene::fitted;
use crate::text::{TextRenderer, raster_scale};
use serde::Serialize;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Masalah {
    pub jenis: &'static str,
    #[serde(rename = "clip", skip_serializing_if = "Option::is_none")]
    pub klip: Option<u64>,
    #[serde(rename = "track", skip_serializing_if = "Option::is_none")]
    pub track: Option<u64>,
    /// Waktu timeline tempat masalahnya.
    #[serde(rename = "at", serialize_with = "detik", skip_serializing_if = "Option::is_none")]
    pub di: Option<Ticks>,
    pub pesan: String,
    pub saran: String,
    /// Bisa dibereskan lewat perintah pengeditan, jadi boleh ditawarkan ke agent.
    pub bisa: bool,
}
fn detik<S: serde::Serializer>(t: &Option<Ticks>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_f64((secs(t.unwrap_or(0)) * 100.0).round() / 100.0)
}
impl Masalah {
    fn baru(jenis: &'static str, bisa: bool, pesan: String, saran: &str) -> Masalah {
        Masalah { jenis, klip: None, track: None, di: None, pesan, saran: saran.into(), bisa }
    }
    fn di(self, c: &Clip) -> Masalah {
        Masalah { klip: Some(c.id), di: Some(c.start), ..self }
    }
}

/// Buang lokasi file dari pesan galat; lokasi bisa memuat nama akun pengguna.
pub fn tanpa_lokasi(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let batas = i == 0 || !b[i - 1].is_alphanumeric();
        let windows = batas && b[i].is_ascii_alphabetic() && b.get(i + 1) == Some(&':') && matches!(b.get(i + 2), Some('\\' | '/'));
        let lain = batas && (b[i] == '/' && b.get(i + 1).is_some_and(|c| c.is_alphanumeric()) || b[i] == '\\' && b.get(i + 1) == Some(&'\\'));
        if windows || lain {
            out.push_str("(lokasi file)");
            i += if windows { 3 } else { 2 };
            // Nama folder boleh berisi spasi, jadi lokasi baru dianggap habis di tanda yang tidak bisa menjadi bagiannya.
            while i < b.len() && !matches!(b[i], ':' | '"' | '\n' | '<' | '>' | '|') {
                i += 1;
            }
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

fn nama(p: &Project, c: &Clip) -> String {
    match &c.content {
        Content::Media(m) => p.media(*m).map_or("Klip".into(), |m| format!("Klip \"{}\"", m.name)),
        // Isi teks sengaja tidak dikutip: subtitle berisi ucapan, dan izinnya diatur terpisah.
        Content::Text(s) if s.subtitle => "Subtitle".into(),
        Content::Text(_) => "Teks".into(),
        Content::Adjust => "Lapisan penyesuaian".into(),
        Content::Group(_) => "Klip gabungan".into(),
    }
}
fn diam(c: &Clip) -> bool {
    [Prop::X, Prop::Y, Prop::Scale, Prop::Rotation, Prop::Opacity].iter().all(|p| c.keys.get(p).is_none_or(|k| k.is_empty()))
}
/// Lebar dan tinggi klip gambar di kanvas; 1 = selebar atau setinggi kanvas.
fn ukuran(p: &Project, c: &Clip, t: Ticks) -> (f32, f32) {
    let m = c.media_id().and_then(|m| p.media(m)).filter(|m| m.width > 0 && m.height > 0);
    let a = p.ratio.aspect() as f32;
    let (w, h) = fitted(a, m.map_or(a, |m| m.width as f32 / m.height as f32), c.crop);
    let s = c.value(Prop::Scale, t);
    (w * s, h * s)
}
/// Klip ini menutup seluruh kanvas dengan gambar yang tidak tembus.
fn menutup(p: &Project, c: &Clip) -> bool {
    let Some(m) = c.media_id().and_then(|m| p.media(m)) else { return false };
    let padat = m.kind == MediaKind::Video || m.kind == MediaKind::Image && [".jpg", ".jpeg"].iter().any(|e| m.name.to_lowercase().ends_with(e));
    let t = &c.transform;
    let (w, h) = ukuran(p, c, c.start);
    padat
        && diam(c)
        && t.opacity >= 1.0
        && t.rotation == 0.0
        && w / 2.0 - t.x.abs() >= 0.499
        && h / 2.0 - t.y.abs() >= 0.499
        && c.blend == Blend::Normal
        && c.mask.is_none()
        && c.chroma.is_none()
        && !c.remove_bg
        && c.transition.is_none()
        && c.anim_in.is_none()
        && c.anim_out.is_none()
        && c.anim_loop.is_none()
        && c.follow.is_none()
        && c.video_fade_in == 0
        && c.video_fade_out == 0
}
/// Gabungan rentang menutup `a..b` seluruhnya.
fn penuh(mut v: Vec<(Ticks, Ticks)>, a: Ticks, b: Ticks) -> bool {
    v.sort();
    let mut sampai = a;
    for (x, y) in v {
        if x > sampai {
            break;
        }
        sampai = sampai.max(y);
    }
    sampai >= b
}
/// Seberapa jauh teks melewati tepi kanvas (bagian dari kanvas), diukur dari gambar teksnya yang sebenarnya.
fn lewat(p: &Project, c: &Clip, s: &TextStyle, r: &mut TextRenderer) -> f32 {
    let t = c.start + c.duration() / 2;
    let a = p.ratio.aspect() as f32;
    let (cw, ch) = if a >= 1.0 { ((360.0 * a) as u32, 360) } else { (360, (360.0 / a) as u32) };
    let skala = c.value(Prop::Scale, t);
    let f = r.render(s, cw, ch, skala, 1.0, 1.0);
    let k = skala / raster_scale(skala);
    let (mut x0, mut y0, mut x1, mut y1) = (f.w, f.h, 0, 0);
    for (i, px) in f.data.chunks_exact(4).enumerate() {
        if px[3] > 128 {
            let (x, y) = (i as u32 % f.w, i as u32 / f.w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        }
    }
    if x1 <= x0 {
        return 0.0;
    }
    let (sn, cs) = c.value(Prop::Rotation, t).to_radians().sin_cos();
    let (px, py) = (c.value(Prop::X, t), c.value(Prop::Y, t));
    let mut jauh = 0f32;
    for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        let (dx, dy) = ((x as f32 - f.w as f32 / 2.0) * k, (y as f32 - f.h as f32 / 2.0) * k);
        let (qx, qy) = (px + (dx * cs - dy * sn) / cw as f32, py + (dx * sn + dy * cs) / ch as f32);
        jauh = jauh.max(qx.abs() - 0.5).max(qy.abs() - 0.5);
    }
    jauh
}

/// Semua masalah yang bisa dipastikan dari proyek ini. `teks` boleh kosong bila proyek tidak punya teks.
pub fn masalah(p: &Project, lib: &Arc<Library>, mut teks: Option<&mut TextRenderer>, k: &Keadaan) -> Vec<Masalah> {
    let mut out = vec![];
    if let Some(e) = &k.galat_ekspor {
        out.push(Masalah::baru("ekspor_gagal", false, format!("Ekspor terakhir gagal: {}", tanpa_lokasi(e)), "Periksa ruang kosong dan folder tujuan, tutup program yang sedang membuka file itu, lalu ekspor lagi. Bila gagal lagi, coba kualitas yang lebih rendah."));
    }
    if let Some(e) = &k.efek_mati {
        out.push(Masalah::baru("efek_dimatikan", false, format!("Sebagian tampilan tidak digambar di perangkat ini karena fiturnya dimatikan: {e}"), "Buka Pengaturan lalu nyalakan lagi. Fitur itu dimatikan setelah kartu grafis bermasalah, jadi simpan pekerjaan lain dulu."));
    }
    let pakai = |id: u64| p.all_clips().into_iter().find(|c| c.media_id() == Some(id));
    for m in &p.media {
        let mut j = if !std::path::Path::new(&m.path).exists() {
            Masalah::baru("media_hilang", false, format!("File media \"{}\" tidak ditemukan", m.name), "File itu dipindah, diganti nama, atau dihapus. Buka tab Media lalu pilih Hubungkan ulang pada media itu.")
        } else {
            let a = lib.asset(m);
            let galat = a.error.lock().unwrap().is_some();
            let suara = m.has_audio && a.pcm.read().unwrap().is_none();
            let gambar = m.kind == MediaKind::Image && a.image.read().unwrap().is_none();
            if (suara && !lib.is_running(&a, "pcm")) || (gambar && !lib.is_running(&a, "image")) {
                Masalah::baru("media_rusak", false, format!("Media \"{}\" tidak bisa dibaca", m.name), "Filenya mungkin rusak atau formatnya tidak didukung. Putar di aplikasi lain, atau impor versi lain dari file itu.")
            } else if suara || gambar {
                Masalah::baru("media_disiapkan", false, format!("Media \"{}\" masih disiapkan", m.name), "Tunggu sebentar sampai prosesnya selesai.")
            } else if galat {
                Masalah::baru("media_rusak", false, format!("Media \"{}\" bermasalah saat disiapkan, jadi pratinjaunya bisa patah-patah atau kosong", m.name), "Putar di aplikasi lain untuk memastikan filenya utuh, lalu impor lagi.")
            } else {
                continue;
            }
        };
        (j.klip, j.di) = pakai(m.id).map_or((None, None), |c| (Some(c.id), Some(c.start)));
        out.push(j);
    }
    for t in p.tracks.iter().filter(|t| !t.clips.is_empty()) {
        if t.hidden && t.kind != TrackKind::Audio {
            out.push(Masalah { track: Some(t.id), ..Masalah::baru("track_disembunyikan", true, format!("Track \"{}\" disembunyikan, jadi isinya tidak ikut terlihat dan diekspor", t.name), "Nyalakan lagi ikon mata di kepala track itu.") });
        }
    }
    let punya_suara = |c: &Clip| c.media_id().and_then(|m| p.media(m)).is_some_and(|m| m.has_audio);
    for t in &p.tracks {
        for c in t.clips.iter().filter(|c| punya_suara(c)) {
            // Suara yang sudah dipisahkan memang dimatikan di videonya.
            let dipisah = t.kind != TrackKind::Audio && p.tracks.iter().filter(|x| x.kind == TrackKind::Audio).flat_map(|x| &x.clips).any(|x| x.media_id() == c.media_id() && x.start < c.end() && x.end() > c.start);
            if dipisah {
                continue;
            }
            let sebab = if t.muted {
                "track-nya dibisukan"
            } else if c.muted {
                "suara klipnya dimatikan"
            } else if c.volume <= 0.0 && c.keys.get(&Prop::Volume).is_none_or(|k| k.is_empty()) {
                "volumenya 0%"
            } else {
                continue;
            };
            out.push(Masalah { track: Some(t.id), ..Masalah::baru("suara_mati", true, format!("{} tidak terdengar karena {sebab}", nama(p, c)), "Nyalakan suaranya di pengaturan Audio atau kepala track. Bila memang disengaja, abaikan.").di(c) });
        }
    }
    let gambar: Vec<&Track> = p.tracks.iter().filter(|t| t.kind != TrackKind::Audio && !t.hidden).collect();
    for (i, t) in gambar.iter().enumerate() {
        for c in t.clips.iter().filter(|c| c.content != Content::Adjust) {
            let tengah = c.start + c.duration() / 2;
            let o = &c.transform;
            if diam(c) && (o.opacity <= 0.01 || o.scale <= 0.01) {
                let apa = if o.opacity <= 0.01 { "opasitasnya 0%" } else { "ukurannya hampir nol" };
                out.push(Masalah::baru("tidak_terlihat", true, format!("{} tidak terlihat karena {apa}", nama(p, c)), "Naikkan nilainya di pengaturan klip, bagian Posisi dan ukuran atau Campuran.").di(c));
                continue;
            }
            if let Some(s) = c.text() {
                if let Some(r) = teks.as_deref_mut()
                    && c.follow.is_none()
                    && lewat(p, c, s, r) > 0.005
                {
                    out.push(Masalah::baru("teks_keluar", true, format!("{} melewati tepi layar", nama(p, c)), "Kecilkan ukuran teksnya atau geser ke tengah.").di(c));
                }
            } else {
                let (w, h) = ukuran(p, c, tengah);
                if o.rotation == 0.0 && diam(c) && (o.x.abs() - w / 2.0 >= 0.5 || o.y.abs() - h / 2.0 >= 0.5) {
                    out.push(Masalah::baru("tidak_terlihat", true, format!("{} berada di luar layar", nama(p, c)), "Kembalikan posisinya ke tengah di pengaturan klip.").di(c));
                    continue;
                }
            }
            let atas: Vec<(Ticks, Ticks)> = gambar[i + 1..].iter().flat_map(|t| &t.clips).filter(|x| x.start < c.end() && x.end() > c.start && menutup(p, x)).map(|x| (x.start, x.end())).collect();
            if penuh(atas, c.start, c.end()) {
                out.push(Masalah::baru("tertutup", true, format!("{} tidak terlihat karena tertutup klip di track atasnya", nama(p, c)), "Kecilkan atau pindahkan klip yang menutupinya, atau hapus salah satunya.").di(c));
            }
        }
    }
    if let Some(t) = p.tracks.iter().find(|t| t.kind == TrackKind::Video && !t.clips.is_empty()) {
        let mut dari = 0;
        for c in &t.clips {
            if c.start - dari > 2 * p.frame_ticks() {
                let lain: Vec<(Ticks, Ticks)> = gambar.iter().filter(|x| x.id != t.id).flat_map(|x| &x.clips).filter(|x| x.media_id().is_some()).map(|x| (x.start, x.end())).collect();
                if !penuh(lain, dari, c.start) {
                    out.push(Masalah { track: Some(t.id), di: Some(dari), ..Masalah::baru("celah", true, format!("Ada celah kosong {:.1} detik di track \"{}\"", secs(c.start - dari), t.name), "Rapatkan celahnya, atau isi dengan klip lain. Bila dibiarkan, layarnya kosong.") });
                }
            }
            dari = dari.max(c.end());
        }
    }
    out
}
