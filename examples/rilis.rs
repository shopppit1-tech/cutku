//! Alat pembuat rilis; dipanggil installer/buat.py.
//!   rilis kunci KUNCI_RAHASIA KUNCI_PUBLIK          buat pasangan kunci (tidak menimpa yang ada)
//!   rilis tanda KUNCI_RAHASIA VERSI INSTALLER CATATAN HASIL.json
use anyhow::{Context, Result, bail, ensure};
use cutku::update::{Release, hex, release_key, sign, unhex};
use ring::signature::KeyPair;
use sha2::{Digest, Sha256};
use std::path::Path;

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["kunci", secret, public] => {
            ensure!(!Path::new(secret).exists(), "{secret} sudah ada");
            let k = ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).map_err(|_| anyhow::anyhow!("Kunci gagal dibuat"))?;
            let pair = ring::signature::Ed25519KeyPair::from_pkcs8(k.as_ref()).unwrap();
            std::fs::write(secret, hex(k.as_ref()))?;
            std::fs::write(public, hex(pair.public_key().as_ref()) + "\n")?;
        }
        ["tanda", secret, version, file, notes, out] => {
            let b = std::fs::read(file)?;
            let name = Path::new(file).file_name().context("Nama installer kosong")?.to_string_lossy().into_owned();
            let secret = unhex(&std::fs::read_to_string(secret)?)?;
            // Pasangan yang salah akan ditolak semua CutKu yang sudah terpasang.
            let pair = ring::signature::Ed25519KeyPair::from_pkcs8_maybe_unchecked(&secret).map_err(|e| anyhow::anyhow!("Kunci rahasia tidak valid: {e}"))?;
            ensure!(pair.public_key().as_ref() == release_key(), "Kunci rahasia bukan pasangan assets/kunci-rilis.pub");
            let r = Release { version: version.into(), file: name, size: b.len() as u64, sha256: hex(&Sha256::digest(&b)), notes: std::fs::read_to_string(notes)?.trim().into() };
            std::fs::write(out, sign(&secret, &r)?)?;
        }
        _ => bail!("Pemakaian: rilis kunci RAHASIA PUBLIK | rilis tanda RAHASIA VERSI INSTALLER CATATAN HASIL"),
    }
    Ok(())
}
