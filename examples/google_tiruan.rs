//! Tiruan Google di 127.0.0.1:8719, untuk mencoba login dan cloud dari emulator. Hanya untuk pengembangan.
#[path = "../tests/common/google.rs"]
mod google;
fn main() {
    let g = google::Google::at("127.0.0.1:8719");
    g.lock().waits = 6;
    println!("{}", g.url);
    // Berhenti sendiri setelah 20 menit.
    std::thread::sleep(std::time::Duration::from_secs(1200));
}
