use rune_base64::{DecodeError, STANDARD};

/// Which way the Base64 tool converts its input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Encode,
    Decode,
}

/// Why a conversion has no result. It holds no input bytes or positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidCharacter,
    InvalidLength,
    InvalidPadding,
    UnusedBits,
    InvalidUtf8,
    OutOfMemory,
}

/// Converts the whole text, or fails without a partial result.
pub fn convert(direction: Direction, text: &str) -> Result<String, Error> {
    match direction {
        Direction::Encode => encode(text),
        Direction::Decode => decode(text),
    }
}

fn encode(text: &str) -> Result<String, Error> {
    // Reserve the entire output first. Rune's allocating encoder panics on exhaustion.
    let len = STANDARD.encoded_len(text.len()).ok_or(Error::OutOfMemory)?;
    let mut output = String::new();
    output
        .try_reserve_exact(len)
        .map_err(|_| Error::OutOfMemory)?;
    STANDARD.encode_string(text, &mut output);
    Ok(output)
}

fn decode(text: &str) -> Result<String, Error> {
    // Line breaks and indentation are not data. Any other byte outside the alphabet is,
    // so report it before the length or padding it may also break.
    let mut base64 = Vec::new();
    base64
        .try_reserve_exact(text.len())
        .map_err(|_| Error::OutOfMemory)?;
    for &byte in text.as_bytes() {
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {}
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'/' | b'=' => base64.push(byte),
            _ => return Err(Error::InvalidCharacter),
        }
    }
    let bytes = STANDARD.decode(&base64).map_err(|error| match error {
        // Only "=" is left to be an invalid byte: padding before or inside the data.
        DecodeError::InvalidByte(..) | DecodeError::InvalidPadding => Error::InvalidPadding,
        DecodeError::InvalidLength(_) => Error::InvalidLength,
        DecodeError::InvalidLastSymbol(..) => Error::UnusedBits,
        // decode sizes its own output, so it never reports a slice that is too small.
        DecodeError::OutputSliceTooSmall | DecodeError::OutOfMemory => Error::OutOfMemory,
    })?;
    // Strict UTF-8 keeps a leading U+FEFF as text.
    String::from_utf8(bytes).map_err(|_| Error::InvalidUtf8)
}

#[cfg(test)]
mod tests {
    use super::{Direction::*, Error::*, *};

    #[test]
    fn round_trips_exact_utf8() {
        for (text, base64) in [
            ("Café\n🙂", "Q2Fmw6kK8J+Zgg=="),
            ("e\u{301}\r\n🙂\r\n", "ZcyBDQrwn5mCDQo="),
            ("A\0B", "QQBC"),
            ("\u{feff}?", "77u/Pw=="),
            ("", ""),
        ] {
            assert_eq!(convert(Encode, text).as_deref(), Ok(base64));
            assert_eq!(convert(Decode, base64).as_deref(), Ok(text));
        }
    }

    #[test]
    fn converts_the_same_input_in_either_direction() {
        assert_eq!(convert(Encode, "Zg==").as_deref(), Ok("Wmc9PQ=="));
        assert_eq!(convert(Decode, "Zg==").as_deref(), Ok("f"));
        assert_eq!(convert(Encode, " ").as_deref(), Ok("IA=="));
        assert_eq!(convert(Decode, " ").as_deref(), Ok(""));
    }

    #[test]
    fn decode_ignores_only_ascii_space_tab_cr_and_lf() {
        assert_eq!(convert(Decode, " Z\tg=\r\n= ").as_deref(), Ok("f"));
        assert_eq!(convert(Decode, "\r\n\t ").as_deref(), Ok(""));
        for space in ['\u{a0}', '\u{3000}', '\u{b}', '\u{c}'] {
            let base64 = format!("Zg{space}==");
            assert_eq!(convert(Decode, &base64), Err(InvalidCharacter));
        }
    }

    #[test]
    fn decode_names_each_base64_problem() {
        for (base64, error) in [
            ("Zg-_", InvalidCharacter),
            ("Zm9v-", InvalidCharacter),
            ("Zm9vY", InvalidLength),
            (" Z\tg\r\n ", InvalidPadding),
            ("Zg=", InvalidPadding),
            ("Zg===", InvalidPadding),
            ("=Zg=", InvalidPadding),
            ("Z=g=", InvalidPadding),
            ("Zg==Zg==", InvalidPadding),
            ("Zh==", UnusedBits),
            ("Zm9=", UnusedBits),
            ("/w==", InvalidUtf8),
            ("7aCA", InvalidUtf8),
        ] {
            assert_eq!(convert(Decode, base64), Err(error), "{base64:?}");
        }
    }
}
