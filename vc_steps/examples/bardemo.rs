//! Two transfers side by side, moved by the lines on stdin, so that the tests decide what they see: `a 500000` and
//! `b 500000` say how far each is; `a done` ends one well; the end of stdin leaves the rest as failed.
//! `a run` moves it byte by byte to its end, while the terminal is redrawn.

use vc_steps::{Bars, Bytes};

fn main() {
    let bars = Bars::new();
    let mut a = Some(bars.start("Downloading a.tar.gz", Some(Bytes(2_000_000))));
    let mut b = Some(bars.start("Downloading b.zip", None));
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let (name, what) = line.split_once(' ').unwrap_or_default();
        let bar = if name == "a" { &mut a } else { &mut b };
        if what == "run" {
            for bytes in 0..=2_000_000 {
                if let Some(bar) = bar {
                    bar.at(Bytes(bytes));
                }
            }
        } else if let Ok(bytes) = what.parse() {
            if let Some(bar) = bar {
                bar.at(Bytes(bytes));
            }
        } else if let Some(bar) = bar.take() {
            bar.done(&format!("Downloaded {name}"));
        }
    }
}
