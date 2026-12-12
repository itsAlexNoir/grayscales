//! Times the analysis steps at the iPad Air 3 screen size.
//! cargo run --release -p gs-analysis --example timing

use gs_analysis::*;
use std::time::Instant;

fn time<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    println!(
        "{name:10} {:6.1} ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
    out
}

fn main() {
    let (w, h) = (2224, 1668);
    let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
    let g = time("to_gray", || to_gray(&rgba, w, h, Measure::Lightness));
    let b = time("blur", || blur(&g, 12.0));
    let cuts = time("otsu 12", || otsu_cuts(&histogram(&b), 12));
    let groups = time("group", || group(&b, &cuts));
    time("outlines", || outlines(&groups, w));
}
