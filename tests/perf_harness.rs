//! Performance harness (not a claim of superiority).
//!
//! Measures RPS and latency for the local Yaro server under a fixed load.
//! Run with: `cargo test --test perf_harness -- --nocapture`
//!
//! Compare against Bun.js separately on identical hardware; do not treat
//! these numbers as a competitive claim without a paired Bun run.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use yaro::http::{Request, Response, Server};
use yaro::App;

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_for(addr: &str) {
    for _ in 0..100 {
        if TcpStream::connect(addr).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("server did not start");
}

fn one_get(addr: &str, path: &str) -> Duration {
    let start = Instant::now();
    let mut stream = TcpStream::connect(addr).unwrap();
    let req = format!(
        "GET {} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        path
    );
    stream.write_all(req.as_bytes()).unwrap();
    let mut buf = [0u8; 64];
    let _ = stream.read(&mut buf);
    start.elapsed()
}

#[test]
fn measure_home_rps_and_latency() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo");
    let app = App::load(&root).unwrap();
    let port = free_port();
    let addr = format!("127.0.0.1:{}", port);
    let app_c = Arc::clone(&app);
    let handler = Arc::new(move |req: Request| -> Response { app_c.handle(req) });
    let server = Arc::new(Server::new(addr.clone(), handler));
    let handle = server.spawn();
    wait_for(&addr);

    // Warmup
    for _ in 0..50 {
        let _ = one_get(&addr, "/");
    }

    let workers = 4usize;
    let per_worker = 200usize;
    let latencies = Arc::new(std::sync::Mutex::new(Vec::with_capacity(workers * per_worker)));
    let ok = Arc::new(AtomicU64::new(0));

    let wall = Instant::now();
    let mut joins = Vec::new();
    for _ in 0..workers {
        let addr = addr.clone();
        let latencies = Arc::clone(&latencies);
        let ok = Arc::clone(&ok);
        joins.push(thread::spawn(move || {
            let mut local = Vec::with_capacity(per_worker);
            for _ in 0..per_worker {
                let d = one_get(&addr, "/");
                local.push(d);
                ok.fetch_add(1, Ordering::Relaxed);
            }
            latencies.lock().unwrap().extend(local);
        }));
    }
    for j in joins {
        j.join().unwrap();
    }
    let elapsed = wall.elapsed();

    let mut samples = latencies.lock().unwrap();
    samples.sort();
    let n = samples.len();
    assert!(n > 0);
    let sum: Duration = samples.iter().copied().sum();
    let avg = sum / n as u32;
    let p95 = samples[((n as f64 * 0.95) as usize).min(n - 1)];
    let p99 = samples[((n as f64 * 0.99) as usize).min(n - 1)];
    let rps = n as f64 / elapsed.as_secs_f64();

    println!("--- Yaro perf harness (home page) ---");
    println!("requests:  {}", n);
    println!("wall:      {:.3}s", elapsed.as_secs_f64());
    println!("RPS:       {:.1}", rps);
    println!("avg:       {:.3}ms", avg.as_secs_f64() * 1000.0);
    println!("p95:       {:.3}ms", p95.as_secs_f64() * 1000.0);
    println!("p99:       {:.3}ms", p99.as_secs_f64() * 1000.0);
    println!("-------------------------------------");
    println!("Note: compare with Bun on the same machine before any claim.");

    // Sanity: should complete at a reasonable rate in debug builds
    assert!(rps > 10.0, "suspiciously low RPS: {}", rps);
    assert!(ok.load(Ordering::Relaxed) as usize == n);

    server.stop();
    let _ = handle.join();
}

#[test]
fn measure_static_file_latency() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo");
    let app = App::load(&root).unwrap();
    let port = free_port();
    let addr = format!("127.0.0.1:{}", port);
    let app_c = Arc::clone(&app);
    let handler = Arc::new(move |req: Request| -> Response { app_c.handle(req) });
    let server = Arc::new(Server::new(addr.clone(), handler));
    let handle = server.spawn();
    wait_for(&addr);

    let mut samples = Vec::new();
    for _ in 0..100 {
        samples.push(one_get(&addr, "/public/css/style.css"));
    }
    samples.sort();
    let avg: Duration = samples.iter().copied().sum::<Duration>() / samples.len() as u32;
    println!(
        "static css avg latency: {:.3}ms (n={})",
        avg.as_secs_f64() * 1000.0,
        samples.len()
    );
    assert!(avg < Duration::from_millis(500));

    server.stop();
    let _ = handle.join();
}

#[test]
fn measure_startup_time() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo");
    let start = Instant::now();
    let app = App::load(&root).unwrap();
    let load_t = start.elapsed();

    let port = free_port();
    let addr = format!("127.0.0.1:{}", port);
    let app_c = Arc::clone(&app);
    let handler = Arc::new(move |req: Request| -> Response { app_c.handle(req) });
    let server = Arc::new(Server::new(addr.clone(), handler));
    let t0 = Instant::now();
    let handle = server.spawn();
    wait_for(&addr);
    let ready_t = t0.elapsed();

    println!(
        "startup: config+app load {:.3}ms, listen-ready {:.3}ms",
        load_t.as_secs_f64() * 1000.0,
        ready_t.as_secs_f64() * 1000.0
    );
    assert!(load_t < Duration::from_secs(2));
    assert!(ready_t < Duration::from_secs(2));

    server.stop();
    let _ = handle.join();
}
