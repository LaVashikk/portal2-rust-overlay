/// Byte-pattern scan with `'x'` = match and `'?'` = wildcard
pub fn find_pattern(memory: &[u8], pattern: &[u8], mask: &str) -> Option<usize> {
    if pattern.len() != mask.len() {
        return None;
    }

    let pattern_len = pattern.len();

    for (i, window) in memory.windows(pattern_len).enumerate() {
        let is_match = window.iter()
            .zip(pattern.iter())
            .zip(mask.chars())
            .all(|((&mem_byte, &pat_byte), mask_char)| {
                mask_char == '?' || mem_byte == pat_byte
            });

        if is_match {
            return Some(i);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::find_pattern;

    #[test]
    fn matches_exact_pattern() {
        let memory = b"\x00\x11\x55\x8B\xEC\x22";
        assert_eq!(find_pattern(memory, b"\x55\x8B\xEC", "xxx"), Some(2));
    }

    #[test]
    fn wildcards_skip_bytes() {
        let memory = b"\xE8\x3B\x4D\x02\x00\xD9";
        assert_eq!(find_pattern(memory, b"\xE8\x00\x00\x00\x00\xD9", "x????x"), Some(0));
    }

    #[test]
    fn reports_first_match_only() {
        let memory = b"\x90\x90\x90";
        assert_eq!(find_pattern(memory, b"\x90", "x"), Some(0));
    }

    #[test]
    fn rejects_mask_length_mismatch() {
        let memory = b"\x55\x8B\xEC";
        assert_eq!(find_pattern(memory, b"\x55\x8B\xEC", "xx"), None);
    }

    #[test]
    fn no_match_returns_none() {
        assert_eq!(find_pattern(b"\x01\x02", b"\x03\x04", "xx"), None);
    }

    #[test]
    fn pattern_longer_than_memory() {
        assert_eq!(find_pattern(b"\x55", b"\x55\x8B", "xx"), None);
    }
}
