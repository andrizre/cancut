//! Dialog "Kirim ke CapCut (percobaan)". Hanya ada di Windows, dan tombolnya hanya muncul di versi beta.
use super::App;
use super::theme::{bold, modal, pal};
use crate::capcut::{self, Tujuan};
use crate::export::Progress;
use eframe::egui::{self, RichText, vec2};
use egui_phosphor::regular as ic;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

struct Run {
    paket: bool,
    progress: Arc<Progress>,
    hasil: Arc<Mutex<Option<Result<PathBuf, String>>>>,
}
#[derive(Default)]
pub struct State {
    /// Folder data CapCut; kosong berarti fiturnya tidak ditampilkan.
    pub tempat: Option<PathBuf>,
    pub(super) open: bool,
    siap: Option<Result<Tujuan, String>>,
    ya: Vec<String>,
    tidak: Vec<String>,
    run: Option<Run>,
}
impl State {
    pub(super) fn baru() -> State {
        State { tempat: capcut::pangkal().filter(|_| capcut::boleh()), ..Default::default() }
    }
    fn running(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.hasil.lock().unwrap().is_none())
    }
}

impl App {
    pub(super) fn buka_capcut(&mut self) {
        if self.p.duration() == 0 {
            self.fail("Timeline masih kosong. Tambahkan klip dulu.");
            return;
        }
        self.player.pause();
        let s = &mut self.capcut;
        s.open = true;
        if !s.running() {
            s.run = None;
            s.siap = s.tempat.as_ref().map(|d| capcut::siap(d).map_err(|e| format!("{e:#}")));
            (s.ya, s.tidak) = capcut::ringkas(&self.p);
        }
    }
    pub(super) fn dialog_capcut(&mut self, ctx: &egui::Context) {
        if !self.capcut.open {
            return;
        }
        let c = pal(ctx);
        let (mut close, mut mulai) = (false, None);
        modal(ctx, "capcut").show(ctx, |ui| {
            super::theme::fit(ui, 500.0);
            let s = &mut self.capcut;
            ui.heading("Kirim ke CapCut (percobaan)");
            if let Some(r) = &s.run {
                let hasil = r.hasil.lock().unwrap().clone();
                match hasil {
                    None => {
                        let k = r.progress.fraction();
                        ui.label(r.progress.stage.lock().unwrap().clone());
                        ui.add(egui::ProgressBar::new(k).text(format!("{:.0}%", k * 100.0)));
                        ui.horizontal(|ui| {
                            if r.paket && ui.button("Batalkan").clicked() {
                                r.progress.cancel.store(true, Relaxed);
                            }
                            if ui.button("Sembunyikan").on_hover_text("Pekerjaan tetap berjalan").clicked() {
                                close = true;
                            }
                        });
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
                    }
                    Some(Ok(f)) => {
                        ui.label(bold(format!("{} {}", ic::CHECK_CIRCLE, if r.paket { "Paket cadangan siap" } else { "Proyek CapCut dibuat" })).color(c.ok).size(16.0));
                        ui.label(if r.paket { f.display().to_string() } else { f.file_name().unwrap_or_default().to_string_lossy().into_owned() });
                        ui.label(if r.paket { "Cara memakainya ada di BACA SAYA.txt di folder itu." } else { "Buka CapCut lalu cari nama itu di daftar proyek. Bila belum terlihat, tutup CapCut dan buka lagi." });
                        if !r.paket {
                            ui.label(RichText::new("Jangan pindahkan atau hapus file media aslinya, karena proyek CapCut memakai file yang sama. Bila CapCut tidak mau membukanya, pakai paket cadangan.").color(c.dim).small());
                        }
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new(bold("Buka folder").color(c.on_accent)).fill(c.accent)).clicked() {
                                crate::sistem::reveal(&f.display().to_string());
                            }
                            if ui.button("Tutup").clicked() {
                                close = true;
                            }
                        });
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(format!("{} {e}", ic::WARNING)).color(c.danger));
                        ui.horizontal(|ui| {
                            if ui.button("Kembali").clicked() {
                                s.run = None;
                            }
                            if ui.button("Tutup").clicked() {
                                close = true;
                            }
                        });
                    }
                }
                return;
            }
            ui.label("Membuat proyek baru di CapCut dari timeline ini. Proyek CapCut yang sudah ada dan proyek CanCut ini tidak diubah.");
            let tall = (ui.ctx().content_rect().height() - 330.0).max(120.0);
            egui::ScrollArea::vertical().max_height(tall).show(ui, |ui| {
                super::theme::reveal(ui);
                let mut daftar = |judul: &str, tanda: &str, warna, v: &[String]| {
                    if !v.is_empty() {
                        ui.add_space(4.0);
                        ui.label(bold(judul));
                        for x in v {
                            ui.label(RichText::new(format!("{tanda} {x}")).color(warna));
                        }
                    }
                };
                daftar("Yang dibawa", ic::CHECK, c.dim, &s.ya);
                daftar("Yang tidak dibawa", ic::X, c.danger, &s.tidak);
            });
            ui.separator();
            let boleh = matches!(s.siap, Some(Ok(_)));
            if let Some(Err(e)) = &s.siap {
                ui.label(RichText::new(format!("{} {e}", ic::WARNING)).color(c.danger));
            } else {
                ui.label(RichText::new("Masih percobaan: belum terbukti selalu bisa dibuka CapCut. Bila gagal, pakai paket cadangan.").color(c.dim).small());
            }
            ui.horizontal_wrapped(|ui| {
                let b = |t: &str, utama: bool| {
                    let b = egui::Button::new(if utama { bold(t).color(c.on_accent) } else { RichText::new(t) }).min_size(vec2(0.0, 32.0));
                    if utama { b.fill(c.accent) } else { b }
                };
                if ui.add_enabled(boleh, b("Buat proyek CapCut", boleh)).clicked() {
                    mulai = Some(false);
                }
                if ui.add(b("Simpan paket cadangan", !boleh)).on_hover_text("Klip yang sudah dipotong, suara, dan subtitle dalam satu folder biasa").clicked() {
                    mulai = Some(true);
                }
                if ui.add(b("Batal", false)).clicked() {
                    close = true;
                }
            });
        });
        if let Some(paket) = mulai {
            self.mulai_capcut(paket);
        }
        if close {
            self.capcut.open = false;
        }
    }
    fn mulai_capcut(&mut self, paket: bool) {
        let (p, lib) = (self.p.clone(), self.lib.clone());
        let Some(tempat) = self.capcut.tempat.clone() else { return };
        let dir = if self.settings.export_dir.is_empty() { crate::sistem::video_dir() } else { PathBuf::from(&self.settings.export_dir) };
        let milik = vec![self.data.clone(), lib.dir.clone()];
        let r = Run { paket, progress: Default::default(), hasil: Default::default() };
        *r.progress.stage.lock().unwrap() = if paket { "Menyiapkan paket" } else { "Menulis proyek CapCut" }.into();
        let (pr, hasil) = (r.progress.clone(), r.hasil.clone());
        self.capcut.run = Some(r);
        std::thread::spawn(move || {
            crate::sistem::busy(true);
            let v = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // Diperiksa lagi tepat sebelum menulis: CapCut bisa saja diperbarui sementara dialog terbuka.
                if paket { capcut::paket(&p, &lib, &dir, &pr) } else { capcut::kirim(&p, &capcut::siap(&tempat)?, &milik) }
            }))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Terjadi galat di dalam program")));
            crate::sistem::busy(false);
            *hasil.lock().unwrap() = Some(v.map_err(|e| format!("{e:#}")));
            lib.ping();
        });
    }
}
