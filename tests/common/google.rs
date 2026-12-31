//! Tiruan Google untuk tes: login, kode perangkat, dan folder CutKu di Drive. Tidak menyentuh internet.
#![allow(dead_code)]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

pub const ID: &str = "uji.apps.googleusercontent.com";
pub const SECRET: &str = "uji";
const DRIVE: &str = "https://www.googleapis.com/auth/drive.appdata";

#[derive(Clone, Default)]
pub struct Berkas {
    pub name: String,
    pub about: String,
    pub data: Vec<u8>,
    pub modified: String,
}
#[derive(Default)]
pub struct Isi {
    pub files: BTreeMap<String, Berkas>,
    sessions: HashMap<String, (Option<String>, Value, usize, Vec<u8>)>,
    n: u32,
    /// code_challenge dan redirect_uri login browser terakhir.
    login: Option<(String, String)>,
    /// Izin yang masih berlaku, dari semua perangkat.
    pub access: Vec<String>,
    pub refresh: Vec<String>,
    pub requests: Vec<String>,
    /// Kode perangkat dijawab "tunggu" sebanyak ini.
    pub waits: u32,
    pub deny: bool,
    pub no_drive: bool,
    pub full: bool,
    /// Unggahan berikutnya gagal 503 setelah menerima sebagian.
    pub drop_put: u32,
    /// Unduhan media berikutnya putus di tengah.
    pub drop_get: u32,
    /// Berhenti sebentar tiap potongan, supaya bisa dibatalkan.
    pub slow: bool,
    pub uploaded: u64,
}
#[derive(Clone)]
pub struct Google {
    pub url: String,
    pub isi: Arc<Mutex<Isi>>,
}
fn b64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let bits: String = b.iter().map(|v| format!("{v:08b}")).collect();
    bits.as_bytes().chunks(6).map(|c| A[usize::from_str_radix(&format!("{:0<6}", std::str::from_utf8(c).unwrap()), 2).unwrap()] as char).collect()
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|v| format!("{v:02x}")).collect()
}
fn plain(s: &str) -> String {
    let (b, mut o, mut i) = (s.replace('+', " ").into_bytes(), vec![], 0);
    while i < b.len() {
        if b[i] == b'%' {
            o.push(u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap(), 16).unwrap());
            i += 3;
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(o).unwrap()
}
fn form(s: &str) -> HashMap<String, String> {
    s.split('&').filter_map(|p| p.split_once('=')).map(|(a, b)| (plain(a), plain(b))).collect()
}

impl Google {
    pub fn start() -> Google {
        Google::at("127.0.0.1:0")
    }
    pub fn at(address: &str) -> Google {
        let l = TcpListener::bind(address).unwrap();
        let g = Google { url: format!("http://127.0.0.1:{}", l.local_addr().unwrap().port()), isi: Default::default() };
        let me = g.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let g = me.clone();
                std::thread::spawn(move || g.serve(s));
            }
        });
        g
    }
    pub fn lock(&self) -> std::sync::MutexGuard<'_, Isi> {
        self.isi.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn count(&self, part: &str) -> usize {
        self.lock().requests.iter().filter(|r| r.contains(part)).count()
    }
    pub fn names(&self, prefix: &str) -> Vec<String> {
        self.lock().files.values().filter(|f| f.name.starts_with(prefix)).map(|f| f.name.clone()).collect()
    }
    /// Pengguna di browser: buka halaman, setujui, dan ikuti pengalihannya ke CutKu.
    pub fn browser(url: &str) {
        let (host, path) = url.trim_start_matches("http://").split_once('/').unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        write!(s, "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
        let mut t = String::new();
        s.read_to_string(&mut t).unwrap();
        if let Some(l) = t.lines().find_map(|l| l.strip_prefix("Location: ")) {
            Google::browser(l);
        } else {
            assert!(t.contains("Kembali ke CutKu"), "{t}");
        }
    }

    fn serve(&self, s: TcpStream) {
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut first = String::new();
        if r.read_line(&mut first).unwrap_or(0) == 0 {
            return;
        }
        let mut head = HashMap::new();
        loop {
            let mut l = String::new();
            if r.read_line(&mut l).unwrap_or(0) == 0 || l.trim().is_empty() {
                break;
            }
            let (a, b) = l.trim().split_once(':').unwrap();
            head.insert(a.to_lowercase(), b.trim().to_string());
        }
        let mut w = first.split(' ');
        let (method, target) = (w.next().unwrap().to_string(), w.next().unwrap().to_string());
        let (path, q) = target.split_once('?').unwrap_or((&target, ""));
        let q = form(q);
        self.lock().requests.push(format!("{method} {target}"));
        let len: usize = head.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
        if method == "PUT" {
            return self.put(s, r, path, &head, len);
        }
        let mut body = vec![0; len];
        if r.read_exact(&mut body).is_err() {
            return;
        }
        let (st, extra, out) = self.answer(&method, path, &q, &head, &body);
        send(s, st, &extra, &out);
    }
    fn answer(&self, method: &str, path: &str, q: &HashMap<String, String>, head: &HashMap<String, String>, body: &[u8]) -> (u16, String, Vec<u8>) {
        let get = |k: &str| q.get(k).cloned().unwrap_or_default();
        let j = |st: u16, v: Value| (st, String::new(), v.to_string().into_bytes());
        let mut g = self.lock();
        match path {
            "/auth" => {
                assert_eq!((get("client_id").as_str(), get("response_type").as_str(), get("code_challenge_method").as_str()), (ID, "code", "S256"));
                assert_eq!(get("scope"), format!("openid email profile {DRIVE}"));
                let (back, state) = (get("redirect_uri"), get("state"));
                assert!(back.starts_with("http://127.0.0.1:") && state.len() >= 43, "{back}");
                g.login = Some((get("code_challenge"), back.clone()));
                let a = if g.deny { "error=access_denied".into() } else { "code=4%2FKODE".to_string() };
                (302, format!("Location: {back}/?state={state}&{a}\r\n"), vec![])
            }
            "/device/code" => {
                let f = form(std::str::from_utf8(body).unwrap());
                assert_eq!((f["client_id"].as_str(), f["scope"].contains(DRIVE)), (ID, true));
                j(200, json!({"device_code": "ALAT", "user_code": "GQVQ-JKEC", "verification_url": "https://www.google.com/device", "expires_in": 1800, "interval": 0.1}))
            }
            "/token" => {
                let f = form(std::str::from_utf8(body).unwrap());
                if f["client_id"] != ID || f["client_secret"] != SECRET {
                    return j(401, json!({"error": "invalid_client"}));
                }
                let scope = if g.no_drive { "openid email".to_string() } else { format!("openid email profile {DRIVE}") };
                let give = |g: &mut Isi, refresh: bool| {
                    g.n += 1;
                    let access = format!("izin-{}", g.n);
                    g.access.push(access.clone());
                    let mut v = json!({"access_token": access, "expires_in": 3600, "scope": scope, "token_type": "Bearer"});
                    if refresh {
                        let refresh = format!("segar-{}", g.n);
                        v["refresh_token"] = json!(refresh);
                        g.refresh.push(refresh);
                    }
                    j(200, v)
                };
                match f["grant_type"].as_str() {
                    "authorization_code" => {
                        let (c, back) = g.login.take().expect("kode dipakai dua kali");
                        assert_eq!((f["code"].as_str(), b64(&Sha256::digest(&f["code_verifier"])), &f["redirect_uri"]), ("4/KODE", c, &back));
                        give(&mut g, true)
                    }
                    "refresh_token" if g.refresh.contains(&f["refresh_token"]) => give(&mut g, false),
                    "refresh_token" => j(400, json!({"error": "invalid_grant"})),
                    _ if g.deny => j(403, json!({"error": "access_denied"})),
                    _ if g.waits > 0 => {
                        g.waits -= 1;
                        j(428, json!({"error": "authorization_pending"}))
                    }
                    _ => {
                        assert_eq!(f["device_code"], "ALAT");
                        give(&mut g, true)
                    }
                }
            }
            _ if !head.get("authorization").and_then(|v| v.strip_prefix("Bearer ")).is_some_and(|t| g.access.iter().any(|a| a == t)) => j(401, json!({"error": {"errors": [{"reason": "authError"}]}})),
            "/userinfo" => j(200, json!({"sub": "1", "name": "Pengguna Uji", "email": "uji@contoh.id"})),
            "/drive/v3/about" => j(200, json!({"storageQuota": {"usage": "2500000000", "limit": "15000000000"}})),
            "/drive/v3/files" => {
                assert_eq!(get("spaces"), "appDataFolder");
                // Halaman kecil supaya sambungannya ikut diuji.
                let from: usize = get("pageToken").parse().unwrap_or(0);
                let v: Vec<Value> = g.files.iter().skip(from).take(2).map(|(id, f)| show(id, f)).collect();
                let mut o = json!({ "files": v });
                if from + 2 < g.files.len() {
                    o["nextPageToken"] = json!((from + 2).to_string());
                }
                j(200, o)
            }
            _ if path.starts_with("/upload/drive/v3/files") => {
                if g.full {
                    return j(403, json!({"error": {"errors": [{"reason": "storageQuotaExceeded"}], "message": "penuh"}}));
                }
                let id = path.strip_prefix("/upload/drive/v3/files/").map(str::to_string);
                assert_eq!((method, get("uploadType").as_str()), (if id.is_some() { "PATCH" } else { "POST" }, "resumable"));
                let meta: Value = serde_json::from_slice(body).unwrap();
                assert!(id.is_some() || meta["parents"] == json!(["appDataFolder"]));
                g.n += 1;
                let key = format!("/sesi/{}", g.n);
                g.sessions.insert(key.clone(), (id, meta, head["x-upload-content-length"].parse().unwrap(), vec![]));
                (200, format!("Location: {}{key}\r\n", self.url), vec![])
            }
            _ => {
                let id = path.strip_prefix("/drive/v3/files/").unwrap_or("").to_string();
                let Some(f) = g.files.get(&id).cloned() else { return j(404, json!({"error": {"errors": [{"reason": "notFound"}]}})) };
                if method == "DELETE" {
                    g.files.remove(&id);
                    return (204, String::new(), vec![]);
                }
                assert_eq!(get("alt"), "media");
                let from: usize = head.get("range").map_or(0, |r| r.trim_start_matches("bytes=").trim_end_matches('-').parse().unwrap());
                let mut part = f.data[from..].to_vec();
                let mut extra = format!("Content-Length: {}\r\n", part.len());
                if g.drop_get > 0 && f.name.starts_with("media-") {
                    g.drop_get -= 1;
                    part.truncate(part.len() / 2);
                } else {
                    extra.clear();
                }
                (if head.contains_key("range") { 206 } else { 200 }, extra, part)
            }
        }
    }
    fn put(&self, s: TcpStream, mut r: BufReader<TcpStream>, path: &str, head: &HashMap<String, String>, len: usize) {
        let range = head["content-range"].trim_start_matches("bytes ").to_string();
        let (slow, fail) = {
            let mut g = self.lock();
            let f = g.drop_put > 0 && !range.starts_with('*');
            g.drop_put -= f as u32;
            (g.slow, f)
        };
        let want = if fail { len * 2 / 3 } else { len };
        let mut b = vec![0; want];
        for c in b.chunks_mut(1 << 20) {
            if r.read_exact(c).is_err() {
                return;
            }
            if slow {
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
        }
        let mut g = self.lock();
        let Some((id, meta, size, mut data)) = g.sessions.remove(path) else { return send(s, 404, "", b"") };
        assert!(range.ends_with(&format!("/{size}")), "{range}");
        if !range.starts_with('*') {
            let from: usize = range.split('-').next().unwrap().parse().unwrap();
            assert_eq!(from, data.len(), "potongan harus menyambung");
            assert!(fail || from + len == size || len % (256 << 10) == 0);
            // Seperti Drive: hanya kelipatan 256 KB yang disimpan bila putus.
            let keep = if fail { b.len() / (256 << 10) * (256 << 10) } else { b.len() };
            data.extend(&b[..keep]);
            g.uploaded += keep as u64;
        }
        if data.len() == size && !fail {
            g.n += 1;
            let (id, old) = (id.clone().unwrap_or(format!("berkas-{}", g.n)), id.and_then(|i| g.files.get(&i).cloned()).unwrap_or_default());
            let f = Berkas { name: meta["name"].as_str().map_or(old.name, Into::into), about: meta["description"].as_str().unwrap_or("").into(), data, modified: format!("2026-12-27T00:{:02}:{:02}.000Z", g.n / 60 % 60, g.n % 60) };
            let v = show(&id, &f);
            g.files.insert(id, f);
            return send(s, 200, "", v.to_string().as_bytes());
        }
        let extra = if data.is_empty() { String::new() } else { format!("Range: bytes=0-{}\r\n", data.len() - 1) };
        g.sessions.insert(path.into(), (id, meta, size, data));
        drop(g);
        // Sisa kiriman dibaca dulu supaya jawabannya sampai.
        let _ = std::io::copy(&mut (&mut r).take((len - want) as u64), &mut std::io::sink());
        send(s, if fail { 503 } else { 308 }, &extra, b"");
    }
}
fn show(id: &str, f: &Berkas) -> Value {
    json!({"id": id, "name": f.name, "size": f.data.len().to_string(), "sha256Checksum": hex(&Sha256::digest(&f.data)), "modifiedTime": f.modified, "description": f.about})
}
fn send(mut s: TcpStream, st: u16, extra: &str, body: &[u8]) {
    let len = if extra.contains("Content-Length") { String::new() } else { format!("Content-Length: {}\r\n", body.len()) };
    let _ = write!(s, "HTTP/1.1 {st} X\r\n{extra}{len}Connection: close\r\n\r\n");
    let _ = s.write_all(body);
}
