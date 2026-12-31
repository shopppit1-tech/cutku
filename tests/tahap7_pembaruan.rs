//! Pembaruan otomatis: dari folder dan dari server web, dan penolakan file yang diubah.
mod common;
use cutku::update::{Device, Release, Updater, hex, sign};
use common::*;
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

fn fresh(name: &str) -> PathBuf {
    let d = dir("pembaruan").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// Taruh "installer" buatan dan daftar versinya di `d`.
fn publish(d: &Path, version: &str, data: &[u8]) -> Release {
    let r = Release { version: version.into(), file: format!("CutKu-Setup-{version}.exe"), size: data.len() as u64, sha256: hex(&Sha256::digest(data)), notes: "Catatan uji".into() };
    std::fs::write(d.join(&r.file), data).unwrap();
    std::fs::write(d.join("pembaruan.json"), sign(&kunci().0, &r).unwrap()).unwrap();
    r
}
fn updater(address: &str, out: PathBuf) -> Updater {
    Updater { device: Device::Windows, address: address.into(), key: kunci().1, current: "0.2.0".into(), dir: out }
}
/// Server web kecil yang membagikan satu folder dan menghitung permintaannya.
fn serve(d: PathBuf) -> (String, Arc<AtomicUsize>) {
    use std::io::{BufRead, BufReader, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let n = Arc::new(AtomicUsize::new(0));
    let m = n.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            m.fetch_add(1, Relaxed);
            let mut lines = BufReader::new(s.try_clone().unwrap()).lines();
            let first = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|l| !l.unwrap().is_empty()) {}
            let f = d.join(first.split(' ').nth(1).unwrap().trim_start_matches('/'));
            match std::fs::read(f) {
                Ok(b) => {
                    write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()).unwrap();
                    let _ = s.write_all(&b);
                }
                Err(_) => write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap(),
            }
        }
    });
    (url, n)
}

#[test]
fn versi_baru_diunduh_dan_dipakai_ulang() {
    let d = fresh("baik");
    let data: Vec<u8> = (0..3_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let r = publish(&d, "0.3.0", &data);
    let (url, hits) = serve(d.clone());
    for (n, address) in [d.display().to_string(), url.clone()].iter().enumerate() {
        let u = updater(address, d.join(format!("unduhan-{n}")));
        std::fs::create_dir_all(&u.dir).unwrap();
        std::fs::write(u.dir.join("CutKu-Setup-0.2.0.exe"), b"lama").unwrap();
        assert_eq!(u.check().unwrap(), Some(r.clone()));
        let last = Cell::new(0.0);
        let f = u.fetch(&r, &|| false, &|p| last.set(p)).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), data);
        assert_eq!(last.get(), 1.0);
        assert_eq!(std::fs::read_dir(&u.dir).unwrap().count(), 1, "sisa lama harus hilang");
        // Sudah ada dan utuh: tidak diunduh lagi.
        let before = hits.load(Relaxed);
        assert_eq!(u.fetch(&r, &|| panic!("mengunduh ulang"), &|_| ()).unwrap(), f);
        assert_eq!(hits.load(Relaxed), before);
    }
    // Versi yang sama atau lebih lama diabaikan.
    for v in ["0.2.0", "0.1.9"] {
        publish(&d, v, b"x");
        assert_eq!(updater(&url, d.join("lain")).check().unwrap(), None, "{v}");
    }
    let e = updater(&format!("{url}/tidak-ada"), d.join("lain")).check().unwrap_err().to_string();
    assert!(e.contains("Belum ada pembaruan.json"), "{e}");
}

#[test]
fn file_yang_diubah_ditolak() {
    let d = fresh("jahat");
    let r = publish(&d, "0.3.0", b"installer asli");
    let u = updater(&d.display().to_string(), d.join("unduhan"));
    // Installer diganti, ukuran sama.
    std::fs::write(d.join(&r.file), b"installer asl!").unwrap();
    assert!(u.fetch(&r, &|| false, &|_| ()).unwrap_err().to_string().contains("ditolak"));
    // Lebih panjang dari yang dijanjikan, dan dibatalkan pengguna.
    std::fs::write(d.join(&r.file), vec![7; 1 << 20]).unwrap();
    assert!(u.fetch(&r, &|| false, &|_| ()).is_err());
    assert!(u.fetch(&r, &|| true, &|_| ()).unwrap_err().to_string().contains("Dibatalkan"));
    assert_eq!(std::fs::read_dir(&u.dir).unwrap().count(), 0, "file yang ditolak tidak boleh tersisa");
    // Daftar versi diubah tanpa kunci rahasia.
    let list = d.join("pembaruan.json");
    let text = std::fs::read_to_string(&list).unwrap();
    std::fs::write(&list, text.replace("0.3.0", "9.9.9")).unwrap();
    assert!(u.check().unwrap_err().to_string().contains("Tanda tangan"));
    // Ditandatangani kunci lain.
    let k = ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    std::fs::write(&list, sign(k.as_ref(), &r).unwrap()).unwrap();
    assert!(u.check().unwrap_err().to_string().contains("Tanda tangan"));
    // Tanda tangan sah, tetapi nama filenya mencoba keluar folder.
    for file in ["..\\..\\x.exe", "a/b.exe", "x.bat", ".exe"] {
        std::fs::write(&list, sign(&kunci().0, &Release { file: file.into(), ..r.clone() }).unwrap()).unwrap();
        assert!(u.check().unwrap_err().to_string().contains("tidak valid"), "{file}");
    }
    std::fs::write(&list, "bukan json").unwrap();
    assert!(u.check().is_err());
}
