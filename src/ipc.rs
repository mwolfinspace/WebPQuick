use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

const IPC_ADDR: &str = "127.0.0.1:49321";
const IDLE_WINDOW: Duration = Duration::from_millis(180);
const MAX_WAIT: Duration = Duration::from_millis(1500);

/// Merges multiple simultaneous Windows Explorer right-click invocations into one batch.
/// - Primary instance binds localhost IPC, waits until 180ms of quiet (max 1.5s), then returns all paths.
/// - Secondary instances forward their paths to the primary instance and return None to exit immediately.
pub fn collect_or_forward(initial_files: Vec<PathBuf>) -> Option<Vec<PathBuf>> {
    match TcpListener::bind(IPC_ADDR) {
        Ok(listener) => {
            let _ = listener.set_nonblocking(true);
            let mut batch: Vec<PathBuf> = Vec::new();
            let mut seen: HashSet<PathBuf> = HashSet::new();

            for p in initial_files {
                if seen.insert(p.clone()) {
                    batch.push(p);
                }
            }

            let start = Instant::now();
            let mut last_received = Instant::now();

            while start.elapsed() < MAX_WAIT && last_received.elapsed() < IDLE_WINDOW {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        let reader = BufReader::new(stream);
                        for line in reader.lines().map_while(Result::ok) {
                            let trimmed = line.trim();
                            if !trimmed.is_empty() {
                                let p = PathBuf::from(trimmed);
                                if seen.insert(p.clone()) {
                                    batch.push(p);
                                    last_received = Instant::now();
                                }
                            }
                        }
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(10));
                    }
                }
            }

            // Listener drops here, freeing the port for future batches while GUI stays open
            Some(batch)
        }
        Err(_) => {
            // Primary instance already owns the port; retry briefly in case it's still setting up
            for _ in 0..3 {
                if let Ok(mut stream) = TcpStream::connect(IPC_ADDR) {
                    for path in &initial_files {
                        let _ = writeln!(stream, "{}", path.to_string_lossy());
                    }
                    let _ = stream.flush();
                    return None;
                }
                thread::sleep(Duration::from_millis(30));
            }
            // Fallback: if primary disappeared before we connected, process locally
            Some(initial_files)
        }
    }
}
