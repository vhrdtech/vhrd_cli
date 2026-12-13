//! The tests of vc_complete, driving the example CLI `vcdemo`: what the binary answers each shell (`protocol`),
//! TAB in the real shells (`shells`), and the choices in its usage errors (`usage`).
#[expect(dead_code, reason = "the tests use only its command tree")]
#[path = "../../examples/vcdemo.rs"]
mod vcdemo;

mod protocol;
mod shells;
mod usage;

use vc_test::{Scratch, example};

/// A scratch directory with `vcdemo` in its `bin/`.
fn scratch(name: &str) -> Scratch {
    Scratch::new(name).with_bin("vcdemo", &example("vcdemo"))
}
