#!/bin/sh
# Build paket Linux CanCut (.deb, .rpm, .pkg.tar.zst, tar.gz portabel)
# dari binary release.
#
#   ./packaging/build-linux-packages.sh            # cargo build --release, lalu paketkan
#   SKIP_BUILD=1 ./packaging/build-linux-packages.sh
#
# Alat per format: dpkg-deb (.deb), rpmbuild (.rpm), tar+zstd (.pkg.tar.zst).
# Format yang alatnya tidak ada dilewati dengan peringatan.
set -eu
umask 022

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
export PATH="$HOME/.cargo/bin:$PATH"

version="$(grep -m1 '^version = ' Cargo.toml | sed 's/.*\"\(.*\)\".*/\1/')"
pkgrel="${PKGREL:-2}"
arch="$(uname -m)"
case "$arch" in
  x86_64) deb_arch=amd64 ;;
  aarch64) deb_arch=arm64 ;;
  *) deb_arch="$arch" ;;
esac

if [ "${SKIP_BUILD:-0}" != "1" ]; then
  cargo build --release
fi
bin="target/release/cancut"
[ -x "$bin" ] || { echo "binary tidak ditemukan: $bin" >&2; exit 1; }

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
tree="$stage/tree"
mkdir -p "$tree/usr/bin" \
  "$tree/usr/share/applications" \
  "$tree/usr/share/metainfo" \
  "$tree/usr/share/man/man1" \
  "$tree/usr/share/licenses/cancut" \
  "$tree/usr/share/doc/cancut"
for sz in 48 64 128 256; do
  mkdir -p "$tree/usr/share/icons/hicolor/${sz}x${sz}/apps"
done
install -m755 "$bin" "$tree/usr/bin/cancut"
install -m644 packaging/linux/cancut.desktop \
  "$tree/usr/share/applications/cancut.desktop"
install -m644 packaging/linux/cancut.metainfo.xml \
  "$tree/usr/share/metainfo/cancut.metainfo.xml"
install -m644 packaging/linux/cancut.1 \
  "$tree/usr/share/man/man1/cancut.1"
# Ikon multi-ukuran dari logo 256px (ffmpeg wajib ada untuk aplikasi ini,
# dan juga ada di mesin build); tanpa ffmpeg cukup ukuran 256.
for sz in 48 64 128; do
  if command -v ffmpeg >/dev/null 2>&1; then
    ffmpeg -v error -y -i assets/logo.png -vf "scale=$sz:$sz" \
      "$tree/usr/share/icons/hicolor/${sz}x${sz}/apps/cancut.png"
  fi
done
install -m644 assets/logo.png \
  "$tree/usr/share/icons/hicolor/256x256/apps/cancut.png"
install -m644 LICENSE "$tree/usr/share/licenses/cancut/LICENSE"
install -m644 docs/LINUX.md "$tree/usr/share/doc/cancut/README-linux.md"

mkdir -p dist
desc="Editor video gratis dan open source, tanpa watermark"
long_desc="CanCut adalah editor video desktop (timeline banyak trek, efek/filter/transisi GPU lewat wgpu, subtitle otomatis di perangkat, ekspor H.264/HEVC). Paket Linux dari fork andrizre/cancut berdasarkan PR #23 oleh ZhestyRin; bukan rilis resmi. Membutuhkan FFmpeg (ffmpeg dan ffprobe) di PATH untuk membaca dan mengekspor video. Data tersimpan di ~/.local/share/cancut."

# Binary dibangun terhadap glibc 2.39 (Ubuntu 24.04); glibc lebih lama tidak
# bisa menjalankannya, jadi .deb/.rpm menyatakan batas itu secara eksplisit.
# Pustaka yang benar-benar tertaut (cek ldd): libc, libgcc, libm, libasound
# (cpal). libxkbcommon (+ -x11) di-dlopen winit dan aplikasi panik tanpanya,
# jadi dependensi keras. Dialog file memakai portal XDG (rfd), jadi
# xdg-desktop-portal juga keras. Wayland/Vulkan/GL di-dlopen winit/wgpu,
# jadi rekomendasi/optdepend. FFmpeg dipanggil sebagai program terpisah dan
# wajib ada, jadi dependensi keras.

# ---------------------------------------------------------------- .deb
if command -v dpkg-deb >/dev/null 2>&1; then
  deb="$stage/deb"
  cp -a "$tree" "$deb"
  mkdir -p "$deb/DEBIAN"
  installed_kb="$(du -sk "$tree" | cut -f1)"
  cat > "$deb/DEBIAN/control" <<EOF
Package: cancut
Version: $version-$pkgrel
Section: video
Priority: optional
Architecture: $deb_arch
Maintainer: andrizre <andrizre@users.noreply.github.com>
Installed-Size: $installed_kb
Depends: libc6 (>= 2.39), libgcc-s1, libasound2t64 | libasound2, libxkbcommon0, libxkbcommon-x11-0, ffmpeg, xdg-desktop-portal, fonts-dejavu-core | fonts-noto-core | fonts-liberation
Recommends: libwayland-client0, libvulkan1, libgl1, xdg-utils, libva2, mesa-va-drivers
Homepage: https://github.com/andrizre/cancut
Description: $desc
 $long_desc
EOF
  out="dist/cancut_${version}-${pkgrel}_${deb_arch}.deb"
  dpkg-deb --root-owner-group --build "$deb" "$out" >/dev/null
  echo "$out"
else
  echo "lewati .deb: dpkg-deb tidak ditemukan" >&2
fi

# ---------------------------------------------------------------- .rpm
if command -v rpmbuild >/dev/null 2>&1; then
  rpmtop="$stage/rpm"
  mkdir -p "$rpmtop/BUILD" "$rpmtop/RPMS" "$rpmtop/SOURCES" "$rpmtop/SPECS" "$rpmtop/SRPMS"
  cat > "$rpmtop/SPECS/cancut.spec" <<EOF
%define debug_package %{nil}
%define _build_id_links none
Name:           cancut
Version:        $version
Release:        $pkgrel%{?dist}
Summary:        $desc
License:        GPL-3.0-only
URL:            https://github.com/andrizre/cancut
BuildArch:      $arch
AutoReqProv:    no
Requires:       glibc >= 2.39, libgcc, alsa-lib, libxkbcommon, libxkbcommon-x11, ffmpeg, xdg-desktop-portal, dejavu-sans-fonts
Recommends:     wayland-libs, vulkan-loader, mesa-libGL, xdg-utils, libva, mesa-va-drivers

%description
$long_desc

%install
mkdir -p %{buildroot}
cp -a $tree/. %{buildroot}/

%files
/usr/bin/cancut
/usr/share/applications/cancut.desktop
/usr/share/metainfo/cancut.metainfo.xml
/usr/share/man/man1/cancut.1*
/usr/share/icons/hicolor/*/apps/cancut.png
/usr/share/licenses/cancut/LICENSE
/usr/share/doc/cancut/README-linux.md

%changelog
* $(LC_ALL=C date '+%a %b %d %Y') andrizre <andrizre@users.noreply.github.com> - $version-$pkgrel
- Paket Linux dari fork andrizre/cancut (berbasis PR #23 ZhestyRin)
EOF
  rpmbuild -bb --define "_topdir $rpmtop" "$rpmtop/SPECS/cancut.spec" >/dev/null
  built="$(find "$rpmtop/RPMS" -name '*.rpm' | head -1)"
  out="dist/$(basename "$built")"
  cp "$built" "$out"
  echo "$out"
else
  echo "lewati .rpm: rpmbuild tidak ditemukan (pasang paket rpm)" >&2
fi

# ---------------------------------------------------------------- .pkg.tar.zst (Arch)
if command -v zstd >/dev/null 2>&1; then
  arch_stage="$stage/arch"
  cp -a "$tree" "$arch_stage"
  size="$(du -sb "$tree" | cut -f1)"
  cat > "$arch_stage/.PKGINFO" <<EOF
pkgname = cancut
pkgbase = cancut
pkgver = $version-$pkgrel
pkgdesc = $desc
url = https://github.com/andrizre/cancut
builddate = $(date +%s)
packager = andrizre
size = $size
arch = $arch
license = GPL-3.0-only
depend = glibc
depend = gcc-libs
depend = alsa-lib
depend = libxkbcommon
depend = libxkbcommon-x11
depend = ffmpeg
depend = xdg-desktop-portal
depend = ttf-dejavu
optdepend = wayland: sesi Wayland
optdepend = vulkan-icd-loader: renderer GPU Vulkan
optdepend = vulkan-driver: driver Vulkan (atau mesa lavapipe)
optdepend = libglvnd: renderer OpenGL
optdepend = xdg-utils: membuka folder dan browser dari aplikasi
optdepend = libva: encoder GPU VAAPI (AMD/Intel)
optdepend = libva-driver: driver VAAPI sesuai GPU
EOF
  python3 - "$arch_stage" <<'PY'
import hashlib, pathlib, sys
stage = pathlib.Path(sys.argv[1])
lines = ["#mtree"]
for path in sorted(stage.rglob("*")):
    rel = "./" + str(path.relative_to(stage))
    st = path.lstat()
    if path.is_dir():
        lines.append(f"{rel} time={int(st.st_mtime)}.0 type=dir uid=0 gid=0 mode={oct(st.st_mode)[-3:]}")
    elif path.is_file() and rel != "./.MTREE":
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        lines.append(f"{rel} time={int(st.st_mtime)}.0 type=file uid=0 gid=0 mode={oct(st.st_mode)[-3:]} size={st.st_size} sha256digest={digest}")
(stage / ".MTREE").write_text("\n".join(lines) + "\n")
PY
  out="dist/cancut-$version-$pkgrel-$arch.pkg.tar.zst"
  tar --sort=name --owner=0 --group=0 --numeric-owner -cf - -C "$arch_stage" .PKGINFO .MTREE usr \
    | zstd -q -f -19 -o "$out"
  echo "$out"
else
  echo "lewati .pkg.tar.zst: zstd tidak ditemukan" >&2
fi

# ---------------------------------------------------------------- tar.gz portabel
portable="$stage/cancut-$version-linux-$arch"
mkdir -p "$portable"
install -m755 "$bin" "$portable/cancut"
install -m644 packaging/linux/cancut.desktop "$portable/cancut.desktop"
install -m644 assets/logo.png "$portable/cancut.png"
install -m644 LICENSE "$portable/LICENSE"
install -m644 docs/LINUX.md "$portable/README-linux.md"
out="dist/cancut-$version-linux-$arch.tar.gz"
tar --sort=name --owner=0 --group=0 --numeric-owner -czf "$out" -C "$stage" "cancut-$version-linux-$arch"
echo "$out"
