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

#[test]
fn drift_keeps_mixed_columns_rare_records_and_run_order() -> io::Result<()> {
    let mut input = String::from("prefixo\r\n");
    for row in 0..500 {
        let severity = if row < 250 { "INFO" } else { "WARN" };
        let age = if row % 7 == 0 {
            "unknown".to_owned()
        } else {
            (row + 1).to_string()
        };
        if row % 23 == 0 {
            write!(
                input,
                "id={row:06} age={age} level={severity} reason=system\r\n"
            )
            .unwrap();
        } else {
            write!(input, "id={row:06} age={age} level={severity}\r\n").unwrap();
        }
    }
    input.insert_str(100, "exception — trace\r\n");
    input.push_str("tail=unfinished");
    assert!(worth_trying(input.as_bytes()));
    assert!(transform(input.as_bytes()).is_none());
    let mut zstd = zstd::bulk::Compressor::new(3)?;
    let payload = compress_drift(input.as_bytes(), &mut zstd)?.unwrap();
    assert_eq!(decompress_drift(&payload, input.len())?, input.as_bytes());
    assert!(decompress_drift(&payload[..payload.len() - 1], input.len()).is_err());
    assert!(decompress_drift(&payload, input.len() - 1).is_err());
    Ok(())
}

#[test]
fn dictionary_run_mode_is_selected_only_for_runs_that_save_bytes() -> io::Result<()> {
    let values = [b"INFO".as_slice(); 80]
        .into_iter()
        .chain([b"WARN".as_slice(); 80])
        .collect::<Vec<_>>();
    let mut encoded = Vec::new();
    encode_field(
        &mut encoded,
        Field {
            separator: b"",
            kind: Token::Word,
            values: values.clone(),
        },
        true,
    );
    assert_eq!(encoded[0], 6);
    let mut reader = Reader(&encoded);
    let mut column = read_column(&mut reader, values.len())?;
    assert!(reader.0.is_empty());
    let mut output = Vec::new();
    for _ in 0..values.len() {
        column.append(&mut output, 640)?;
    }
    assert_eq!(output, values.concat());
    Ok(())
}
