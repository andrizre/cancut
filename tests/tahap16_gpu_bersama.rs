//! GPU tanpa jendela dipakai bergantian oleh ekspor, sampul, dan gambar diam, dari utas yang datang dan pergi.
mod common;
use cancut::compositor::Compositor;
use std::time::{Duration, Instant};

/// Gambar kecil dengan satu GPU tanpa jendela, seperti sampul di beranda.
fn pakai(c: &mut Compositor) -> Vec<u8> {
    let t = c.target(64, 64);
    c.render(&[], [10, 200, 30], &t);
    c.read(&t).unwrap()
}

/// Bukan tes: banyak utas membuka GPU, menggambar, lalu keluar. Dijalankan tes di bawah.
#[test]
#[ignore]
fn anak_beban() {
    let Some(detik) = std::env::var("CANCUT_UJI_BEBAN").ok().and_then(|s| s.parse().ok()) else { return };
    let (mulai, n) = (Instant::now(), std::sync::atomic::AtomicU32::new(0));
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                while mulai.elapsed() < Duration::from_secs(detik) {
                    // Utas baru untuk tiap gambar: keluarnya utas ikut diuji.
                    std::thread::spawn(|| {
                        let b = pakai(&mut Compositor::headless().unwrap());
                        assert!(b.chunks(4).all(|p| p == [10, 200, 30, 255]));
                    })
                    .join()
                    .unwrap();
                    n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
    });
    println!("GAMBAR {}", n.into_inner());
}
/// Driver NVIDIA pernah macet saat GPU dibuka dan ditutup dari beberapa utas sekaligus.
#[test]
fn buka_tutup_dari_banyak_utas_tidak_macet() {
    let detik: u64 = std::env::var("CANCUT_BEBAN").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
    let mut c = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "anak_beban", "--ignored", "--nocapture"])
        .env("CANCUT_UJI_BEBAN", detik.to_string())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let batas = Instant::now();
    let s = loop {
        if let Some(s) = c.try_wait().unwrap() {
            break s;
        }
        if batas.elapsed() > Duration::from_secs(detik + 30) {
            c.kill().unwrap();
            panic!("macet: belum selesai {} detik setelah waktunya habis", 30);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut out = String::new();
    std::io::Read::read_to_string(&mut c.stdout.take().unwrap(), &mut out).unwrap();
    println!("  {}", out.lines().find(|l| l.contains("GAMBAR")).unwrap_or("tidak ada hitungan"));
    assert!(s.success() && out.contains("GAMBAR"), "{out}");
}

/// Ekspor kedua memakai GPU yang sudah terbuka, dan memori gambarnya kembali setelah selesai.
#[test]
fn gpu_dipakai_lagi_dan_memorinya_dilepas() {
    let isi = |c: &Compositor| c.device.generate_allocator_report().map(|r| r.allocations.iter().map(|a| a.size).sum::<u64>() >> 20);
    let mut a = Compositor::headless().unwrap();
    pakai(&mut a);
    let gpu = a.gpu();
    let awal = isi(&a);
    drop(a);
    for i in 0..3 {
        let c = Compositor::headless().unwrap();
        assert!(c.gpu() == gpu, "GPU dibuka lagi pada putaran {i}");
        let t: Vec<_> = (0..4).map(|_| c.target(3840, 2160)).collect();
        let penuh = isi(&c);
        c.read(&t[3]).unwrap();
        println!("  {awal:?} MB, saat 4K {penuh:?} MB");
        assert!(penuh.zip(awal).is_none_or(|(p, a)| p >= a + 100));
    }
    let b = Compositor::headless().unwrap();
    let akhir = isi(&b);
    println!("  setelahnya {akhir:?} MB");
    assert!(akhir.zip(awal).is_none_or(|(b, a)| b <= a + 8), "memori GPU tidak kembali: {awal:?} menjadi {akhir:?} MB");
}
/// GPU yang hilang (driver dimulai ulang, laptop tidur) tidak dipakai lagi.
#[test]
fn gpu_yang_hilang_dibuat_ulang() {
    let vk = Some(eframe::wgpu::Backends::VULKAN);
    let a = Compositor::headless_di(vk).unwrap();
    let mati = a.gpu();
    a.device.destroy();
    let _ = a.device.poll(eframe::wgpu::PollType::Poll);
    drop(a);
    let mut b = Compositor::headless_di(vk).unwrap();
    assert!(b.gpu() != mati);
    assert_eq!(pakai(&mut b)[..4], [10, 200, 30, 255]);
}
/// Konteks OpenGL tidak pernah dibagi dua pemakai sekaligus, tetapi dipakai lagi setelah bebas.
#[test]
fn opengl_dipakai_bergantian() {
    let gl = Some(eframe::wgpu::Backends::GL);
    let (mut a, mut b) = (Compositor::headless_di(gl).unwrap(), Compositor::headless_di(gl).unwrap());
    assert!(a.gpu() != b.gpu());
    let c = std::thread::spawn(move || {
        assert_eq!(pakai(&mut a)[..4], [10, 200, 30, 255]);
        a.gpu()
    });
    assert_eq!(pakai(&mut b)[..4], [10, 200, 30, 255]);
    let lama = c.join().unwrap();
    let mut d = Compositor::headless_di(gl).unwrap();
    assert!(d.gpu() == lama);
    assert_eq!(pakai(&mut d)[..4], [10, 200, 30, 255]);
}
