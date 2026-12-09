use num_bigint::BigUint;
pub(crate) fn decimal_parts(value: &str) -> Option<(BigUint, u32)> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || value.len() > 128
        || whole.len() > 1 && whole.starts_with('0')
        || value.ends_with('.')
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let digits = format!("{whole}{fraction}");
    Some((
        BigUint::parse_bytes(digits.as_bytes(), 10)?,
        fraction.len() as u32,
    ))
}
