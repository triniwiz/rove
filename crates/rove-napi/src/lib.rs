use napi::bindgen_prelude::*;
use napi::threadsafe_function::ThreadsafeFunctionCallMode;
use napi_derive::napi;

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
