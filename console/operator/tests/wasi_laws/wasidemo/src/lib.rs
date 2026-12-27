//! The driver of the WASI laws: it answers the world's `driver.run`
//! and reaches WASI only through `std`, so the imports it carries are
//! the shapes `crate::wasi` must answer. The ctx's words choose what
//! the run does, one law one word.
//!
//! Build (stable Rust, the target the probe of 2026-12-16 used):
//!
//! ```text
//! rustup target add wasm32-wasip2
//! cargo build --release --target wasm32-wasip2
//! ```
//!
//! The result, `target/wasm32-wasip2/release/wasidemo.wasm`, is
//! committed beside this source as `../wasidemo.wasm`; the laws read
//! the bytes, never the source.
wit_bindgen::generate!({ path: "../../../../../api/wit", world: "plugin" });

use exports::tehas::plugin::driver::Guest;
use std::io::Read;
use tehas::plugin::types::Error;

struct Demo;

impl Guest for Demo {
    fn run(ctx: String) -> Result<String, Error> {
        let mode = if ctx.contains("flood") {
            // More than the run's total of output: the log must stop at
            // its cap and the run must still answer.
            for i in 0..200_000 {
                println!("flood {i}");
            }
            "flood"
        } else if ctx.contains("long") {
            // One line past the cap of one output field.
            println!("{}", "s".repeat(20 * 1024));
            "long"
        } else if ctx.contains("sleep") {
            // A timer: the clocks refuse it by name.
            std::thread::sleep(std::time::Duration::from_millis(10));
            "sleep"
        } else if ctx.contains("exit") {
            // The exit the run ends by, not one the driver answers.
            std::process::exit(2);
        } else if ctx.contains("read") {
            // The stdin of a run is at its end: the read answers none.
            let mut text = String::new();
            let read = std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|e| Error::Missing(e.to_string()))?;
            tehas::plugin::log::log(&format!("stdin read {read} bytes of {text:?}"));
            "read"
        } else {
            println!("one line to the log");
            eprintln!("a line on stderr");
            "hello"
        };
        tehas::plugin::log::log(&format!("demo {mode} {}", ctx.len()));
        Ok(format!("{{\"ok\":true,\"mode\":\"{mode}\"}}"))
    }
}

export!(Demo);
