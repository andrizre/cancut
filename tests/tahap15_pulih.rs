//! Compiler shader driver yang crash (issue #33): sebabnya tercatat, fiturnya dimatikan, dan proyek tetap terbuka.
//! Catatan shader hanya ada satu per proses, jadi tes ini tidak digabung dengan tes gambar.
mod common;
use cancut::compositor::Compositor;
use cancut::export::{Renderer, ensure_effects};
use cancut::model::*;
use cancut::susun::{self, Perlu, Tanda};
use cancut::{catatan, grafis};
use common::*;
use eframe::wgpu;
use std::path::Path;
use std::sync::Arc;

fn gambar(l: &Arc<cancut::media::Library>, comp: &mut Option<Compositor>, p: &Project, t: f64) -> Vec<u8> {
    ensure_effects(p, l, &Default::default()).unwrap();
    let mut r = Renderer::with(p, l, 320, 180, comp.take().unwrap());
    let i = r.still(ticks(t)).unwrap();
    *comp = Some(r.comp);
    i
}

/// Bukan tes: CanCut yang crash saat menyusun shader sebuah fitur. Dijalankan tes di bawah.
#[test]
#[ignore]
fn anak_yang_crash() {
    let Some(d) = std::env::var_os("CANCUT_UJI_SHADER").map(std::path::PathBuf::from) else { return };
    catatan::pasang(&d);
    grafis::buka(&d, "1", None);
    let mut p = Perlu::DASAR;
    p.efek(1 + FxKind::Glow as u32);
    let cara = std::env::var("CANCUT_UJI_CARA").unwrap();
    fn dalam(n: u64) -> u64 {
        let b = std::hint::black_box([n; 64]);
        if n == u64::MAX { 0 } else { dalam(n + 1) + b[(n % 64) as usize] }
    }
    susun::tunggu(Tanda::fitur(p.nama(), p, wgpu::Backend::Vulkan), || match cara.as_str() {
        "alamat" => unsafe { std::ptr::null_mut::<u32>().write_volatile(1) },
        "tumpukan" => {
            std::hint::black_box(dalam(0));
        }
        // Ditutup paksa: tidak ada bukti crash.
        _ => std::process::exit(9),
    });
}
fn jalankan_anak(d: &Path, cara: &str) {
    let s = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "anak_yang_crash", "--ignored"]).env("CANCUT_UJI_SHADER", d).env("CANCUT_UJI_CARA", cara).output().unwrap().status;
    assert!(!s.success(), "seharusnya berhenti");
}
/// Crash di shader satu fitur mematikan fitur itu saja; proyeknya tetap terbuka, dan pengguna bisa mencobanya lagi.
#[test]
fn shader_yang_crash_dimatikan_dan_proyek_tetap_terbuka() {
    let d = dir("shader-crash");
    catatan::pasang(&d);
    let ulang = || drop(std::fs::remove_dir_all(d.join("log")));
    let log = || std::fs::read_to_string(catatan::berkas(&d)).unwrap_or_default();
    // Ditutup paksa sekali belum tentu crash; dua kali di shader yang sama dianggap crash.
    ulang();
    jalankan_anak(&d, "paksa");
    assert_eq!(grafis::buka(&d, "1", None), None);
    grafis::selesai();
    susun::lepas();
    jalankan_anak(&d, "paksa");
    assert_eq!(grafis::buka(&d, "1", None).unwrap().fitur.as_deref(), Some("efek Cahaya lembut"));
    grafis::selesai();
    susun::lepas();
    let bukti = if cfg!(windows) { ["kode 0xC0000005; tumpukan memori habis: tidak", "kode 0xC00000FD; tumpukan memori habis: ya"] } else { ["sinyal 11 kode 1; tumpukan memori habis: tidak", "sinyal 11 kode 2; tumpukan memori habis: ya"] };
    for (cara, bukti) in ["alamat", "tumpukan"].into_iter().zip(bukti) {
        ulang();
        jalankan_anak(&d, cara);
        assert_eq!(susun::intip(&d).as_deref(), Some("efek Cahaya lembut"));
        let l = grafis::buka(&d, "1", None).unwrap();
        println!("{}", log());
        assert_eq!((l.fitur.as_deref(), l.kini), (Some("efek Cahaya lembut"), None));
        assert!(log().contains(bukti) && log().contains("crash saat menyusun shader: lapisan FX+Cahaya lembut (Vulkan, tumpukan utas 16"), "{}", log());
        grafis::selesai();
    }

    // Proyek yang memakainya tetap terbuka: efek itu dilewati, sisanya tetap digambar.
    let l = lib("shader-crash");
    let mut e = editor();
    let m = import(&mut e, &face_png());
    let c = add(&mut e, m, 0.0, 0.0, 1.0);
    let mut p = Project::clone(e.project());
    p.clip_mut(c).unwrap().color.contrast = 0.4;
    let mut k = Some(Compositor::headless().unwrap());
    let tanpa = gambar(&l, &mut k, &p, 0.5);
    p.clip_mut(c).unwrap().fx = vec![Fx { kind: FxKind::Glow, amount: 0.8, speed: 1.0 }];
    let mati = gambar(&l, &mut k, &p, 0.5);
    assert_eq!(k.as_ref().unwrap().off.fitur(), "efek Cahaya lembut");
    assert!(tanpa == mati, "sisa gambarnya ikut berubah");
    assert_eq!(susun::mati().as_deref(), Some("efek Cahaya lembut"));
    // Ekspornya berhasil dan menyebutkan yang tidak ikut.
    let s = cancut::export::Settings { path: d.join("hasil.mp4"), short: 480, fps: 24, codec: cancut::export::Codec::H264, video_kbps: 1000, audio_kbps: 128, engine: Some(cancut::export::Engine::Cpu) };
    let r = cancut::export::run(&p, &l, &s, &Default::default()).unwrap();
    assert!(r.notes.iter().any(|n| n.contains("efek Cahaya lembut")), "{:?}", r.notes);
    // Dinyalakan lagi: efeknya kembali tampil.
    susun::nyalakan();
    k.as_mut().unwrap().off = Perlu::DASAR;
    let nyala = gambar(&l, &mut k, &p, 0.5);
    assert!(k.unwrap().off.kosong() && nyala != tanpa);
    // Versi baru mencoba semuanya lagi.
    susun::lepas();
    jalankan_anak(&d, "paksa");
    jalankan_anak(&d, "paksa");
    susun::lepas();
    grafis::buka(&d, "2", None);
    assert_eq!(susun::mati(), None);
    grafis::selesai();
    susun::lepas();
}
