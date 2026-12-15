/// Bytes written as lowercase hex.
pub fn written(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Hex read back as bytes; none for text that is no hex.
pub fn read(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return None;
    }

    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_is_read_back_and_what_is_no_hex_is_not() {
        // expect: bytes come back, while odd lengths and other letters do not
        assert_eq!(read(&written(&[0, 15, 255])), Some(vec![0, 15, 255]));
        assert_eq!(read("abc"), None);
        assert_eq!(read("zz"), None);
    }
}
