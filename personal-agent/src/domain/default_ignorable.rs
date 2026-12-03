const DEFAULT_IGNORABLE_CODE_POINT: &[(u32, u32)] = &[
    (0x00AD, 0x00AD),
    (0x034F, 0x034F),
    (0x061C, 0x061C),
    (0x115F, 0x1160),
    (0x17B4, 0x17B5),
    (0x180B, 0x180F),
    (0x200B, 0x200F),
    (0x202A, 0x202E),
    (0x2060, 0x206F),
    (0x3164, 0x3164),
    (0xFE00, 0xFE0F),
    (0xFEFF, 0xFEFF),
    (0xFFA0, 0xFFA0),
    (0xFFF0, 0xFFF8),
    (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A),
    (0xE0000, 0xE0FFF),
];

pub(super) fn default_ignorable(character: char) -> bool {
    let code_point = u32::from(character);
    DEFAULT_IGNORABLE_CODE_POINT
        .iter()
        .any(|&(start, end)| (start..=end).contains(&code_point))
}

pub(crate) fn holds_default_ignorable(text: &str) -> bool {
    text.chars().any(default_ignorable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_ignorable_ranges_match_the_contract() {
        let ranges = DEFAULT_IGNORABLE_CODE_POINT
            .iter()
            .map(|&(start, end)| {
                if start == end {
                    format!("{start:04X}")
                } else {
                    format!("{start:04X}-{end:04X}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            ranges,
            "00AD 034F 061C 115F-1160 17B4-17B5 180B-180F 200B-200F 202A-202E 2060-206F 3164 \
             FE00-FE0F FEFF FFA0 FFF0-FFF8 1BCA0-1BCA3 1D173-1D17A E0000-E0FFF"
        );
    }
}
