use std::process::Command;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Instant;

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

fn main() {
    let start = Instant::now();

    let (tx, rx) = mpsc::channel::<(usize, u64)>();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let mut handles = Vec::new();
    for id in 0..4 {
        let tx = tx.clone();
        let gate = Arc::clone(&gate);
        handles.push(thread::spawn(move || {
            let (lock, cv) = &*gate;
            let mut open = lock.lock().unwrap();
            while !*open {
                open = cv.wait(open).unwrap();
            }
            drop(open);
            let mut acc = 0u64;
            for i in 0..100_000u64 {
                acc = acc.wrapping_add(i * (id as u64 + 1));
            }
            tx.send((id, acc)).unwrap();
        }));
    }
    drop(tx);
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    let mut results: Vec<(usize, u64)> = rx.iter().collect();
    results.sort();
    for h in handles {
        h.join().unwrap();
    }
    println!("thread results: {:?}", results);

    let exe = std::env::current_exe().expect("current_exe");
    let bytes = std::fs::read(&exe).expect("read own exe");
    println!("own exe {} is {} bytes, fnv={:016x}", exe.display(), bytes.len(), checksum(&bytes));

    if std::env::args().any(|a| a == "--spawn") {
        let out = Command::new("cmd").args(["/c", "echo", "hi"]).output().expect("spawn cmd");
        println!("cmd said: {}", String::from_utf8_lossy(&out.stdout).trim());
    }

    println!("elapsed: {:?}", start.elapsed());
}

#[cfg(test)]
mod tests {
    #[test]
    fn checksum_is_stable() {
        assert_eq!(super::checksum(b"hi"), super::checksum(b"hi"));
        assert_ne!(super::checksum(b"hi"), super::checksum(b"ho"));
    }
}
