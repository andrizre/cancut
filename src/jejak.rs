//! Membaca tempat crash dari jejak yang disimpan Android 12 ke atas (protobuf `Tombstone`).
//! Yang diambil hanya nama sinyal, nama pustaka, dan nama fungsi; isi memori, log sistem, dan daftar
//! file yang terbuka ada juga di sana, tetapi tidak pernah dibaca.

/// Satu isian protobuf: nomor, angka, dan isinya bila berupa rangkaian byte.
struct Isian<'a> {
    nomor: u64,
    angka: u64,
    isi: &'a [u8],
}
struct Pesan<'a>(&'a [u8]);
impl Pesan<'_> {
    fn varint(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for i in 0..10 {
            let (b, sisa) = self.0.split_first()?;
            self.0 = sisa;
            v |= ((b & 0x7f) as u64) << (7 * i).min(63);
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
}
impl<'a> Iterator for Pesan<'a> {
    type Item = Isian<'a>;
    fn next(&mut self) -> Option<Isian<'a>> {
        let kunci = self.varint()?;
        let (nomor, mut angka, mut isi) = (kunci >> 3, 0, &[][..]);
        let mut ambil = |s: &mut Self, n: usize| {
            let (a, b) = s.0.split_at_checked(n)?;
            s.0 = b;
            isi = a;
            Some(())
        };
        match kunci & 7 {
            0 => angka = self.varint()?,
            1 => ambil(self, 8)?,
            2 => {
                let n = usize::try_from(self.varint()?).ok()?;
                ambil(self, n)?;
            }
            5 => ambil(self, 4)?,
            _ => return None,
        }
        Some(Isian { nomor, angka, isi })
    }
}

/// Nama pustaka saja, tanpa foldernya.
fn pustaka(b: &[u8]) -> Option<&str> {
    let n = std::str::from_utf8(b).ok()?.rsplit(['/', '!']).next()?;
    (n.contains(".so") && n.len() <= 80 && n.bytes().all(|c| c.is_ascii_alphanumeric() || b"._+-@".contains(&c))).then_some(n)
}
/// Nama fungsi C; nama lain dilewati.
fn fungsi(b: &[u8]) -> Option<&str> {
    let n = std::str::from_utf8(b).ok()?;
    (!n.is_empty() && n.len() <= 80 && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')).then_some(n)
}

/// Ringkasan satu baris: sinyal, lalu fungsi terdalam lebih dulu.
pub fn ringkas(jejak: &[u8]) -> Option<String> {
    let mut tid = 0;
    let mut sinyal = None;
    let mut habis = false;
    let mut utas: Vec<(u64, &[u8])> = vec![];
    for f in Pesan(jejak) {
        match f.nomor {
            6 => tid = f.angka,
            10 => {
                // Nama sinyal, lalu nama kodenya, mis. SIGSEGV SEGV_ACCERR.
                let nama = |n| Pesan(f.isi).find(|s| s.nomor == n).and_then(|s| fungsi(s.isi));
                sinyal = nama(2).map(|s| nama(4).map_or(s.into(), |k| format!("{s} {k}")));
            }
            // Dugaan sebab dari Android. Kalimatnya sendiri tidak disalin.
            15 => habis |= Pesan(f.isi).any(|s| s.nomor == 1 && String::from_utf8_lossy(s.isi).contains("stack overflow")),
            16 => {
                // Peta nomor utas ke utasnya.
                let mut id = 0;
                let mut isi = None;
                for m in Pesan(f.isi) {
                    match m.nomor {
                        1 => id = m.angka,
                        2 => isi = Some(m.isi),
                        _ => {}
                    }
                }
                utas.extend(isi.map(|i| (id, i)));
            }
            _ => {}
        }
    }
    let isi = utas.iter().find(|u| u.0 == tid)?.1;
    let mut baris: Vec<String> = vec![];
    for b in Pesan(isi).filter(|f| f.nomor == 4) {
        let (mut nama, mut file) = (None, None);
        for f in Pesan(b.isi) {
            match f.nomor {
                4 => nama = fungsi(f.isi),
                6 => file = pustaka(f.isi),
                _ => {}
            }
        }
        let t = match (file, nama) {
            (Some(f), Some(n)) => format!("{f} {n}"),
            (Some(f), None) => f.into(),
            _ => continue,
        };
        if baris.last() != Some(&t) {
            baris.push(t);
        }
        if baris.len() == 12 {
            break;
        }
    }
    (!baris.is_empty()).then(|| {
        let s = sinyal.unwrap_or("sinyal tidak dikenal".into());
        format!("{s}{}: {}", if habis { ", tumpukan memori habis" } else { "" }, baris.join(" < "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn angka(mut v: u64) -> Vec<u8> {
        let mut o = vec![];
        while v >= 0x80 {
            o.push(v as u8 | 0x80);
            v >>= 7;
        }
        o.push(v as u8);
        o
    }
    fn nilai(n: u64, v: u64) -> Vec<u8> {
        [angka(n << 3), angka(v)].concat()
    }
    fn isi(n: u64, b: &[u8]) -> Vec<u8> {
        [angka(n << 3 | 2), angka(b.len() as u64), b.to_vec()].concat()
    }
    fn bingkai(f: &str, file: &str) -> Vec<u8> {
        isi(4, &[nilai(1, 4096), isi(4, f.as_bytes()), isi(6, file.as_bytes())].concat())
    }
    fn contoh() -> Vec<u8> {
        let lain = [nilai(1, 7), isi(4, &isi(6, b"/system/lib64/libc.so"))].concat();
        let crash = [
            nilai(1, 4221),
            isi(2, b"video-rahasia.mp4"),
            bingkai("vkCreateGraphicsPipelines", "/vendor/lib64/hw/vulkan.mt6765.so"),
            bingkai("video rahasia.mp4", "/data/app/~~x==/base.apk!libcancut.so"),
            bingkai("", "/storage/emulated/0/video-rahasia.mp4"),
        ]
        .concat();
        [
            nilai(5, 4200),
            nilai(6, 4221),
            isi(10, &[nilai(1, 11), isi(2, b"SIGSEGV")].concat()),
            isi(14, b"pesan rahasia"),
            isi(16, &[nilai(1, 7), isi(2, &lain)].concat()),
            isi(16, &[nilai(1, 4221), isi(2, &crash)].concat()),
            isi(18, b"log rahasia"),
        ]
        .concat()
    }
    #[test]
    fn hanya_pustaka_dan_fungsi_utas_yang_crash() {
        assert_eq!(ringkas(&contoh()).unwrap(), "SIGSEGV: vulkan.mt6765.so vkCreateGraphicsPipelines < libcancut.so");
    }
    #[test]
    fn kode_sinyal_dan_tumpukan_habis() {
        let mut j = contoh();
        j.extend(isi(10, &[nilai(1, 11), isi(2, b"SIGSEGV"), nilai(3, 2), isi(4, b"SEGV_ACCERR")].concat()));
        j.extend(isi(15, &isi(1, b"stack pointer is close to top of stack; likely stack overflow. rahasia")));
        let r = ringkas(&j).unwrap();
        assert!(r.starts_with("SIGSEGV SEGV_ACCERR, tumpukan memori habis: ") && !r.contains("rahasia"), "{r}");
    }
    #[test]
    fn jejak_rusak_tidak_membuat_panik() {
        let b = contoh();
        for n in 0..b.len() {
            let _ = ringkas(&b[..n]);
            let mut c = b.clone();
            c[n] ^= 0xff;
            let _ = ringkas(&c);
        }
        assert_eq!((ringkas(&[]), ringkas(&[0xff; 64])), (None, None));
    }
}
