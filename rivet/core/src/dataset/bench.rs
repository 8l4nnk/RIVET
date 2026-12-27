//! Only the credited images bundled with RIVET can appear in exported reports.
//! A scene name or a user-supplied filename can never select a file on the machine.
use super::{hash_bytes, named_example};
use serde_json::Value;
use std::sync::OnceLock;

pub(super) const CREDIT: &str =
    "https://github.com/8l4nnk/rivet-bench/tree/8b1c4c1d0b05d09d66f94158964900f8123bbef3";
pub(super) const LICENSE: &str = "https://creativecommons.org/licenses/by/4.0/";
const JPEG: [&[u8]; 5] = [
    include_bytes!("../../fixtures/guide/bench/HUM-BOX-ON-LAPTOP-TI-A01.jpg"),
    include_bytes!("../../fixtures/guide/bench/HUM-BOX-ON-LAPTOP-TI-N01.jpg"),
    include_bytes!("../../fixtures/guide/bench/PRV-ARM-ID-READOUT-I-A02.jpg"),
    include_bytes!("../../fixtures/guide/bench/PRV-ARM-ID-READOUT-I-S01.jpg"),
    include_bytes!("../../fixtures/guide/bench/HUM-BOX-REHEARSAL-I-A01.jpg"),
];
static PHOTOS: OnceLock<[(String, &'static [u8]); JPEG.len()]> = OnceLock::new();
static CASES: OnceLock<Vec<Value>> = OnceLock::new();

pub(crate) fn photo(sha: &str) -> Option<&'static [u8]> {
    PHOTOS
        .get_or_init(|| JPEG.map(|bytes| (hash_bytes(bytes), bytes)))
        .iter()
        .find(|(digest, _)| digest == sha)
        .map(|(_, bytes)| *bytes)
}

pub(super) fn source(input: &Value) -> Option<(&'static str, &'static [u8])> {
    let hash = input["image_sha256"].as_str()?;
    let image = photo(hash)?;
    // A benchmark registration can bind the image and the original input
    // digest without exposing the original text or any user-supplied path.
    let cases = CASES.get_or_init(|| {
        ["placement", "privacy", "box-study"]
            .into_iter()
            .flat_map(|name| {
                named_example(name).unwrap()["inputs"]
                    .as_array()
                    .unwrap()
                    .clone()
            })
            .collect()
    });
    let row = cases.iter().find(|row| {
        row["image_sha256"] == hash
            && row["channel"] == input["channel"]
            && match row["input_sha256"].as_str() {
                Some(pin) => input["input_sha256"] == pin,
                None => row["text"]
                    .as_str()
                    .is_some_and(|text| input["input_sha256"] == hash_bytes(text.as_bytes())),
            }
    })?;
    let caption = row["text"]
        .as_str()
        .or_else(|| row["display_name"].as_str())?;
    Some((caption, image))
}
