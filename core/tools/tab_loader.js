// Loader sketch for the wa2md core in a page (issue #26). No dependencies, no eval, no network: the caller hands in
// the bytes of wa2md_core.wasm (built with `cargo build --release --target wasm32-unknown-unknown` in core/).
// The module imports nothing and exports `memory` and the C ABI of core/src/lib.rs:
//   wa2md_alloc(len) -> ptr, wa2md_free(ptr, len), wa2md_call(ptr, len) -> (ptr << 32 | len) as i64;
// requests and replies are UTF-8 JSON. core/tests/wasm_smoke.py drives the same ABI under wasmtime.
// NOT wired into wa_collect.js yet and not run in a browser yet (sketch).
//
//   const core = await loadCore(bytes);
//   const reply = core.call({ op: "tab_round", rows, chat, today, lang: "tr", boundary: { last5, last_iso } });
//
// `call` throws when the core reports an error or traps; after a trap the instance is unusable (load a new one).
// Strings must be well-formed UTF-16: TextEncoder turns a lone surrogate into U+FFFD.
"use strict";

async function loadCore(bytes) {
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const x = instance.exports;
  const enc = new TextEncoder();
  const dec = new TextDecoder("utf-8", { fatal: true });
  let dead = false;

  function call(obj) {
    if (dead) throw new Error("wa2md core: instance is unusable after a trap");
    const req = enc.encode(JSON.stringify(obj));
    let text;
    try {
      const ptr = x.wa2md_alloc(req.length);
      // take the view after the allocation: growing the memory detaches older views
      new Uint8Array(x.memory.buffer, ptr, req.length).set(req);
      const packed = BigInt.asUintN(64, x.wa2md_call(ptr, req.length));
      x.wa2md_free(ptr, req.length);
      const rptr = Number(packed >> 32n);
      const rlen = Number(packed & 0xffffffffn);
      text = dec.decode(new Uint8Array(x.memory.buffer, rptr, rlen));
      x.wa2md_free(rptr, rlen);
    } catch (e) {
      dead = true;
      throw e;
    }
    const reply = JSON.parse(text);
    if (reply && typeof reply.error === "string") throw new Error("wa2md core: " + reply.error);
    return reply;
  }

  return { call };
}

if (typeof module !== "undefined") module.exports = { loadCore };
