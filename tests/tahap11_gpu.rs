//! GPU lama seperti PowerVR GE8320: tanpa Vulkan, hanya OpenGL ES, tekstur paling besar 4096 piksel.
#![cfg(windows)]
mod common;
use cancut::akun::{Account, Server};
use cancut::compositor::{Compositor, limits};
use cancut::export::Renderer;
use cancut::model::*;
use cancut::ui::{App, Options};
use common::*;
use eframe::egui::vec2;
use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use std::sync::Arc;

/// Kemampuan GPU lama itu.
fn old() -> wgpu::Limits {
    wgpu::Limits { max_texture_dimension_2d: 4096, ..wgpu::Limits::downlevel_webgl2_defaults() }
}
fn refused(want: &wgpu::Limits, allowed: &wgpu::Limits) -> Vec<String> {
    let mut v = vec![];
    want.check_limits_with_fail_fn(allowed, false, |name, want, allowed| v.push(format!("{name}: minta {want}, boleh {allowed}")));
    v
}
/// OpenGL sungguhan di komputer ini, dengan batas GPU lama.
fn old_gpu() -> WgpuSetupCreateNew {
    let mut s = WgpuSetupCreateNew::without_display_handle();
    s.instance_descriptor.backends = wgpu::Backends::GL;
    s.device_descriptor = Arc::new(|a| wgpu::DeviceDescriptor { required_limits: limits(a.get_info().backend, &old()), ..Default::default() });
    s
}

#[test]
fn batas_tidak_melebihi_kemampuan_gpu_lama() {
    assert_eq!(refused(&limits(wgpu::Backend::Gl, &old()), &old()), Vec::<String>::new());
    // Vulkan di HP lama juga sering berhenti di 4096.
    let vulkan = wgpu::Limits { max_texture_dimension_2d: 4096, max_storage_buffers_per_shader_stage: 4, ..Default::default() };
    assert_eq!(refused(&limits(wgpu::Backend::Vulkan, &vulkan), &vulkan), Vec::<String>::new());
}

#[test]
fn gpu_yang_mampu_tetap_mendapat_8192() {
    let big = wgpu::Limits { max_texture_dimension_2d: 16384, ..Default::default() };
    assert_eq!(limits(wgpu::Backend::Vulkan, &big).max_texture_dimension_2d, 8192);
}

#[test]
fn aplikasi_terbuka_di_gpu_lama() {
    let d = dir("gpu-lama");
    let _ = std::fs::remove_dir_all(d.join("data"));
    let account = Arc::new(Account::with(Server::at("http://127.0.0.1:9"), "", |_| Ok(())));
    let batas = Arc::new(std::sync::Mutex::new(0));
    let (b, e) = (batas.clone(), d.clone());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(412.0, 915.0)).with_max_steps(4000).wgpu_setup(WgpuSetup::CreateNew(old_gpu())).build_eframe(move |cc| {
        *b.lock().unwrap() = cc.wgpu_render_state.as_ref().unwrap().device.limits().max_texture_dimension_2d;
        App::new(cc, Options { data: e.join("data"), cache: e.join("cache"), sound: false, open: vec![], update_key: kunci().1, account }).unwrap()
    });
    h.run_steps(10);
    h.render().unwrap().save(d.join("aplikasi.png")).unwrap();
    assert_eq!(*batas.lock().unwrap(), 4096);
}

/// Galat GPU sungguhan masuk ke log, tetapi nama yang diberikan program tidak.
#[test]
fn galat_gpu_masuk_log_tanpa_nama_file() {
    let d = dir("gpu-log");
    let _ = std::fs::remove_dir_all(d.join("log"));
    cancut::catatan::pasang(&d);
    let s = old_gpu();
    let a = pollster::block_on(wgpu::Instance::new(s.instance_descriptor).request_adapter(&Default::default())).unwrap();
    let (gpu, _q) = pollster::block_on(a.request_device(&(s.device_descriptor)(&a))).unwrap();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        gpu.create_texture(&wgpu::TextureDescriptor {
            label: Some("liburan ibu's.mp4"),
            size: wgpu::Extent3d { width: 9000, height: 16, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
    }));
    assert!(r.is_err(), "tekstur 9000 seharusnya ditolak");
    let log = std::fs::read_to_string(cancut::catatan::berkas(&d)).unwrap();
    println!("  {}", log.trim());
    assert!(log.contains("9000") && log.contains("4096") && !log.contains("liburan") && !log.contains("mp4"), "{log}");
}

/// Di OpenGL penyusunan pustaka efek menahan layar, jadi keterangannya harus sempat tampil lebih dulu.
#[test]
fn efek_di_opengl_memberi_tahu_sebelum_menahan_layar() {
    let l = lib("gpu-lama");
    let mut e = editor();
    let m = import(&mut e, &face_png());
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    wait(&l, e.project());
    let mut p = Project::clone(e.project());
    p.clip_mut(c).unwrap().fx = vec![Fx { kind: FxKind::VBlur, amount: 0.7, speed: 1.0 }];
    let s = old_gpu();
    let a = pollster::block_on(wgpu::Instance::new(s.instance_descriptor).request_adapter(&Default::default())).unwrap();
    let (d, q) = pollster::block_on(a.request_device(&(s.device_descriptor)(&a))).unwrap();
    let mut r = Renderer::with(&p, &l, 320, 180, Compositor::new(d, q));
    assert!(r.comp.ready());
    let t = std::time::Instant::now();
    r.still(ticks(1.0)).unwrap();
    assert!(!r.comp.ready(), "pustaka efek belum boleh disusun di gambar pertama");
    println!("  gambar pertama {} ms", t.elapsed().as_millis());
    std::thread::sleep(std::time::Duration::from_millis(200));
    r.still(ticks(1.0)).unwrap();
    assert!(r.comp.ready());
}

/// Efek lanjutan memakai pustaka shader yang besar; hasilnya harus sama dengan GPU biasa.
#[test]
fn gambar_dan_efek_sama_di_gpu_lama() {
    let l = lib("gpu-lama");
    let mut e = editor();
    let m = import(&mut e, &face_png());
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    wait(&l, e.project());
    let mut p = Project::clone(e.project());
    let s = old_gpu();
    let i = wgpu::Instance::new(s.instance_descriptor);
    let a = pollster::block_on(i.request_adapter(&Default::default())).unwrap();
    println!("  {:?}", a.get_info());
    let (d, q) = pollster::block_on(a.request_device(&(s.device_descriptor)(&a))).unwrap();
    assert_eq!(d.limits().max_texture_dimension_2d, 4096);
    let (mut lama, mut biasa) = (Compositor::new(d, q), Compositor::headless().unwrap());
    // Efek berat baru disiapkan saat dipakai, jadi tidak ada yang sedang ditunggu.
    assert!(lama.ready(), "panel efek akan terus bertuliskan sedang menyiapkan");
    for fx in [None, Some(FxKind::Blur), Some(FxKind::Mirror)] {
        p.clip_mut(c).unwrap().fx = fx.map(|kind| Fx { kind, amount: 0.7, speed: 1.0 }).into_iter().collect();
        lama.warm(cancut::susun::Perlu::LENGKAP).wait();
        let gambar = |comp| {
            let mut r = Renderer::with(&p, &l, 640, 360, comp);
            (r.still(ticks(1.0)).unwrap(), r.comp)
        };
        let (x, k) = gambar(lama);
        lama = k;
        let (y, k) = gambar(biasa);
        biasa = k;
        let beda = x.iter().zip(&y).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / x.len() as f64;
        println!("  {fx:?}: beda rata-rata {beda:.3}");
        assert!(beda < 1.0, "{fx:?}: {beda}");
        assert!(x.chunks_exact(4).any(|p| p[0] > 60), "gambarnya kosong");
    }
}
