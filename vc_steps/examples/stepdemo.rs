//! Three steps, the last one fails; the tests run it with and without a terminal. A step ends when a line comes on
//! stdin, so that the tests decide how long it takes.

use std::io::{BufRead as _, Error};

use vc_steps::Step;

fn wait_for_line() -> std::io::Result<()> {
    std::io::stdin().lock().read_line(&mut String::new())?;
    Ok(())
}

fn main() -> std::io::Result<()> {
    let step = Step::start("Reading the parts");
    wait_for_line()?;
    step.done("Read 3 parts");

    let step = Step::start_with_output("Building");
    println!("compiler output");
    step.done("Built");

    let _step = Step::start("Uploading");
    wait_for_line()?;
    Err(Error::other("no network"))
}
