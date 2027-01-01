//! Everything Hera says herself.
pub const HELP: &str = "Satu topik = satu sesi Claude.\n\n/new my-app: sesi baru di ~/Projects/my-app\n/new: pilih foldernya\n/list: sesi yang ada\n/resume: lanjutkan sesi lama\n/stop: hentikan sesi di topik ini\n\nAtau buat topik sendiri, tulis pesan, lalu pilih foldernya.";
pub const COMMANDS: [(&str, &str); 5] = [
    ("new", "Sesi baru"),
    ("list", "Sesi yang ada"),
    ("resume", "Lanjutkan sesi lama"),
    ("stop", "Hentikan sesi di topik ini"),
    ("help", "Cara pakai"),
];
pub const AWAKE: &str = "Hera menyala.";
pub const PICK_FOLDER: &str = "Di folder mana?";
pub const BELOW: &str = "Pilih di pesan yang baru, di bawah.";
pub const PICK_SESSION: &str = "Sesi mana yang dilanjutkan?";
pub const NO_SESSIONS: &str = "Belum ada sesi lama.";
pub const MORE: &str = "Lainnya";
pub const OLD: &str = "Pilihan ini sudah lewat. Ulangi perintahnya.";
pub const STOPPED: &str = "Sesi dihentikan. Tulis lagi di sini untuk melanjutkannya.";
pub const NOTHING_TO_STOP: &str = "Tidak ada yang sedang berjalan di topik ini.";
pub const ELSEWHERE: &str = "Sesi ini masih terbuka di terminal laptop. Tutup dulu di sana, supaya percakapannya tidak bercabang.";
pub const TEXT_AND_PICTURES: &str = "Saya baru bisa menerima teks dan gambar.";
pub const WORKING: &str = "bekerja";
pub const IDLE: &str = "menunggu";
pub const ASLEEP: &str = "tidur";
pub const TERMINAL: &str = "di terminal";
pub const NONE: &str = "Tidak ada sesi.";
pub const ASKS: &str = "Claude minta izin";
pub const ALLOW: &str = "Izinkan";
pub const DENY: &str = "Tolak";
pub const ALLOWED: &str = "Diizinkan";
pub const DENIED: &str = "Ditolak";
pub const LATE: &str = "Tidak dijawab, jadi ditolak";
pub const OUTSIDE: &str = "Folder sesi ini sudah tidak ada di Projects.";
pub const GONE: &str = "Tidak berlaku lagi";
pub const SEVERAL: &str = "Boleh lebih dari satu: tulis jawabannya, pisahkan dengan koma.";
pub const OWN: &str = "Pilih, atau tulis jawaban sendiri.";

pub fn no_folder(name: &str) -> String {
    format!("Tidak ada folder \"{name}\" di Projects.")
}
pub fn opened(folder: &str) -> String {
    format!("Sesi baru di {folder}. Tulis permintaannya.")
}
pub fn continued(name: &str) -> String {
    format!("Melanjutkan: {name}")
}
pub fn open_topic(link: &str) -> String {
    format!("Topiknya sudah dibuat: {link}")
}
pub fn full(most: usize) -> String {
    format!("Sudah ada {most} sesi yang bekerja. Hentikan salah satu dulu dengan /stop.")
}
pub fn failed(why: &str) -> String {
    format!("Ada yang gagal: {why}")
}
pub fn answered(answer: &str) -> String {
    format!("Jawaban: {answer}")
}
