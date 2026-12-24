//! Resident memory of an extent table (id to location) at N extents.
//! extent-table <chunked|vec> <entry bytes> <extents>
use std::fs;

fn status(field: &str) -> u64 {
    let s = fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with(field))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0)
        * 1024
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (layout, e, n) = (a[1].as_str(), a[2].parse::<usize>().unwrap(), a[3].parse::<usize>().unwrap());
    let before = status("VmRSS:");
    let fill = |i: usize, out: &mut [u8]| out.copy_from_slice(&(i as u128).to_le_bytes()[..e]);
    let (capacity_bytes, held): (usize, Box<dyn std::any::Any>) = match layout {
        // Fixed-size chunks: grows without copying, at most one chunk unused.
        "chunked" => {
            const CHUNK: usize = 65536;
            let mut chunks: Vec<Box<[u8]>> = Vec::new();
            for i in 0..n {
                if i % CHUNK == 0 {
                    chunks.push(vec![0u8; CHUNK * e].into_boxed_slice());
                }
                let off = (i % CHUNK) * e;
                fill(i, &mut chunks[i / CHUNK][off..off + e]);
            }
            (chunks.len() * CHUNK * e, Box::new(chunks))
        }
        // One vector that doubles: copies on growth, up to half unused.
        "vec" => {
            let mut v: Vec<u8> = Vec::new();
            let mut buf = vec![0u8; e];
            for i in 0..n {
                fill(i, &mut buf);
                v.extend_from_slice(&buf);
            }
            (v.capacity(), Box::new(v))
        }
        other => panic!("unknown layout {other}"),
    };
    let after = status("VmRSS:");
    let peak = status("VmHWM:");
    println!(
        "{{\"layout\":\"{layout}\",\"entry_bytes\":{e},\"extents\":{n},\"rss_bytes\":{},\"bytes_per_extent\":{:.3},\"capacity_bytes\":{capacity_bytes},\"peak_rss_bytes\":{peak},\"baseline_rss_bytes\":{before}}}",
        after - before,
        (after - before) as f64 / n as f64
    );
    std::hint::black_box(&held);
}
