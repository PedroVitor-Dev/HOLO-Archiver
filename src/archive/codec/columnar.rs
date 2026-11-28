use std::io;

use super::super::invalid;

const LIMIT: usize = 64 * 1024;
const MAX_FIELDS: usize = 64;
const MAX_TRANSFORMED: usize = LIMIT * 3;
mod drift;
pub(super) use drift::{compress_drift, decompress_drift, worth_trying};

#[derive(Clone, Copy, PartialEq)]
enum Token {
    Digits,
    Word,
}

fn token(byte: u8) -> Option<Token> {
    if byte.is_ascii_digit() {
        Some(Token::Digits)
    } else if byte.is_ascii_alphabetic() {
        Some(Token::Word)
    } else {
        None
    }
}

// Byte-level tokenization preserves spelling, whitespace, line endings, escapes and punctuation.
fn fields(mut line: &[u8]) -> impl Iterator<Item = (&[u8], &[u8], Option<Token>)> {
    std::iter::from_fn(move || {
        if line.is_empty() {
            return None;
        }
        let start = line.iter().position(|&byte| token(byte).is_some());
        let Some(start) = start else {
            return Some((std::mem::take(&mut line), &[][..], None));
        };
        let kind = token(line[start]);
        let stop = line[start..]
            .iter()
            .position(|&byte| token(byte) != kind)
            .map_or(line.len(), |position| start + position);
        let result = (&line[..start], &line[start..stop], kind);
        line = &line[stop..];
        Some(result)
    })
}

fn varint(output: &mut Vec<u8>, mut value: u32) {
    while value >= 128 {
        output.push((value as u8 & 127) | 128);
        value >>= 7;
    }
    output.push(value as u8);
}

fn zigzag(value: i32) -> u32 {
    ((value << 1) ^ (value >> 31)) as u32
}

fn push_slice(output: &mut Vec<u8>, bytes: &[u8]) {
    varint(output, bytes.len() as u32);
    output.extend_from_slice(bytes);
}

struct Field<'a> {
    separator: &'a [u8],
    kind: Token,
    values: Vec<&'a [u8]>,
}

pub(super) fn eligible(path: &str, len: usize) -> bool {
    len >= 4096
        && path.rsplit_once('.').is_some_and(|(_, ext)| {
            ["jsonl", "ndjson", "log", "sql"]
                .iter()
                .any(|kind| ext.eq_ignore_ascii_case(kind))
        })
}
pub(super) fn transform(input: &[u8]) -> Option<Vec<u8>> {
    if input.len() < 2048 || input.len() > LIMIT {
        return None;
    }
    let first = input.iter().position(|&byte| byte == b'\n')? + 1;
    let last = input.iter().rposition(|&byte| byte == b'\n')? + 1;
    if last <= first {
        return None;
    }
    let rows = input[first..last].split_inclusive(|&byte| byte == b'\n');
    transform_rows(&input[..first], &input[last..], rows, false, input.len())
}

fn transform_rows<'a>(
    prefix: &[u8],
    suffix: &[u8],
    mut rows: impl Iterator<Item = &'a [u8]>,
    mixed: bool,
    input_len: usize,
) -> Option<Vec<u8>> {
    let mut template = Vec::new();
    let mut tail = &[][..];
    for (separator, value, kind) in fields(rows.next()?) {
        if let Some(kind) = kind {
            if template.len() == MAX_FIELDS || value.len() > 255 {
                return None;
            }
            template.push(Field {
                separator,
                kind,
                values: vec![value],
            });
        } else {
            tail = separator;
        }
    }
    if template.is_empty() || !template.iter().any(|field| field.kind == Token::Digits) {
        return None;
    }
    let mut count = 1;
    for row in rows {
        let mut tokens = fields(row);
        for field in &mut template {
            let (separator, value, kind) = tokens.next()?;
            if field.separator != separator
                || kind.is_none()
                || (!mixed && kind != Some(field.kind))
                || value.len() > 255
            {
                return None;
            }
            if kind != Some(field.kind) {
                field.kind = Token::Word;
            }
            field.values.push(value);
        }
        if tokens.next() != Some((tail, &[], None)) || tokens.next().is_some() {
            return None;
        }
        count += 1;
    }
    if count < 12 {
        return None;
    }
    let mut output = Vec::with_capacity(input_len);
    varint(&mut output, count);
    varint(&mut output, template.len() as u32);
    push_slice(&mut output, prefix);
    push_slice(&mut output, suffix);
    push_slice(&mut output, tail);
    for field in template {
        push_slice(&mut output, field.separator);
        encode_field(&mut output, field, mixed);
    }
    (output.len() <= MAX_TRANSFORMED).then_some(output)
}

fn encode_field(output: &mut Vec<u8>, field: Field<'_>, rle: bool) {
    let first = field.values[0];
    if field.values.iter().all(|&value| value == first) {
        output.push(0);
        push_slice(output, first);
        return;
    }
    if field.kind == Token::Digits && field.values.iter().all(|value| value.len() <= 9) {
        let width = if field.values.iter().all(|value| value.len() == first.len()) {
            Some(first.len() as u8)
        } else if field
            .values
            .iter()
            .all(|value| value.len() == 1 || value[0] != b'0')
        {
            Some(0)
        } else {
            None
        };
        if let Some(width) = width {
            let values: Vec<u32> = field
                .values
                .iter()
                .map(|digits| {
                    digits
                        .iter()
                        .fold(0, |value, digit| value * 10 + u32::from(digit - b'0'))
                })
                .collect();
            let min = values.iter().copied().min().unwrap();
            let max = values.iter().copied().max().unwrap();
            let bits = (u32::BITS - (max - min).leading_zeros()) as u8;
            let mut packed = Vec::new();
            varint(&mut packed, min);
            packed.push(bits);
            let mut buffer = 0_u64;
            let mut available = 0;
            for &value in &values {
                buffer |= u64::from(value - min) << available;
                available += bits;
                while available >= 8 {
                    packed.push(buffer as u8);
                    buffer >>= 8;
                    available -= 8;
                }
            }
            if available > 0 {
                packed.push(buffer as u8);
            }
            let [delta, xor] = [true, false].map(|delta| {
                let mut stream = Vec::new();
                let mut previous = 0;
                for &value in &values {
                    varint(
                        &mut stream,
                        if delta {
                            zigzag(value as i32 - previous as i32)
                        } else {
                            previous ^ value
                        },
                    );
                    previous = value;
                }
                stream
            });
            let (mode, stream) = [packed, delta, xor]
                .into_iter()
                .enumerate()
                .min_by_key(|(_, stream)| stream.len())
                .unwrap();
            output.extend([2 + mode as u8, width]);
            push_slice(output, &stream);
            return;
        }
    }
    let mut dictionary: Vec<&[u8]> = Vec::new();
    let mut indices = Vec::new();
    for &value in &field.values {
        let index = dictionary.iter().position(|entry| *entry == value);
        let index = match index {
            Some(index) => index,
            None if dictionary.len() < 16 => {
                dictionary.push(value);
                dictionary.len() - 1
            }
            None => break,
        };
        indices.push(index as u8);
    }
    if indices.len() == field.values.len() {
        let mut runs = Vec::new();
        if rle {
            let mut position = 0;
            while position < indices.len() {
                let value = indices[position];
                let count = indices[position..]
                    .iter()
                    .take_while(|&&index| index == value)
                    .count();
                runs.push(value);
                varint(&mut runs, count as u32);
                position += count;
            }
        }
        let use_runs = rle && runs.len() + 3 < indices.len();
        output.extend([if use_runs { 6 } else { 5 }, dictionary.len() as u8]);
        for value in dictionary {
            push_slice(output, value);
        }
        if use_runs {
            push_slice(output, &runs);
        } else {
            output.extend(indices);
        }
        return;
    }
    output.push(1);
    for value in field.values {
        push_slice(output, value);
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> io::Result<&'a [u8]> {
        let (bytes, remaining) = self
            .0
            .split_at_checked(count)
            .ok_or_else(|| invalid("truncated column stream"))?;
        self.0 = remaining;
        Ok(bytes)
    }

    fn byte(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn integer(&mut self) -> io::Result<u32> {
        let mut value = 0;
        for shift in [0, 7, 14, 21, 28] {
            let byte = self.byte()?;
            if shift == 28 && byte > 15 {
                return Err(invalid("column integer overflow"));
            }
            value |= u32::from(byte & 127) << shift;
            if byte < 128 {
                return Ok(value);
            }
        }
        Err(invalid("overlong column integer"))
    }

    fn slice(&mut self) -> io::Result<&'a [u8]> {
        let count = self.integer()? as usize;
        self.take(count)
    }
}

enum Column<'a> {
    Fixed(&'a [u8]),
    Literal(std::vec::IntoIter<&'a [u8]>),
    Dictionary {
        values: Vec<&'a [u8]>,
        indices: Reader<'a>,
    },
    Runs {
        values: Vec<&'a [u8]>,
        indices: std::vec::IntoIter<u8>,
    },
    Numbers {
        width: usize,
        values: std::vec::IntoIter<u32>,
    },
}

impl Column<'_> {
    fn append(&mut self, output: &mut Vec<u8>, size: usize) -> io::Result<()> {
        let bounds = || invalid("column value exceeds output bounds");
        let mut number = [b'0'; 9];
        let value = match self {
            Self::Fixed(bytes) => *bytes,
            Self::Literal(tokens) => tokens.next().ok_or_else(bounds)?,
            Self::Dictionary { values, indices } => {
                *values.get(indices.byte()? as usize).ok_or_else(bounds)?
            }
            Self::Runs { values, indices } => *values
                .get(indices.next().ok_or_else(bounds)? as usize)
                .ok_or_else(bounds)?,
            Self::Numbers { width, values } => {
                let mut value = values.next().ok_or_else(bounds)?;
                let mut index = number.len();
                loop {
                    index -= 1;
                    number[index] = b'0' + (value % 10) as u8;
                    value /= 10;
                    if value == 0 {
                        break;
                    }
                }
                &number[index.min(number.len() - *width)..]
            }
        };
        append(output, value, size)
    }
}

fn append(output: &mut Vec<u8>, bytes: &[u8], size: usize) -> io::Result<()> {
    if bytes.len() > size - output.len() {
        return Err(invalid("expanded columns exceed expected size"));
    }
    output.extend_from_slice(bytes);
    Ok(())
}

fn read_column<'a>(reader: &mut Reader<'a>, count: usize) -> io::Result<Column<'a>> {
    let mode = reader.byte()?;
    match mode {
        0 => Ok(Column::Fixed(reader.slice()?)),
        1 => Ok(Column::Literal(
            (0..count)
                .map(|_| reader.slice())
                .collect::<io::Result<Vec<_>>>()?
                .into_iter(),
        )),
        5 | 6 => {
            let entries = reader.byte()?;
            if !(1..=16).contains(&entries) {
                return Err(invalid("invalid column dictionary size"));
            }
            let values = (0..entries)
                .map(|_| reader.slice())
                .collect::<io::Result<Vec<_>>>()?;
            if mode == 5 {
                return Ok(Column::Dictionary {
                    values,
                    indices: Reader(reader.take(count)?),
                });
            }
            let mut runs = Reader(reader.slice()?);
            let mut indices = Vec::with_capacity(count);
            while !runs.0.is_empty() {
                let index = runs.byte()?;
                let length = runs.integer()? as usize;
                if index >= entries || length == 0 || length > count - indices.len() {
                    return Err(invalid("invalid dictionary run"));
                }
                indices.resize(indices.len() + length, index);
            }
            if indices.len() != count {
                return Err(invalid("dictionary run count mismatch"));
            }
            Ok(Column::Runs {
                values,
                indices: indices.into_iter(),
            })
        }
        2..=4 => {
            let width = usize::from(reader.byte()?);
            if width > 9 {
                return Err(invalid("invalid numeric column width"));
            }
            let mut stream = Reader(reader.slice()?);
            let mut values = Vec::with_capacity(count);
            if mode == 2 {
                let min = stream.integer()?;
                let bits = stream.byte()?;
                if bits > 30 {
                    return Err(invalid("invalid numeric column bit width"));
                }
                let mut buffer = 0_u64;
                let mut available = 0;
                for _ in 0..count {
                    while available < bits {
                        buffer |= u64::from(stream.byte()?) << available;
                        available += 8;
                    }
                    let value = min
                        .checked_add((buffer & ((1_u64 << bits) - 1)) as u32)
                        .ok_or_else(|| invalid("numeric column overflow"))?;
                    values.push(value);
                    buffer >>= bits;
                    available -= bits;
                }
                if buffer != 0 {
                    return Err(invalid("invalid numeric padding"));
                }
            } else {
                let mut previous = 0_u32;
                for _ in 0..count {
                    let coded = stream.integer()?;
                    previous = if mode == 3 {
                        let delta = ((coded >> 1) as i32) ^ -((coded & 1) as i32);
                        previous
                            .checked_add_signed(delta)
                            .ok_or_else(|| invalid("numeric delta overflow"))?
                    } else {
                        previous ^ coded
                    };
                    values.push(previous);
                }
            }
            if !stream.0.is_empty()
                || values.iter().any(|&value| {
                    value > 999_999_999 || (width > 0 && value >= 10_u32.pow(width as u32))
                })
            {
                return Err(invalid("invalid numeric column bounds"));
            }
            Ok(Column::Numbers {
                width,
                values: values.into_iter(),
            })
        }
        _ => Err(invalid("unknown column mode")),
    }
}

pub(super) fn restore(bytes: &[u8], size: usize) -> io::Result<Vec<u8>> {
    if size > LIMIT || bytes.len() > MAX_TRANSFORMED {
        return Err(invalid("column stream exceeds size limit"));
    }
    let mut reader = Reader(bytes);
    let count = reader.integer()? as usize;
    let fields = reader.integer()? as usize;
    if !(1..=MAX_FIELDS).contains(&fields) || !(12..=size).contains(&count) || count * fields > size
    {
        return Err(invalid("invalid record or column count"));
    }
    let prefix = reader.slice()?;
    let suffix = reader.slice()?;
    let tail = reader.slice()?;
    let mut columns = Vec::with_capacity(fields);
    for _ in 0..fields {
        columns.push((reader.slice()?, read_column(&mut reader, count)?));
    }
    if !reader.0.is_empty() {
        return Err(invalid("extra column stream bytes"));
    }
    let mut output = Vec::with_capacity(size);
    append(&mut output, prefix, size)?;
    for _ in 0..count {
        for (separator, column) in &mut columns {
            append(&mut output, separator, size)?;
            column.append(&mut output, size)?;
        }
        append(&mut output, tail, size)?;
    }
    append(&mut output, suffix, size)?;
    if output.len() != size {
        return Err(invalid("expanded record length mismatch"));
    }
    Ok(output)
}

pub(super) fn compress(
    input: &[u8],
    compressor: &mut zstd::bulk::Compressor<'_>,
) -> io::Result<Option<Vec<u8>>> {
    let Some(transformed) = transform(input) else {
        return Ok(None);
    };
    Ok(Some(seal(&transformed, compressor)?))
}

fn seal(transformed: &[u8], compressor: &mut zstd::bulk::Compressor<'_>) -> io::Result<Vec<u8>> {
    let output = compressor.compress(transformed)?;
    let mut payload = Vec::with_capacity(4 + output.len());
    payload.extend((transformed.len() as u32).to_le_bytes());
    payload.extend(output);
    Ok(payload)
}

pub(super) fn decompress(payload: &[u8], original_size: usize) -> io::Result<Vec<u8>> {
    restore(&open(payload)?, original_size)
}

fn open(payload: &[u8]) -> io::Result<Vec<u8>> {
    let (length, stream) = payload
        .split_at_checked(4)
        .ok_or_else(|| invalid("missing column stream length"))?;
    let length = u32::from_le_bytes(length.try_into().unwrap()) as usize;
    if !(1..=MAX_TRANSFORMED).contains(&length) {
        return Err(invalid("invalid column stream length"));
    }
    let mut decoder = zstd::bulk::Decompressor::new()?;
    decoder.window_log_max(18)?;
    let transformed = decoder
        .decompress(stream, length)
        .map_err(|error| invalid(error.to_string()))?;
    if transformed.len() != length {
        return Err(invalid("column stream length mismatch"));
    }
    Ok(transformed)
}

#[cfg(test)]
mod tests;
