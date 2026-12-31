//! Pembaruan otomatis di layar: cek dan unduh di latar, lalu tawarkan pemasangan.
//! CanCut Windows dan HP memperbarui dirinya masing-masing dari alamat yang sama.
use super::theme::{bold, fit, modal, pal};
use super::App;
use super::Msg;
use crate::sistem::PONSEL;
use crate::update::{self, Release, VERSION};
#[cfg(not(target_os = "linux"))]
use crate::update::{Device, Updater};
use eframe::egui::{self, RichText};
use egui_phosphor::regular as ic;
use std::path::PathBuf;
#[cfg(not(target_os = "linux"))]
use std::sync::atomic::Ordering::Release as Done;
use std::time::{Duration, Instant};

#[cfg_attr(target_os = "linux", allow(dead_code))]
const EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Clone)]
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) enum Stage {
    Idle,
    Checking,
    Downloading(String),
    Ready(Release, PathBuf),
    /// Rilis Linux lebih baru ada di fork: (tag, alamat halaman rilis).
    Available(String, String),
    Latest,
    Failed(String),
}
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) struct Updates {
    pub stage: Stage,
    pub open: bool,
    key: Vec<u8>,
    next: Instant,
}
impl Updates {
    pub fn new(key: Vec<u8>) -> Updates {
        Updates { stage: Stage::Idle, open: false, key, next: Instant::now() }
    }
}

impl App {
    fn update_address(&self) -> String {
        let a = self.settings.update_url.trim();
        if a.is_empty() { update::default_address().into() } else { a.into() }
    }
    /// Dipanggil tiap frame; bekerja hanya saat waktunya tiba dan ada tempat untuk bertanya.
    pub(crate) fn auto_update(&mut self) {
        // Di Linux cek otomatis hanya memberi tahu ada rilis fork yang lebih
        // baru; tidak mengunduh dan tidak memasang apa pun.
        if self.settings.auto_update && Instant::now() >= self.updates.next && !self.update_address().is_empty() {
            self.check_update();
        }
    }
    pub(crate) fn check_update(&mut self) {
        #[cfg(target_os = "linux")]
        self.check_linux_update();
        #[cfg(not(target_os = "linux"))]
        self.check_update_inner();
    }
    /// Cek rilis terbaru fork di GitHub. Hasilnya pemberitahuan saja.
    #[cfg(target_os = "linux")]
    fn check_linux_update(&mut self) {
        self.updates.next = Instant::now() + EVERY;
        if matches!(self.updates.stage, Stage::Checking | Stage::Available(..)) {
            return;
        }
        self.updates.stage = Stage::Checking;
        let (address, tx, lib) = (self.update_address(), self.tx.clone(), self.lib.clone());
        std::thread::spawn(move || {
            let r = update::check_linux_release(&address).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::LinuxUpdate(r));
            lib.ping();
        });
    }
    pub(crate) fn linux_updated(&mut self, r: Result<Option<(String, String)>, String>) {
        self.updates.stage = match r {
            Ok(Some((tag, url))) => Stage::Available(tag, url),
            Ok(None) => Stage::Latest,
            Err(e) => Stage::Failed(e),
        };
    }
    #[cfg(not(target_os = "linux"))]
    fn check_update_inner(&mut self) {
        self.updates.next = Instant::now() + EVERY;
        if matches!(self.updates.stage, Stage::Checking | Stage::Downloading(_) | Stage::Ready(..)) {
            return;
        }
        self.updates.stage = Stage::Checking;
        let u = Updater { device: Device::HERE, address: self.update_address(), key: self.updates.key.clone(), current: VERSION.into(), dir: self.lib.dir.join("pembaruan") };
        let (tx, lib) = (self.tx.clone(), self.lib.clone());
        std::thread::spawn(move || {
            let r = (|| {
                let Some(r) = u.check()? else {
                    u.clear();
                    return Ok(None);
                };
                let _ = tx.send(Msg::Updating(r.version.clone()));
                let job = lib.track_job(format!("Mengunduh CanCut {}", r.version));
                lib.ping();
                let f = u.fetch(&r, &|| job.cancelled(), &|p| job.set(p));
                job.finished.store(true, Done);
                Ok(Some((r, f?)))
            })();
            let _ = tx.send(Msg::Updated(r.map_err(|e: anyhow::Error| format!("{e:#}"))));
            lib.ping();
        });
    }
    /// Versi yang sudah diunduh dipasang saat CanCut ditutup, kecuali pembaruan otomatis dimatikan
    /// atau pemasangannya baru saja dimulai dari tombol.
    pub(crate) fn update_on_exit(&mut self) {
        if let (Stage::Ready(r, p), true) = (&self.updates.stage, self.settings.auto_update) {
            // Gagal di sini tidak merugikan: versi lama tetap utuh dan dicoba lagi lain kali.
            let _ = update::install_on_exit(p, r);
        }
    }
    pub(crate) fn updated(&mut self, r: Result<Option<(Release, PathBuf)>, String>) {
        self.updates.stage = match r {
            Ok(Some((r, p))) => {
                // Di HP langsung ditawarkan, kecuali sedang mengedit.
                self.updates.open |= PONSEL && !self.in_project;
                Stage::Ready(r, p)
            }
            Ok(None) => Stage::Latest,
            Err(e) => Stage::Failed(e),
        };
    }
    /// Tombol kecil di bilah atas saat versi baru sudah siap dipasang.
    pub(crate) fn update_pill(&mut self, ui: &mut egui::Ui) {
        let c = pal(ui.ctx());
        let label = match &self.updates.stage {
            Stage::Ready(r, _) => Some(r.version.clone()),
            Stage::Available(tag, _) => Some(tag.clone()),
            _ => None,
        };
        if let Some(v) = label {
            let t = if self.small { format!("{} {}", ic::DOWNLOAD_SIMPLE, v) } else { format!("{} Versi {} siap", ic::DOWNLOAD_SIMPLE, v) };
            if ui.add(egui::Button::new(RichText::new(t).color(c.accent)).stroke(egui::Stroke::new(1.0, c.accent))).clicked() {
                self.updates.open = true;
            }
        }
    }
    pub(crate) fn update_settings(&mut self, ui: &mut egui::Ui) {
        let c = pal(ui.ctx());
        ui.label(bold("Pembaruan"));
        let busy = matches!(self.updates.stage, Stage::Checking | Stage::Downloading(_));
        ui.horizontal_wrapped(|ui| {
            ui.label("Alamat");
            let hint = if update::default_address().is_empty() { "https://github.com/NAMA/PROYEK" } else { update::default_address() };
            let r = ui.add(egui::TextEdit::singleline(&mut self.settings.update_url).desired_width(270f32.min(ui.available_width() - 12.0)).hint_text(hint));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Alamat pembaruan"));
            if r.changed() && matches!(self.updates.stage, Stage::Failed(_) | Stage::Latest) {
                self.updates.stage = Stage::Idle;
            }
            if r.lost_focus() {
                self.save_settings();
            }
            let can = !self.update_address().is_empty();
            if ui.add_enabled(!busy && can, egui::Button::new("Cek sekarang")).on_disabled_hover_text(if busy { "Sedang berjalan" } else { "Isi alamat pembaruan dulu" }).clicked() {
                self.save_settings();
                self.check_update();
            }
        });
        if ui.checkbox(&mut self.settings.auto_update, if PONSEL { "Cek dan unduh versi baru otomatis" } else if cfg!(target_os = "linux") { "Cek rilis Linux baru otomatis (hanya pemberitahuan)" } else { "Perbarui otomatis (dipasang saat CanCut ditutup)" }).changed() {
            self.save_settings();
        }
        let (t, col) = match &self.updates.stage {
            _ if self.update_address().is_empty() => ("Belum aktif: isi alamat tempat versi baru CanCut disimpan.".into(), c.dim),
            Stage::Idle => ("Belum dicek.".into(), c.dim),
            Stage::Checking => ("Mengecek versi baru…".into(), c.dim),
            Stage::Downloading(v) => (format!("Mengunduh versi {v}…"), c.dim),
            Stage::Latest => (if cfg!(target_os = "linux") { format!("CanCut {} adalah rilis Linux terbaru.", update::LINUX_TAG) } else { format!("CanCut {VERSION} adalah versi terbaru.") }, c.ok),
            Stage::Failed(e) => (e.clone(), c.danger),
            Stage::Ready(r, _) => (format!("Versi {} sudah diunduh.", r.version), c.ok),
            Stage::Available(tag, _) => (format!("Rilis Linux {tag} tersedia. Unduh paketnya dari halaman rilis, lalu pasang dengan pengelola paket distro Anda."), c.ok),
        };
        ui.horizontal(|ui| {
            if matches!(self.updates.stage, Stage::Ready(..) | Stage::Available(..)) && ui.button("Lihat").clicked() {
                self.updates.open = true;
                self.show_settings = false;
            }
            ui.add(egui::Label::new(RichText::new(t).color(col)).wrap());
        });
    }
    pub(crate) fn update_dialog(&mut self, ctx: &egui::Context) {
        if let Stage::Available(tag, url) = self.updates.stage.clone() {
            if !self.updates.open {
                return;
            }
            let c = pal(ctx);
            let mut go = false;
            let m = modal(ctx, "pembaruan-linux").show(ctx, |ui| {
                fit(ui, 440.0);
                ui.heading(format!("Rilis Linux {tag} tersedia"));
                ui.label(RichText::new(format!("Versi sekarang {}. CanCut Linux tidak memasang pembaruan sendiri: unduh paket (.deb/.rpm/.pkg.tar.zst/tar.gz) dari halaman rilis, lalu pasang dengan pengelola paket distro Anda. Proyek dan pengaturan tetap tersimpan.", update::LINUX_TAG)).color(c.dim));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    go = ui.add(egui::Button::new(bold("Buka halaman rilis").color(c.on_accent)).fill(c.accent)).clicked();
                    ui.button("Nanti").clicked()
                })
                .inner
            });
            if m.inner || m.should_close() {
                self.updates.open = false;
            }
            if go {
                self.updates.open = false;
                if let Err(e) = crate::sistem::browse(&url) {
                    self.fail(format!("{e:#}"));
                }
            }
            return;
        }
        let Stage::Ready(r, path) = self.updates.stage.clone() else { return };
        if !self.updates.open {
            return;
        }
        let c = pal(ctx);
        let mut go = false;
        let m = modal(ctx, "pembaruan").show(ctx, |ui| {
            fit(ui, 440.0);
            ui.heading(format!("CanCut {} siap dipasang", r.version));
            ui.label(RichText::new(format!("Versi sekarang {VERSION}. Proyek dan pengaturan tetap tersimpan.")).color(c.dim));
            if !r.notes.is_empty() {
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| ui.label(&r.notes));
            }
            if !PONSEL && self.settings.auto_update {
                ui.label(RichText::new("Bila memilih Nanti, versi ini dipasang saat CanCut ditutup.").color(c.dim).small());
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                go = ui.add(egui::Button::new(bold(if PONSEL { "Pasang" } else { "Pasang dan buka ulang" }).color(c.on_accent)).fill(c.accent)).clicked();
                ui.button("Nanti").clicked()
            })
            .inner
        });
        if m.inner || m.should_close() {
            self.updates.open = false;
        }
        if go && self.export.running() {
            self.fail("Ekspor masih berjalan. Tunggu selesai, lalu pasang pembaruan.");
        } else if go {
            self.updates.open = false;
            // Android mengganti aplikasinya tanpa menunggu, jadi proyek disimpan lebih dulu.
            if self.in_project {
                self.store.save(self.p.clone());
                self.store.flush();
            }
            match update::install(&path, &r) {
                Ok(true) => {
                    self.updates.stage = Stage::Idle;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Ok(false) => self.say(if PONSEL { "CanCut menutup sebentar saat versi baru dipasang, lalu bisa dibuka lagi. Bila Android bertanya, setujui pemasangannya." } else { "Installer dibuka. Ikuti langkahnya untuk memasang versi baru." }),
                Err(e) => {
                    if !path.exists() {
                        self.updates.stage = Stage::Idle;
                    }
                    self.fail(format!("{e:#}"));
                }
            }
        }
    }
}
