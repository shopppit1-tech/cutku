//! Login dengan akun Google. Kata sandi tidak pernah lewat CutKu: pengguna masuk di browsernya sendiri.
//! Windows menerima jawabannya di 127.0.0.1 (PKCE); HP memakai kode di google.com/device, karena
//! Google tidak lagi menerima cara 127.0.0.1 dari aplikasi Android.
use crate::sistem::{self, PONSEL};
use crate::{secrets, update::VERSION};
use anyhow::{Context, Result, anyhow, bail, ensure};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Folder tersembunyi milik CutKu di Drive pengguna. File Drive lainnya tidak bisa dibaca dengan izin ini.
pub const DRIVE: &str = "https://www.googleapis.com/auth/drive.appdata";
const BROWSER_WAIT: Duration = Duration::from_secs(600);

#[derive(Clone, Debug)]
pub struct Server {
    pub auth: String,
    pub device: String,
    pub token: String,
    pub userinfo: String,
    pub drive: String,
    pub upload: String,
}
impl Default for Server {
    fn default() -> Self {
        Server {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            device: "https://oauth2.googleapis.com/device/code".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            userinfo: "https://openidconnect.googleapis.com/v1/userinfo".into(),
            drive: "https://www.googleapis.com/drive/v3".into(),
            upload: "https://www.googleapis.com/upload/drive/v3/files".into(),
        }
    }
}
impl Server {
    /// Server tiruan untuk tes.
    pub fn at(base: &str) -> Server {
        let u = |p: &str| format!("{base}{p}");
        Server { auth: u("/auth"), device: u("/device/code"), token: u("/token"), userinfo: u("/userinfo"), drive: u("/drive/v3"), upload: u("/upload/drive/v3/files") }
    }
}

/// Pengenal CutKu di Google Cloud. Rahasianya tidak dianggap rahasia untuk aplikasi yang dipasang.
#[derive(Clone, PartialEq, Debug)]
pub struct Client {
    pub id: String,
    pub secret: String,
}
impl Client {
    fn new(id: &str, secret: &str) -> Result<Client> {
        let (id, secret) = (id.trim(), secret.trim());
        ensure!(id.ends_with(".apps.googleusercontent.com") && id.len() < 200 && !id.contains(char::is_whitespace), "Client ID Google tidak valid");
        ensure!(!secret.is_empty() && secret.len() < 200 && !secret.contains(char::is_whitespace), "Client secret Google tidak valid");
        Ok(Client { id: id.into(), secret: secret.into() })
    }
    /// Pengenal bawaan dari `assets/google.txt`; kosong bila pemilik CutKu belum mengisinya.
    pub fn builtin() -> Option<Client> {
        Client::from_list(include_str!("../assets/google.txt"), if PONSEL { "hp" } else { "windows" })
    }
    fn from_list(text: &str, device: &str) -> Option<Client> {
        let get = |k: &str| text.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('=')).find(|(n, _)| n.trim() == format!("{device}_{k}")).map(|v| v.1.trim());
        Client::new(get("id")?, get("rahasia")?).ok()
    }
    /// Baca file JSON yang diunduh dari halaman Clients di Google Cloud.
    pub fn from_json(text: &str) -> Result<Client> {
        let v: Value = serde_json::from_str(text).map_err(|_| anyhow!("Ini bukan file JSON dari Google Cloud"))?;
        ensure!(v.get("web").is_none(), "File ini untuk situs web. Buat client berjenis {}.", Client::kind());
        let c = v.get("installed").context("Ini bukan file client OAuth dari Google Cloud")?;
        let s = |k: &str| c[k].as_str().unwrap_or("");
        Client::new(s("client_id"), s("client_secret"))
    }
    /// Jenis client yang harus dibuat untuk perangkat ini.
    pub fn kind() -> &'static str {
        if PONSEL { "TVs and Limited Input devices" } else { "Desktop app" }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub email: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    refresh: String,
    who: Profile,
}
struct State {
    client: Option<Client>,
    saved: Option<Saved>,
    access: Option<(String, Instant)>,
}
/// Yang harus diketik pengguna di halaman Google.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub code: String,
    pub url: String,
}

type Open = Box<dyn Fn(&str) -> Result<()> + Send + Sync>;
pub struct Account {
    pub server: Server,
    /// Benar: login memakai kode, bukan browser yang kembali sendiri.
    pub by_code: bool,
    open: Open,
    vault: String,
    builtin: bool,
    state: Mutex<State>,
}

pub(crate) fn http(url: &str, limit: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(format!("CutKu/{VERSION}"))
        .https_only(url.starts_with("https://"))
        .http_status_as_error(false)
        // Unggahan memakai jawaban 308 sebagai "lanjutkan", bukan pengalihan.
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(limit))
        // Sambungan yang macet cepat ketahuan, sehingga bisa disambung lagi.
        .timeout_per_read(Some(Duration::from_secs(60)))
        .timeout_per_write(Some(Duration::from_secs(60)))
        .build()
        .into()
}
pub(crate) const OFFLINE: &str = "Google tidak terjangkau. Periksa sambungan internet";

fn random() -> Result<String> {
    let mut b = [0u8; 32];
    SystemRandom::new().fill(&mut b).map_err(|_| anyhow!("Angka acak tidak tersedia"))?;
    Ok(base64url(&b))
}
fn base64url(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for c in b.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..=c.len()).for_each(|i| s.push(A[(v >> (18 - 6 * i)) as usize & 63] as char));
    }
    s
}
pub(crate) fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(if b[i] == b'+' { b' ' } else { b[i] }));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn query(target: &str, key: &str) -> Option<String> {
    target.split_once('?')?.1.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == key).map(|p| unescape(p.1))
}

impl Account {
    /// Akun CutKu yang sebenarnya di perangkat ini.
    pub fn new() -> Account {
        #[cfg(debug_assertions)]
        if let Some(base) = option_env!("CUTKU_UJI_GOOGLE").map(String::from).or_else(|| std::fs::read_to_string(crate::store::data_dir().join("uji-google.txt")).ok()) {
            // Hanya di versi uji: server tiruan di komputer pembuat.
            let mut a = Account::with(Server::at(base.trim()), "google-uji", sistem::browse);
            a.set_builtin(Client { id: "uji.apps.googleusercontent.com".into(), secret: "uji".into() });
            return a;
        }
        let mut a = Account::with(Server::default(), "google", sistem::browse);
        if let Some(c) = Client::builtin() {
            a.set_builtin(c);
        }
        a
    }
    /// `vault` adalah nama di brankas sistem; kosong berarti hanya diingat selama program berjalan.
    pub fn with(server: Server, vault: &str, open: impl Fn(&str) -> Result<()> + Send + Sync + 'static) -> Account {
        let load = |n: String| if vault.is_empty() { None } else { secrets::load(&n) };
        let client = load(format!("{vault}-klien")).and_then(|s| s.split_once(' ').and_then(|(i, k)| Client::new(i, k).ok()));
        let saved = load(vault.into()).and_then(|s| serde_json::from_str(&s).ok());
        Account { server, by_code: PONSEL, open: Box::new(open), vault: vault.into(), builtin: false, state: Mutex::new(State { client, saved, access: None }) }
    }
    fn keep(&self, name: &str, v: Option<&str>) -> Result<()> {
        match v {
            _ if self.vault.is_empty() => Ok(()),
            Some(v) => secrets::save(name, v),
            None => secrets::delete(name),
        }
    }
    pub fn set_builtin(&mut self, c: Client) {
        self.builtin = true;
        self.state.get_mut().unwrap().client = Some(c);
    }
    /// Pengenal Google sudah ada, jadi login bisa dipakai.
    pub fn ready(&self) -> bool {
        self.state.lock().unwrap().client.is_some()
    }
    /// Pengenalnya dipasang sendiri di perangkat ini dan boleh diganti.
    pub fn own_client(&self) -> bool {
        !self.builtin && self.ready()
    }
    pub fn set_client(&self, c: Option<Client>) -> Result<()> {
        let name = format!("{}-klien", self.vault);
        self.keep(&name, c.as_ref().map(|c| format!("{} {}", c.id, c.secret)).as_deref())?;
        self.state.lock().unwrap().client = c;
        Ok(())
    }
    pub fn profile(&self) -> Option<Profile> {
        self.state.lock().unwrap().saved.as_ref().map(|s| s.who.clone())
    }
    pub fn browse(&self, url: &str) -> Result<()> {
        ensure!(url.starts_with("https://") || url.starts_with("http://"), "Alamat tidak valid");
        (self.open)(url)
    }
    /// Lupakan akun di perangkat ini saja. Izinnya sengaja tidak dicabut di Google:
    /// pencabutan berlaku untuk semua perangkat, jadi HP akan ikut keluar.
    pub fn logout(&self) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.saved = None;
        s.access = None;
        self.keep(&self.vault, None)
    }
    fn client(&self) -> Result<Client> {
        self.state.lock().unwrap().client.clone().context("Login Google belum disiapkan")
    }

    /// Kirim formulir ke Google. Hasilnya status dan isi JSON.
    fn form(&self, url: &str, fields: &[(&str, &str)]) -> Result<(u16, Value)> {
        let mut r = http(url, Duration::from_secs(30)).post(url).send_form(fields.iter().copied()).map_err(|e| anyhow!("{OFFLINE} ({e})"))?;
        let st = r.status().as_u16();
        let t = r.body_mut().with_config().limit(1 << 20).read_to_string().map_err(|_| anyhow!(OFFLINE))?;
        Ok((st, serde_json::from_str(&t).unwrap_or(Value::Null)))
    }
    fn refusal(st: u16, v: &Value) -> anyhow::Error {
        let e = v["error"].as_str().or(v["error_code"].as_str()).unwrap_or("");
        anyhow!(match e {
            "access_denied" => "Login ditolak atau dibatalkan di halaman Google.".into(),
            "expired_token" => "Kode sudah kedaluwarsa. Minta kode baru.".into(),
            "invalid_client" | "unauthorized_client" => format!("Google tidak mengenali Client ID ini. Pastikan jenisnya {}.", Client::kind()),
            "admin_policy_enforced" | "org_internal" => "Akun ini tidak diizinkan oleh administratornya.".into(),
            "rate_limit_exceeded" => "Terlalu banyak percobaan. Coba lagi beberapa menit lagi.".into(),
            "" => format!("Google menolak permintaan ({st})."),
            e => format!("Google menolak permintaan ({st}: {e})."),
        })
    }

    /// Login lewat browser komputer. Menunggu sampai selesai, dibatalkan, atau 10 menit.
    pub fn login_browser(&self, stop: &dyn Fn() -> bool) -> Result<Profile> {
        let c = self.client()?;
        let l = TcpListener::bind("127.0.0.1:0").context("Login tidak bisa menerima jawaban browser")?;
        l.set_nonblocking(true)?;
        let back = format!("http://127.0.0.1:{}", l.local_addr()?.port());
        let (proof, state) = (random()?, random()?);
        let challenge = base64url(&Sha256::digest(&proof));
        let url = format!(
            "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={challenge}&code_challenge_method=S256&state={state}&prompt=select_account%20consent",
            self.server.auth,
            escape(&c.id),
            escape(&back),
            escape(&format!("openid email profile {DRIVE}"))
        );
        self.browse(&url)?;
        let end = Instant::now() + BROWSER_WAIT;
        let code = loop {
            ensure!(!stop(), "Dibatalkan");
            ensure!(Instant::now() < end, "Login tidak diselesaikan di browser. Coba lagi.");
            match l.accept() {
                Ok((s, _)) => {
                    if let Some(r) = answer(s, &state) {
                        break r.map_err(|e| Account::refusal(400, &serde_json::json!({ "error": e })))?;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(60)),
            }
        };
        let (st, v) = self.form(&self.server.token, &[("client_id", &c.id), ("client_secret", &c.secret), ("code", &code), ("code_verifier", &proof), ("grant_type", "authorization_code"), ("redirect_uri", &back)])?;
        ensure!(st == 200, Account::refusal(st, &v));
        self.accept(&v, stop)
    }

    /// Login dengan kode untuk HP. `show` menerima kode yang harus diketik pengguna.
    pub fn login_code(&self, show: &dyn Fn(Code), stop: &dyn Fn() -> bool) -> Result<Profile> {
        let c = self.client()?;
        let (st, v) = self.form(&self.server.device, &[("client_id", &c.id), ("scope", &format!("openid email profile {DRIVE}"))])?;
        ensure!(st == 200, Account::refusal(st, &v));
        let s = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).context("Jawaban Google tidak lengkap");
        let device = s("device_code")?;
        show(Code { code: s("user_code")?.into(), url: s("verification_url").or(s("verification_uri"))?.into() });
        let end = Instant::now() + Duration::from_secs(v["expires_in"].as_u64().unwrap_or(1800).min(3600));
        let mut every = Duration::from_millis((v["interval"].as_f64().unwrap_or(5.0).clamp(0.05, 60.0) * 1000.0) as u64);
        loop {
            let next = Instant::now() + every;
            while Instant::now() < next {
                ensure!(!stop(), "Dibatalkan");
                std::thread::sleep(Duration::from_millis(50).min(every));
            }
            ensure!(Instant::now() < end, "Kode sudah kedaluwarsa. Minta kode baru.");
            // Sinyal yang hilang sebentar saat berpindah ke browser tidak menggagalkan login.
            let Ok((st, v)) = self.form(&self.server.token, &[("client_id", &c.id), ("client_secret", &c.secret), ("device_code", device), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")]) else { continue };
            match (st, v["error"].as_str()) {
                (200, _) => return self.accept(&v, stop),
                (_, Some("authorization_pending")) | (500.., _) => {}
                (_, Some("slow_down")) => every += Duration::from_secs(5),
                _ => return Err(Account::refusal(st, &v)),
            }
        }
    }

    fn accept(&self, v: &Value, stop: &dyn Fn() -> bool) -> Result<Profile> {
        let access = v["access_token"].as_str().context("Jawaban Google tidak lengkap")?;
        let refresh = v["refresh_token"].as_str().context("Google tidak memberi izin masuk yang bertahan. Coba login lagi.")?;
        ensure!(v["scope"].as_str().unwrap_or("").split(' ').any(|s| s == DRIVE), "Izin penyimpanan CutKu belum dicentang di halaman Google. Login lagi dan centang izinnya.");
        let u = &self.server.userinfo;
        let mut r = http(u, Duration::from_secs(30)).get(u).header("Authorization", format!("Bearer {access}")).call().map_err(|e| anyhow!("{OFFLINE} ({e})"))?;
        ensure!(r.status() == 200, "Nama akun tidak bisa dibaca dari Google ({})", r.status().as_u16());
        let i: Value = r.body_mut().with_config().limit(1 << 20).read_json().context("Nama akun tidak bisa dibaca dari Google")?;
        let email = i["email"].as_str().context("Google tidak mengirim alamat email akun")?.to_string();
        let who = Profile { name: i["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(&email).into(), email };
        ensure!(!stop(), "Dibatalkan");
        let saved = Saved { refresh: refresh.into(), who: who.clone() };
        let mut s = self.state.lock().unwrap();
        self.keep(&self.vault, Some(&serde_json::to_string(&saved)?)).context("Login tidak bisa disimpan di brankas sistem")?;
        s.saved = Some(saved);
        s.access = Some((access.into(), until(v)));
        Ok(who)
    }

    /// Izin sementara untuk memanggil Drive, diperbarui sendiri bila habis.
    pub fn token(&self) -> Result<String> {
        let (saved, client) = {
            let s = self.state.lock().unwrap();
            if let Some((t, end)) = &s.access
                && Instant::now() < *end
            {
                return Ok(t.clone());
            }
            (s.saved.clone().context("Masuk dengan akun Google dulu")?, s.client.clone().context("Login Google belum disiapkan")?)
        };
        let (st, v) = self.form(&self.server.token, &[("client_id", &client.id), ("client_secret", &client.secret), ("refresh_token", &saved.refresh), ("grant_type", "refresh_token")])?;
        let mut s = self.state.lock().unwrap();
        // Pengguna bisa saja keluar atau berganti akun selama menunggu.
        ensure!(s.saved.as_ref().is_some_and(|n| n.refresh == saved.refresh), "Akun sudah berganti");
        if v["error"] == "invalid_grant" {
            s.saved = None;
            s.access = None;
            self.keep(&self.vault, None)?;
            bail!("Sesi Google sudah berakhir. Masuk lagi untuk memakai cloud.");
        }
        ensure!(st == 200, Account::refusal(st, &v));
        let t = v["access_token"].as_str().context("Jawaban Google tidak lengkap")?.to_string();
        s.access = Some((t.clone(), until(&v)));
        Ok(t)
    }
    /// Drive menolak izin sementara ini; minta yang baru pada panggilan berikutnya.
    pub(crate) fn stale(&self, token: &str) {
        let mut s = self.state.lock().unwrap();
        if s.access.as_ref().is_some_and(|a| a.0 == token) {
            s.access = None;
        }
    }
    /// Hapus semua yang disimpan CutKu tentang akun ini.
    pub fn forget(&self) -> Result<()> {
        self.logout()?;
        self.set_client(None)
    }
}
impl Default for Account {
    fn default() -> Self {
        Account::new()
    }
}

/// Dianggap habis semenit lebih awal supaya tidak kedaluwarsa di tengah jalan.
fn until(v: &Value) -> Instant {
    Instant::now() + Duration::from_secs(v["expires_in"].as_u64().unwrap_or(3600).min(86_400).saturating_sub(60))
}

/// Layani satu kunjungan browser. `None` berarti bukan jawaban login ini.
fn answer(mut s: TcpStream, state: &str) -> Option<Result<String, String>> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
    let (mut b, mut k) = (vec![], [0u8; 2048]);
    while !b.windows(4).any(|w| w == b"\r\n\r\n") && b.len() < 32 << 10 {
        match s.read(&mut k) {
            Ok(n) if n > 0 => b.extend(&k[..n]),
            _ => break,
        }
    }
    let head = String::from_utf8_lossy(&b);
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let target = if first.next() == Some("GET") { first.next().unwrap_or("") } else { "" };
    // Halaman lain di komputer ini tidak bisa menyisipkan akunnya sendiri: tandanya harus cocok.
    let r = if query(target, "state").as_deref() == Some(state) { query(target, "code").map(Ok).or_else(|| query(target, "error").map(Err)) } else { None };
    let (status, title, text) = match &r {
        Some(Ok(_)) => ("200 OK", "Tinggal selangkah lagi", "Kembali ke CutKu. Halaman ini boleh ditutup."),
        Some(Err(_)) => ("200 OK", "Login dibatalkan", "Kembali ke CutKu untuk mencoba lagi."),
        None => ("404 Not Found", "Halaman tidak ada", ""),
    };
    let page = format!("<!doctype html><html lang=id><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>CutKu</title><body style=\"font:16px system-ui;background:#0b0c0e;color:#edeef0;display:grid;place-content:center;min-height:90vh;text-align:center\"><h1 style=\"font-size:24px\">{title}</h1><p>{text}</p>");
    let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}", page.len());
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pengenal_dan_sandi() {
        // Contoh resmi PKCE dari RFC 7636.
        assert_eq!(base64url(&Sha256::digest("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!((base64url(b"a").as_str(), base64url(b"ab").as_str(), base64url(b"").as_str()), ("YQ", "YWI", ""));
        assert_ne!(random().unwrap(), random().unwrap());
        assert_eq!(unescape(&escape("a b/é%&=+")), "a b/é%&=+");
        assert_eq!((unescape("%4"), unescape("%zz%é"), unescape("a+b")), ("%4".into(), "%zz%é".into(), "a b".into()));
        assert_eq!(query("/?state=x&code=4%2F0A", "code").as_deref(), Some("4/0A"));
        let c = Client { id: "1-a.apps.googleusercontent.com".into(), secret: "s".into() };
        assert_eq!(Client::from_json(r#"{"installed":{"client_id":"1-a.apps.googleusercontent.com","client_secret":"s"}}"#).unwrap(), c);
        assert!(Client::from_json(r#"{"web":{"client_id":"1-a.apps.googleusercontent.com","client_secret":"s"}}"#).unwrap_err().to_string().contains("situs web"));
        assert!(Client::from_json("x").is_err() && Client::from_json(r#"{"installed":{"client_id":"jahat.x.id","client_secret":"s"}}"#).is_err());
        let list = "# windows_id=lama\nwindows_id = 1-a.apps.googleusercontent.com\nwindows_rahasia=s\nhp_id=\nhp_rahasia=\n";
        assert_eq!((Client::from_list(list, "windows"), Client::from_list(list, "hp")), (Some(c), None));
    }
}
