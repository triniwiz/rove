//! Glue for each host: C for iOS, JNI for Android. Windows, Linux and Xbox load `rove-napi`.

#[cfg(target_vendor = "apple")]
mod c {
    use std::ffi::{c_char, c_void, CStr, CString};

    type Done = extern "C" fn(context: *mut c_void, answer: *const c_char);

    struct Context(*mut c_void);
    // SAFETY: only handed back to `done`, which is written to be called from any thread.
    unsafe impl Send for Context {}

    fn c_string(text: String) -> CString {
        // JSON escapes control characters, so there's never a NUL inside.
        CString::new(text).unwrap_or_default()
    }

    /// Free the answer with `rove_free`.
    ///
    /// # Safety
    /// `request` must be a NUL-terminated string.
    #[no_mangle]
    pub unsafe extern "C" fn rove_call(request: *const c_char) -> *mut c_char {
        let request = unsafe { CStr::from_ptr(request) }.to_string_lossy();
        c_string(crate::call(&request)).into_raw()
    }

    /// Calls `done` once, on another thread. The answer is only valid during the call.
    ///
    /// # Safety
    /// `request` must be a NUL-terminated string, and `context` must be usable from any thread.
    #[no_mangle]
    pub unsafe extern "C" fn rove_request(request: *const c_char, context: *mut c_void, done: Done) {
        let request = unsafe { CStr::from_ptr(request) }.to_string_lossy().into_owned();
        let context = Context(context);
        crate::request(request, move |answer| {
            let context = context;
            done(context.0, c_string(answer).as_ptr());
        });
    }

    /// # Safety
    /// `answer` must come from `rove_call`, and be freed only once.
    #[no_mangle]
    pub unsafe extern "C" fn rove_free(answer: *mut c_char) {
        if !answer.is_null() {
            drop(unsafe { CString::from_raw(answer) });
        }
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::sys::jstring;
    use jni::JNIEnv;

    fn read(env: &mut JNIEnv, text: &JString) -> String {
        env.get_string(text).map(Into::into).unwrap_or_default()
    }

    #[no_mangle]
    pub extern "system" fn Java_org_nativescript_rove_Rove_answer(
        mut env: JNIEnv,
        _class: JClass,
        request: JString,
    ) -> jstring {
        let answer = crate::call(&read(&mut env, &request));
        env.new_string(answer).map_or(std::ptr::null_mut(), |s| s.into_raw())
    }

    #[no_mangle]
    pub extern "system" fn Java_org_nativescript_rove_Rove_nativeRequest(
        mut env: JNIEnv,
        _class: JClass,
        request: JString,
        callback: JObject,
    ) {
        let request = read(&mut env, &request);
        let (Ok(vm), Ok(callback)) = (env.get_java_vm(), env.new_global_ref(callback)) else { return };
        crate::request(request, move |answer| {
            let Ok(mut env) = vm.attach_current_thread() else { return };
            let Ok(answer) = env.new_string(answer) else { return };
            let args = [JValue::Object(&answer)];
            if env.call_method(&callback, "onAnswer", "(Ljava/lang/String;)V", &args).is_err() {
                env.exception_clear().ok();
            }
        });
    }
}
