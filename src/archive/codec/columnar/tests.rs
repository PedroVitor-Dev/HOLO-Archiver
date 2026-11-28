use std::fmt::Write;

use super::*;

#[test]
fn column_transform_preserves_spelling_and_rejects_incomplete_frames() -> io::Result<()> {
    let mut input = String::from("resíduo do bloco anterior\r\n");
    for row in 0..1200 {
        write!(
            input,
            "id={:06}, seq={}, state={}, big=999999999999999{}, ratio=+{:02}.{:02} mencao=ação\r\n",
            4090 + row,
            row,
            ["ready", "wait"][row % 2],
            row,
            row % 63,
            row % 42
        )
        .unwrap();
        if input.len() > 50_000 {
            break;
        }
    }
    input.push_str("campo parcial=");
    let original = input.as_bytes();
    let transformed = transform(original).expect("compatible records");
    assert_eq!(restore(&transformed, original.len())?, original);
    let mut compressor = zstd::bulk::Compressor::new(3)?;
    let archive = compress(original, &mut compressor)?.unwrap();
    assert_eq!(decompress(&archive, original.len())?, original);
    for offset in [0, 3, 4, archive.len() - 1] {
        assert!(decompress(&archive[..offset], original.len()).is_err());
    }
    assert!(restore(&transformed, original.len() - 1).is_err());
    Ok(())
}

#[test]
fn incompatible_rows_are_declined() {
    let mut input = b"id=1234, state=ready\n".repeat(300);
    input.extend(b"different=25\n");
    assert!(transform(&input).is_none());
    assert!(transform(&vec![b'1'; 7000]).is_none());
}
