# CanCut untuk Linux (fork andrizre/cancut)

Paket Linux ini dibuat di fork [andrizre/cancut](https://github.com/andrizre/cancut)
berdasarkan [PR #23](https://github.com/thumanggors/cancut/pull/23) oleh
[ZhestyRin](https://github.com/ZhestyRin) pada repo asli
[thumanggors/cancut](https://github.com/thumanggors/cancut). Ini **bukan rilis
resmi** dari pembuat CanCut; versi resmi saat ini untuk Windows dan Android.

Unduh paketnya dari halaman
[rilis fork](https://github.com/andrizre/cancut/releases).

## Kebutuhan

- Linux x86_64 dengan glibc 2.39 atau lebih baru (Ubuntu 24.04+, Debian 13+,
  Fedora 40+, Arch terkini).
- **FFmpeg** (`ffmpeg` dan `ffprobe`) terpasang dan ada di `PATH` — CanCut
  memakainya untuk membaca dan mengekspor video. Paket .deb/.rpm/.pkg.tar.zst
  menyatakannya sebagai dependensi, jadi biasanya ikut terpasang otomatis.
  Di Fedora, `ffmpeg` penuh ada di repositori RPM Fusion.
- Sesi desktop X11 atau Wayland, GPU dengan Vulkan atau OpenGL (lewat wgpu).
- `xdg-desktop-portal` beserta backend desktop Anda (GNOME/KDE biasanya sudah
  ada) untuk dialog pilih/simpan file.
- Font DejaVu/Noto/Liberation untuk huruf antarmuka dan teks video.

Data proyek dan pengaturan tersimpan di `~/.local/share/cancut`, cache di
`~/.cache/cancut` (mengikuti `XDG_DATA_HOME`/`XDG_CACHE_HOME` bila diatur).
API key yang Anda simpan berada di `~/.local/share/cancut/rahasia/` dengan
izin file 0600 — bukan di keyring sistem.

## Pasang

Debian/Ubuntu:

```sh
sudo apt install ./cancut_0.5.3-2_amd64.deb
```

Fedora/RHEL:

```sh
sudo dnf install ./cancut-0.5.3-2.x86_64.rpm
```

Arch Linux:

```sh
sudo pacman -U cancut-0.5.3-2-x86_64.pkg.tar.zst
```

Portabel (tanpa pasang, tetap butuh FFmpeg di PATH):

```sh
tar -xzf cancut-0.5.3-linux-x86_64.tar.gz
./cancut-0.5.3-linux-x86_64/cancut
```

Setelah terpasang, CanCut muncul di menu aplikasi, atau jalankan `cancut`
dari terminal. `cancut --help` menampilkan perintah baris perintah
(`info`, `encoder`, `ekspor`, `hapus-kunci`).

## Copot (uninstall)

```sh
sudo apt remove cancut        # Debian/Ubuntu
sudo dnf remove cancut        # Fedora/RHEL
sudo pacman -R cancut         # Arch
```

Untuk versi portabel, hapus saja folder hasil ekstraknya. Mencopot paket
tidak menghapus data Anda; bila ingin bersih sekalian, hapus juga
`~/.local/share/cancut` dan `~/.cache/cancut`.

## Pembaruan

CanCut Linux tidak memasang pembaruan sendiri. Tombol **Cek sekarang** di
Pengaturan (dan cek otomatis berkala bila diaktifkan) hanya memeriksa rilis
terbaru fork di GitHub dan memberi tahu bila ada paket Linux yang lebih baru;
unduh paketnya dari halaman rilis lalu pasang seperti biasa — versi paket
yang lebih tinggi (mis. `0.5.3-2` sesudah `0.5.3-1`) terpasang sebagai
upgrade dan data Anda tetap utuh.

## Encoder GPU

Ekspor memilih encoder otomatis: NVENC (NVIDIA), lalu **VAAPI** untuk kartu
AMD/Intel di Linux (butuh driver VAAPI, mis. `mesa-va-drivers`, dan akses ke
`/dev/dri/renderD*`), lalu CPU. `cancut encoder` menunjukkan encoder yang
benar-benar berfungsi di komputer Anda; pilihan manual ada di dialog ekspor
dan `cancut ekspor --mesin vaapi`.

## Batasan yang diketahui

- Pembaruan tidak dipasang otomatis di Linux (hanya pemberitahuan, lihat di
  atas).
- Teks jadi suara (TTS) bawaan sistem belum tersedia di Linux.
- Paket dibangun dan diuji di VM (Xvfb/rendering perangkat lunak), belum
  teruji di hardware desktop nyata dengan GPU fisik. Laporkan masalah di
  [issue fork](https://github.com/andrizre/cancut/issues) dengan nama distro
  dan desktop yang dipakai.

## Membangun sendiri

```sh
cargo build --release
./packaging/build-linux-packages.sh   # .deb, .rpm, .pkg.tar.zst, tar.gz ke dist/
```

Script packaging membutuhkan `dpkg-deb` (.deb), `rpmbuild` (.rpm), dan
`tar`+`zstd` (.pkg.tar.zst); format yang alatnya tidak ada dilewati dengan
peringatan.
