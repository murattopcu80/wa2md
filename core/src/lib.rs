pub mod pyre;
pub mod uni;
mod uni_tables;

pub mod api;
pub mod engine;
pub mod lists;
pub mod packs;
pub mod plain;
pub mod pystr;
pub mod suffix;
pub mod tab;
pub mod web;
mod web_tables;

// ---- C ABI (wasm32-unknown-unknown): JSON request in, JSON reply out
/// Allocate `len` bytes for a request; free with `wa2md_free`.
#[no_mangle]
pub extern "C" fn wa2md_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Free a buffer of `wa2md_alloc(len)` or a reply of `wa2md_call` (its length).
/// # Safety
/// `ptr` must come from `wa2md_alloc`/`wa2md_call` with the same `len`.
#[no_mangle]
pub unsafe extern "C" fn wa2md_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
    }
}

/// Run one op: UTF-8 JSON at `ptr`/`len` -> `ptr << 32 | len` of the UTF-8 JSON reply (free it with `wa2md_free`).
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wa2md_call(ptr: *const u8, len: usize) -> u64 {
    let req = std::slice::from_raw_parts(ptr, len);
    let reply = match std::str::from_utf8(req) {
        Ok(s) => api::call(s),
        Err(_) => "{\"error\":\"request is not UTF-8\"}".to_string(),
    };
    let mut b = reply.into_bytes();
    b.shrink_to_fit();
    if b.is_empty() {
        b.push(b' ');
    }
    let (p, n) = (b.as_mut_ptr(), b.len());
    // capacity may exceed len after shrink_to_fit on some allocators: hand out an exact boxed slice
    std::mem::forget(b);
    let exact = Vec::from_raw_parts(p, n, n).into_boxed_slice();
    let p = Box::into_raw(exact) as *mut u8;
    ((p as u64) << 32) | (n as u64)
}

thread_local! {
    static REPLY: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Like `wa2md_call`, but the reply stays owned by the module: it is valid until the next `wa2md_call_keep` and is
/// not freed by the caller. One call per request for hosts where a call into the module is expensive (Python).
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn wa2md_call_keep(ptr: *const u8, len: usize) -> u64 {
    let req = std::slice::from_raw_parts(ptr, len);
    let reply = match std::str::from_utf8(req) {
        Ok(s) => api::call(s),
        Err(_) => "{\"error\":\"request is not UTF-8\"}".to_string(),
    };
    REPLY.with(|r| {
        let mut r = r.borrow_mut();
        *r = reply.into_bytes();
        ((r.as_ptr() as u64) << 32) | (r.len() as u64)
    })
}
