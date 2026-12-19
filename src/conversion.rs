use rune_base64::STANDARD;

#[derive(Debug)]
pub struct OutOfMemory;

pub fn encode(text: &str) -> Result<String, OutOfMemory> {
    // Reserve the entire output first. Rune's allocating encoder panics on exhaustion.
    let len = STANDARD.encoded_len(text.len()).ok_or(OutOfMemory)?;
    let mut output = String::new();
    output.try_reserve_exact(len).map_err(|_| OutOfMemory)?;
    STANDARD.encode_string(text, &mut output);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_exact_utf8_with_standard_padding() {
        for (text, expected) in [
            ("Café\n🙂", "Q2Fmw6kK8J+Zgg=="),
            ("e\u{301}\r\n🙂\r\n", "ZcyBDQrwn5mCDQo="),
            ("Zg==", "Wmc9PQ=="),
            (" ", "IA=="),
            ("A\0B", "QQBC"),
            ("\u{feff}?", "77u/Pw=="),
            ("", ""),
        ] {
            assert_eq!(encode(text).unwrap(), expected);
        }
    }
}
