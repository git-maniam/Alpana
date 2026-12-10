#![no_main]
//! Fuzz entity decoding and the encode/decode round trip.

use alp_mermaid_common::entities::{decode_entities, encode_for_label, LabelPosition};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = decode_entities(&text);
    let single_line = text.replace(['\r', '\n'], " ");
    for pos in [LabelPosition::Plain, LabelPosition::Quoted] {
        let enc = encode_for_label(&single_line, pos);
        assert_eq!(decode_entities(&enc), single_line);
    }
});
