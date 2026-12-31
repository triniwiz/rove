use napi::bindgen_prelude::*;
use napi::threadsafe_function::ThreadsafeFunctionCallMode;
use napi_derive::napi;

struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.target().starts_with("rove") && metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{}: {}", record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

#[napi_derive::module_init]
fn init() {
    let level = std::env::var("ROVE_LOG").ok().and_then(|level| level.parse().ok());
    if log::set_logger(&Stderr).is_ok() {
        log::set_max_level(level.unwrap_or(log::LevelFilter::Warn));
    }
}

#[napi]
pub fn call(request: String) -> String {
    rove_bridge::call(&request)
}

/// Calls `done` once, on the JavaScript thread.
#[napi]
pub fn request(request: String, done: Function<String, ()>) -> Result<()> {
    let done = done.build_threadsafe_function().build()?;
    rove_bridge::request(request, move |answer| {
        done.call(answer, ThreadsafeFunctionCallMode::NonBlocking);
    });
    Ok(())
}
