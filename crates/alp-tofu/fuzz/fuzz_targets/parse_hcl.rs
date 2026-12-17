#![no_main]
//! The OpenTofu reader takes pasted text: it must never panic.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = alp_tofu::hcl::parse(text);
    }
});
