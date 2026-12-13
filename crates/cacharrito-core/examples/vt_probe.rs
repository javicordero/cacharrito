//! Durable VT parsing probe for `cacharrito-core` (std only, no dev-dependencies).
//!
//! Measures `Emulator::advance` throughput on representative synthetic streams and the
//! `Emulator::view()` + cursor path, reporting median and nearest-rank p95 over N runs after
//! W warmups. The allocation counters use `std::alloc::GlobalAlloc`, so `allocs`/`bytes` are
//! exact per run; their atomic overhead is included in every timing equally.
//!
//! Figures are only comparable between runs on the same host, build profile and arguments.
//! Always use `--release`:
//!
//! ```text
//! cargo run -p cacharrito-core --release --example vt_probe
//! cargo run -p cacharrito-core --release --example vt_probe -- --runs 30 --warmups 5
//! cargo run -p cacharrito-core --release --example vt_probe -- --size 80x24 --mib 2 --only parse
//! ```

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cacharrito_core::vt::{ScrollbackConfig, VtEmulator};
use cacharrito_core::{Emulator, ParseBudget, TermSize};

// ---------------------------------------------------------------------------
// Allocation counters
// ---------------------------------------------------------------------------

struct CountingAllocator;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(new_size, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn reset_counters() {
    ALLOCS.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
}

fn counters() -> (usize, usize) {
    (
        ALLOCS.swap(0, Ordering::Relaxed),
        BYTES.swap(0, Ordering::Relaxed),
    )
}

// ---------------------------------------------------------------------------
// Options
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Only {
    All,
    Parse,
    View,
}

#[derive(Clone, Copy)]
struct Options {
    runs: usize,
    warmups: usize,
    size: TermSize,
    mib: usize,
    only: Only,
}

fn usage() -> ! {
    eprintln!(
        "usage: vt_probe [--runs N] [--warmups W] [--size COLSxROWS] [--mib M] \
         [--only all|parse|view]"
    );
    std::process::exit(2);
}

fn parse_options() -> Options {
    let mut options = Options {
        runs: 20,
        warmups: 3,
        size: TermSize::new(200, 50),
        mib: 4,
        only: Only::All,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| usage());
        match arg.as_str() {
            "--runs" => options.runs = value().parse().unwrap_or_else(|_| usage()),
            "--warmups" => options.warmups = value().parse().unwrap_or_else(|_| usage()),
            "--size" => {
                let raw = value();
                let (cols, rows) = raw.split_once('x').unwrap_or_else(|| usage());
                options.size = TermSize::new(
                    cols.parse().unwrap_or_else(|_| usage()),
                    rows.parse().unwrap_or_else(|_| usage()),
                );
            }
            "--mib" => options.mib = value().parse().unwrap_or_else(|_| usage()),
            "--only" => {
                options.only = match value().as_str() {
                    "all" => Only::All,
                    "parse" => Only::Parse,
                    "view" => Only::View,
                    _ => usage(),
                }
            }
            "-h" | "--help" => usage(),
            _ => usage(),
        }
    }
    if options.runs == 0 || options.mib == 0 {
        usage();
    }
    options
}

// ---------------------------------------------------------------------------
// Statistics
// ---------------------------------------------------------------------------

fn median(xs: &[f64]) -> f64 {
    let mut sorted = xs.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    }
}

/// Nearest-rank 95th percentile: the `ceil(0.95 * n)`-th smallest sample.
fn p95(xs: &[f64]) -> f64 {
    let mut sorted = xs.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((sorted.len() as f64) * 0.95).ceil() as usize;
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

// ---------------------------------------------------------------------------
// Synthetic streams
// ---------------------------------------------------------------------------

const STREAMS: [&str; 5] = ["text", "sgr", "scroll", "osc", "mixed"];

fn build_stream(name: &str, target: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(target + 64);
    match name {
        "text" => {
            while out.len() < target {
                out.extend_from_slice(
                    b"The quick brown fox jumps over the lazy dog. \
                      Cacharrito parses terminal output without a display. ",
                );
                out.extend_from_slice(b"\r\n");
            }
        }
        "sgr" => {
            const COLORS: [&[u8]; 6] = [b"31", b"32", b"33", b"34", b"35", b"36"];
            let mut i = 0;
            while out.len() < target {
                out.extend_from_slice(b"\x1b[");
                out.extend_from_slice(COLORS[i % COLORS.len()]);
                out.extend_from_slice(b"mcolored output \x1b[0m normal text\r\n");
                i += 1;
            }
        }
        "scroll" => {
            while out.len() < target {
                out.extend_from_slice(b"line with scrolling text\r\n");
            }
        }
        "osc" => {
            // Same sequence as the wave-2 baseline, so this row stays comparable with the
            // documented OSC allocation figures.
            while out.len() < target {
                out.extend_from_slice(b"\x1b]0;title\x07");
            }
        }
        "mixed" => {
            while out.len() < target {
                out.extend_from_slice(
                    b"\x1b]0;shell\x07\x1b[32muser@host\x1b[0m:\x1b[34m~/src/cacharrito\x1b[0m$ \
                      cat file.rs\r\nfn main() {\r\n    println!(\"hello\");\r\n}\r\n",
                );
            }
        }
        _ => unreachable!("unknown stream {name}"),
    }
    out
}

// ---------------------------------------------------------------------------
// Measurements
// ---------------------------------------------------------------------------

fn budget() -> ParseBudget {
    ParseBudget {
        max_bytes: 256 * 1024,
        max_time: Duration::from_secs(10),
    }
}

fn advance_all(emulator: &mut VtEmulator, bytes: &[u8]) -> usize {
    let mut offset = 0;
    while offset < bytes.len() {
        let outcome = emulator.advance(&bytes[offset..], budget());
        if outcome.consumed == 0 {
            break;
        }
        offset += outcome.consumed;
    }
    offset
}

fn measure_parse(name: &str, data: &[u8], options: &Options) {
    for _ in 0..options.warmups {
        let mut emulator = VtEmulator::new(options.size, ScrollbackConfig::default());
        std::hint::black_box(advance_all(&mut emulator, data));
    }

    let mut mb_per_s = Vec::with_capacity(options.runs);
    let mut allocs = Vec::with_capacity(options.runs);
    let mut bytes = Vec::with_capacity(options.runs);
    let mut complete = true;
    for _ in 0..options.runs {
        let mut emulator = VtEmulator::new(options.size, ScrollbackConfig::default());
        reset_counters();
        let start = Instant::now();
        let consumed = advance_all(&mut emulator, data);
        let secs = start.elapsed().as_secs_f64();
        let (run_allocs, run_bytes) = counters();
        complete &= consumed == data.len();
        mb_per_s.push(data.len() as f64 / secs / 1e6);
        allocs.push(run_allocs as f64);
        bytes.push(run_bytes as f64);
    }

    let ms_per_mb: Vec<f64> = mb_per_s.iter().map(|mb| 1000.0 / mb).collect();
    println!(
        "{name:<8} {:>9.1} {:>9.1} {:>10.3} {:>10.3} {:>11} {:>12}",
        median(&mb_per_s),
        p95(&mb_per_s),
        median(&ms_per_mb),
        p95(&ms_per_mb),
        median(&allocs) as u64,
        median(&bytes) as u64,
    );
    if !complete {
        println!("  warning: {name} stream was not fully consumed");
    }
}

const VIEW_SIZES: [(u16, u16); 3] = [(80, 24), (200, 50), (300, 80)];
const VIEW_OPS: usize = 100;

fn view_ops(emulator: &mut VtEmulator, ops: usize, twice: bool) -> usize {
    let mut sink = 0;
    for _ in 0..ops {
        let _ = emulator.advance(b"x", budget());
        let _ = emulator.take_damage();
        let view = emulator.view();
        sink += view.cells.len() + view.cursor.row + view.cursor.col;
        sink += usize::from(view.cursor.visible);
        if twice {
            let view = emulator.view();
            sink += view.cells.len() + view.cursor.row + view.cursor.col;
        }
    }
    sink
}

fn measure_view(size: TermSize, options: &Options) {
    let mut emulator = VtEmulator::new(size, ScrollbackConfig::default());
    for row in 1..=size.rows {
        let fill = "x".repeat(usize::from(size.cols));
        let line = format!("\x1b[{row};1H{fill}");
        let _ = emulator.advance(line.as_bytes(), budget());
    }
    let _ = emulator.take_damage();

    let cols = size.cols;
    let rows = size.rows;
    for twice in [false, true] {
        for _ in 0..options.warmups {
            std::hint::black_box(view_ops(&mut emulator, VIEW_OPS, twice));
        }
        let mut us_per_op = Vec::with_capacity(options.runs);
        let mut allocs_per_op = Vec::with_capacity(options.runs);
        let mut bytes_per_op = Vec::with_capacity(options.runs);
        for _ in 0..options.runs {
            reset_counters();
            let start = Instant::now();
            let sink = view_ops(&mut emulator, VIEW_OPS, twice);
            let secs = start.elapsed().as_secs_f64();
            let (allocs, bytes) = counters();
            std::hint::black_box(sink);
            us_per_op.push(secs * 1e6 / VIEW_OPS as f64);
            allocs_per_op.push(allocs as f64 / VIEW_OPS as f64);
            bytes_per_op.push(bytes as f64 / VIEW_OPS as f64);
        }
        let calls = if twice { 2 } else { 1 };
        println!(
            "{cols}x{rows:<5} view x{calls} {:>9.1} {:>9.1} {:>10.2} {:>11}",
            median(&us_per_op),
            p95(&us_per_op),
            median(&allocs_per_op),
            median(&bytes_per_op) as u64,
        );
    }
}

fn main() {
    let options = parse_options();
    let bytes_per_stream = options.mib * 1024 * 1024;
    let cols = options.size.cols;
    let rows = options.size.rows;

    println!(
        "vt_probe · cacharrito-core · {} {} · MB = 1e6 bytes",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    println!(
        "grid {cols}x{rows} · {} MiB/stream · {} runs + {} warmups · median / nearest-rank p95{}",
        options.mib,
        options.runs,
        options.warmups,
        if cfg!(debug_assertions) {
            " · DEBUG BUILD: not comparable with release"
        } else {
            ""
        }
    );

    if options.only != Only::View {
        println!();
        println!(
            "parse (advance)        MB/s med  MB/s p95   ms/MB med  ms/MB p95  allocs/run   bytes/run"
        );
        for name in STREAMS {
            let data = build_stream(name, bytes_per_stream);
            measure_parse(name, &data, &options);
        }
    }

    if options.only != Only::Parse {
        println!();
        println!("view() + cursor read   us/op med  us/op p95  allocs/op    bytes/op");
        for (cols, rows) in VIEW_SIZES {
            measure_view(TermSize::new(cols, rows), &options);
        }
    }
}
