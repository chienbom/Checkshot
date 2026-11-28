//! Robustness tests: the parser must never panic, whatever the input.
//!
//! The sample-based test runs only when `CHECKSHOT_SAMPLES` points to a folder
//! of real RAW/JPEG files:
//!   CHECKSHOT_SAMPLES=/path/to/raws cargo test --release -- --ignored

use checkshot::analyze_bytes;

/// Tiny deterministic PRNG (xorshift) so the test needs no extra crates.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn random_garbage_never_panics() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let headers: [&[u8]; 6] = [
        b"II*\0\x08\0\0\0",
        b"MM\0*\0\0\0\x08",
        b"\xff\xd8\xff\xe1\0\x40Exif\0\0II*\0\x08\0\0\0",
        b"FUJIFILMCCD-RAW 0201",
        b"\0\0\0\x18ftypcrx \0\0\0\x01",
        b"IIRO\x08\0\0\0",
    ];
    for h in headers {
        for len in [16usize, 64, 300, 4096] {
            for _ in 0..50 {
                let mut buf: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
                let n = h.len().min(buf.len());
                buf[..n].copy_from_slice(&h[..n]);
                let _ = analyze_bytes("fuzz.bin", &buf);
            }
        }
    }
}

#[test]
#[ignore]
fn truncated_and_corrupted_samples_never_panic() {
    let Ok(dir) = std::env::var("CHECKSHOT_SAMPLES") else {
        eprintln!("CHECKSHOT_SAMPLES not set; skipping");
        return;
    };
    let mut rng = Rng(42);
    for entry in std::fs::read_dir(dir).expect("read samples dir").flatten() {
        let path = entry.path();
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        // Only the first few MB contain metadata; keep the test fast.
        let head = &data[..data.len().min(4 << 20)];
        for _ in 0..30 {
            let cut = (rng.next() as usize) % head.len().max(1);
            let _ = analyze_bytes(&name, &head[..cut]);
        }
        for _ in 0..30 {
            let mut m = head.to_vec();
            for _ in 0..20 {
                let i = (rng.next() as usize) % m.len().max(1);
                m[i] = rng.next() as u8;
            }
            let _ = analyze_bytes(&name, &m);
        }
    }
}
