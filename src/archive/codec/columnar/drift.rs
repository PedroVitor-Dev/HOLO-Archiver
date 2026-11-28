use super::{
    LIMIT, MAX_FIELDS, MAX_TRANSFORMED, Reader, Token, append, fields, invalid, io, open,
    push_slice, restore, seal, transform_rows, varint,
};

const MAX_SCHEMAS: usize = 8;
const MAX_ROWS: usize = 1024;
const MIN_ROWS: usize = 12;

pub(in crate::archive::codec) fn worth_trying(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(4096)];
    let mut complete = 0;
    let mut numeric = 0;
    for line in sample
        .split_inclusive(|&byte| byte == b'\n')
        .skip(1)
        .take(16)
    {
        if !line.ends_with(b"\n") {
            break;
        }
        complete += 1;
        numeric += usize::from(line.iter().any(u8::is_ascii_digit));
        if numeric == 4 {
            return true;
        }
    }
    // An inconclusive prefix can occur with long, otherwise regular records.
    complete < 4 && complete == numeric && sample.len() < bytes.len()
}

struct Schema<'a> {
    key: blake3::Hash,
    records: Vec<&'a [u8]>,
}

fn schema_id(record: &[u8]) -> Option<blake3::Hash> {
    let mut hash = blake3::Hasher::new();
    let mut numeric = false;
    let mut count = 0;
    for (separator, value, kind) in fields(record) {
        if count == MAX_FIELDS || value.len() > 255 {
            return None;
        }
        numeric |= kind == Some(Token::Digits);
        hash.update(&(separator.len() as u32).to_le_bytes());
        hash.update(separator);
        hash.update(&[u8::from(kind.is_some())]);
        count += usize::from(kind.is_some());
    }
    numeric.then(|| hash.finalize())
}

fn transform_window(input: &[u8]) -> Option<Vec<u8>> {
    if input.len() > LIMIT {
        return None;
    }
    let first = input.iter().position(|&byte| byte == b'\n')? + 1;
    let last = input.iter().rposition(|&byte| byte == b'\n')? + 1;
    if first >= last {
        return None;
    }
    let mut schemas: Vec<Schema<'_>> = Vec::new();
    let mut order: Vec<(Option<usize>, &[u8])> = Vec::new();
    for row in input[first..last].split_inclusive(|&byte| byte == b'\n') {
        if order.len() == MAX_ROWS {
            return None;
        }
        let position = schema_id(row).and_then(|key| {
            if let Some(index) = schemas.iter().position(|schema| schema.key == key) {
                Some(index)
            } else if schemas.len() < MAX_SCHEMAS {
                schemas.push(Schema {
                    key,
                    records: Vec::new(),
                });
                Some(schemas.len() - 1)
            } else {
                None
            }
        });
        if let Some(index) = position {
            schemas[index].records.push(row);
        }
        order.push((position, row));
    }

    let mut groups = Vec::new();
    let mut tags = vec![0; schemas.len()];
    for (index, schema) in schemas.into_iter().enumerate() {
        if schema.records.len() < MIN_ROWS {
            continue;
        }
        let length = schema.records.iter().map(|row| row.len()).sum::<usize>();
        if let Some(encoded) = transform_rows(&[], &[], schema.records.into_iter(), true, length) {
            tags[index] = (groups.len() + 1) as u8;
            groups.push((length, encoded));
        }
    }
    if groups.is_empty() {
        return None;
    }

    let mut output = Vec::new();
    varint(&mut output, order.len() as u32);
    output.push(groups.len() as u8);
    push_slice(&mut output, &input[..first]);
    push_slice(&mut output, &input[last..]);
    for (length, encoded) in groups {
        varint(&mut output, length as u32);
        push_slice(&mut output, &encoded);
    }
    for (group, row) in order {
        let tag = group.map_or(0, |index| tags[index]);
        output.push(tag);
        if tag == 0 {
            push_slice(&mut output, row);
        }
    }
    (output.len() <= MAX_TRANSFORMED).then_some(output)
}

pub(in crate::archive::codec) fn compress_drift(
    input: &[u8],
    compressor: &mut zstd::bulk::Compressor<'_>,
) -> io::Result<Option<Vec<u8>>> {
    if input.is_empty() || input.len() > LIMIT {
        return Ok(None);
    }
    let mut start = 0;
    let mut rows = 0;
    let mut windows = Vec::new();
    for (index, byte) in input.iter().enumerate() {
        if *byte == b'\n' {
            rows += 1;
        }
        if rows == MAX_ROWS {
            windows.push(&input[start..=index]);
            start = index + 1;
            rows = 0;
        }
    }
    if start < input.len() {
        windows.push(&input[start..]);
    }

    let mut output = Vec::new();
    let mut applied = false;
    varint(&mut output, windows.len() as u32);
    for part in windows {
        if let Some(data) = transform_window(part) {
            applied = true;
            output.push(1);
            varint(&mut output, part.len() as u32);
            push_slice(&mut output, &data);
        } else {
            output.push(0);
            push_slice(&mut output, part);
        }
    }
    if !applied || output.len() > MAX_TRANSFORMED {
        return Ok(None);
    }
    seal(&output, compressor).map(Some)
}

pub(in crate::archive::codec) fn decompress_drift(
    payload: &[u8],
    size: usize,
) -> io::Result<Vec<u8>> {
    if size > LIMIT {
        return Err(invalid("schema stream exceeds output limit"));
    }
    let all = open(payload)?;
    let mut reader = Reader(&all);
    let count = reader.integer()? as usize;
    if !(1..=LIMIT.div_ceil(MAX_ROWS)).contains(&count) {
        return Err(invalid("invalid schema window count"));
    }
    let mut output = Vec::with_capacity(size);
    for _ in 0..count {
        match reader.byte()? {
            0 => append(&mut output, reader.slice()?, size)?,
            1 => {
                let length = reader.integer()? as usize;
                if length == 0 || length > size - output.len() {
                    return Err(invalid("invalid schema window bounds"));
                }
                let restored = decode_window(reader.slice()?, length)?;
                output.extend(restored);
            }
            _ => return Err(invalid("unknown schema window mode")),
        }
    }
    if !reader.0.is_empty() || output.len() != size {
        return Err(invalid("schema window length mismatch"));
    }
    Ok(output)
}

fn decode_window(bytes: &[u8], size: usize) -> io::Result<Vec<u8>> {
    let mut reader = Reader(bytes);
    let count = reader.integer()? as usize;
    let schemas = usize::from(reader.byte()?);
    if !(MIN_ROWS..=MAX_ROWS).contains(&count) || !(1..=MAX_SCHEMAS).contains(&schemas) {
        return Err(invalid("invalid schema table bounds"));
    }
    let prefix = reader.slice()?;
    let suffix = reader.slice()?;
    let mut allocated = prefix.len() + suffix.len();
    let mut groups = Vec::with_capacity(schemas);
    for _ in 0..schemas {
        let len = reader.integer()? as usize;
        allocated = allocated
            .checked_add(len)
            .ok_or_else(|| invalid("schema size overflow"))?;
        if allocated > size || len == 0 {
            return Err(invalid("schema streams exceed output bounds"));
        }
        groups.push(restore(reader.slice()?, len)?);
    }

    let mut cursors: Vec<_> = groups
        .iter()
        .map(|group| group.split_inclusive(|&byte| byte == b'\n'))
        .collect();
    let mut output = Vec::with_capacity(size);
    append(&mut output, prefix, size)?;
    for _ in 0..count {
        let tag = usize::from(reader.byte()?);
        let record = if tag == 0 {
            reader.slice()?
        } else {
            cursors
                .get_mut(tag - 1)
                .and_then(Iterator::next)
                .ok_or_else(|| invalid("invalid schema row reference"))?
        };
        if !record.ends_with(b"\n") {
            return Err(invalid("incomplete schema row"));
        }
        append(&mut output, record, size)?;
    }
    append(&mut output, suffix, size)?;
    if !reader.0.is_empty()
        || output.len() != size
        || cursors.iter_mut().any(|cursor| cursor.next().is_some())
    {
        return Err(invalid("schema rows or output length mismatch"));
    }
    Ok(output)
}
