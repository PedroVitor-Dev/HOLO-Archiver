pub mod archive;

use std::collections::HashSet;
use std::io::{self, ErrorKind};

use raptorq::{Decoder, Encoder, EncodingPacket, ObjectTransmissionInformation};

pub const MAX_INPUT: usize = 256 * 1024;
const SYMBOL: usize = 1024;
const MAGIC: &[u8; 6] = b"HOLO\x00\x01";
const DIGEST_START: usize = 10;
const PACKET_START: usize = DIGEST_START + 32;
const CHECKSUM_START: usize = PACKET_START + 4 + SYMBOL;
const CAPSULE: usize = CHECKSUM_START + 32;
pub const MAX_ARCHIVE: usize = CAPSULE * (MAX_INPUT / SYMBOL + repair_count(MAX_INPUT / SYMBOL));

pub(crate) const fn protected_len(payload_len: usize) -> usize {
    let count = (if payload_len == 0 { 1 } else { payload_len }).div_ceil(SYMBOL);
    CAPSULE * (count + repair_count(count))
}

const fn repair_count(source_count: usize) -> usize {
    source_count.div_ceil(3) + 4
}

fn transmission(len: usize) -> ObjectTransmissionInformation {
    ObjectTransmissionInformation::new(len.max(1) as u64, SYMBOL as u16, 1, 1, 8)
}

pub fn pack(input: &[u8]) -> io::Result<Vec<u8>> {
    if input.len() > MAX_INPUT {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "input exceeds 256 KiB",
        ));
    }
    let source_count = input.len().max(1).div_ceil(SYMBOL);
    let data = if input.is_empty() { &[0][..] } else { input };
    let encoder = Encoder::new(data, transmission(input.len()));
    let digest = blake3::hash(input);
    let packets = encoder.get_encoded_packets(repair_count(source_count) as u32);
    let mut output = Vec::with_capacity(packets.len() * CAPSULE);
    for packet in packets {
        let start = output.len();
        output.extend_from_slice(MAGIC);
        output.extend_from_slice(&(input.len() as u32).to_le_bytes());
        output.extend_from_slice(digest.as_bytes());
        output.extend_from_slice(&packet.serialize());
        let checksum = blake3::hash(&output[start..]);
        output.extend_from_slice(checksum.as_bytes());
    }
    Ok(output)
}

pub fn unpack(archive: &[u8]) -> io::Result<Vec<u8>> {
    if archive.len() > MAX_ARCHIVE {
        return Err(invalid("archive exceeds the experimental size limit"));
    }

    let mut identity = None;
    let mut packets = Vec::new();
    let mut seen = HashSet::new();
    for capsule in archive.as_chunks::<CAPSULE>().0 {
        if &capsule[..MAGIC.len()] != MAGIC
            || blake3::hash(&capsule[..CHECKSUM_START]).as_bytes() != &capsule[CHECKSUM_START..]
        {
            continue;
        }
        let len = u32::from_le_bytes(capsule[6..DIGEST_START].try_into().unwrap()) as usize;
        let digest: [u8; 32] = capsule[DIGEST_START..PACKET_START].try_into().unwrap();
        let packet = &capsule[PACKET_START..CHECKSUM_START];
        let esi = u32::from_be_bytes(packet[..4].try_into().unwrap()) as usize;
        let source_count = len.max(1).div_ceil(SYMBOL);
        if len > MAX_INPUT || esi >= source_count + repair_count(source_count) {
            return Err(invalid("invalid capsule parameters"));
        }
        if *identity.get_or_insert((len, digest)) != (len, digest) {
            return Err(invalid("mixed archive identities"));
        }
        if seen.insert(esi) {
            packets.push(packet);
        }
    }

    let (len, digest) = identity.ok_or_else(|| invalid("no valid HOLO 0.1 capsules"))?;
    let mut decoder = Decoder::new(transmission(len));
    for packet in packets {
        if let Some(mut data) = decoder.decode(EncodingPacket::deserialize(packet)) {
            data.truncate(len);
            if blake3::hash(&data).as_bytes() == &digest {
                return Ok(data);
            }
            return Err(invalid("recovered content hash mismatch"));
        }
    }
    Err(invalid("insufficient valid capsules for recovery"))
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(len: usize) -> Vec<u8> {
        let mut state = 2783_u32;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect()
    }

    #[test]
    fn round_trip_at_size_boundaries() {
        for len in [0, 1, SYMBOL - 1, SYMBOL, SYMBOL + 1, MAX_INPUT] {
            let data = sample(len);
            let archive = pack(&data).unwrap();
            assert_eq!(unpack(&archive).unwrap(), data);
        }
        assert!(pack(&vec![0; MAX_INPUT + 1]).is_err());
    }

    #[test]
    fn recovers_after_twenty_percent_of_archive_bytes_are_overwritten() {
        let data = sample(12 * SYMBOL);
        let mut archive = pack(&data).unwrap();
        assert_eq!(archive.len(), 20 * CAPSULE);
        for byte in &mut archive[..4 * CAPSULE] {
            *byte ^= 0xff;
        }
        assert_eq!(unpack(&archive).unwrap(), data);
    }

    #[test]
    fn recovers_with_twenty_percent_of_bytes_in_random_capsules_overwritten() {
        let data = sample(12 * SYMBOL);
        let archive = pack(&data).unwrap();
        let capsule_count = archive.len() / CAPSULE;
        assert_eq!(capsule_count, 20);

        for seed in 1..=64_u32 {
            let mut damaged = archive.clone();
            let mut indices: Vec<_> = (0..capsule_count).collect();
            let mut state = seed;
            for position in 0..(capsule_count / 5) {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let selected = position + state as usize % (capsule_count - position);
                indices.swap(position, selected);
                let start = indices[position] * CAPSULE;
                for byte in &mut damaged[start..start + CAPSULE] {
                    *byte ^= 0xff;
                }
            }
            let recovered = unpack(&damaged).unwrap_or_else(|error| panic!("seed {seed}: {error}"));
            assert_eq!(recovered, data, "seed {seed}");
        }
    }

    #[test]
    fn rejects_twenty_percent_of_bytes_overwritten_across_all_capsules() {
        let data = sample(12 * SYMBOL);
        let mut archive = pack(&data).unwrap();
        // Change every fifth byte, touching all capsules while keeping the same byte loss rate.
        assert_eq!(archive.len() % 5, 0);
        for byte in archive.iter_mut().step_by(5) {
            *byte ^= 0xff;
        }
        assert_eq!(unpack(&archive).unwrap_err().kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn recovers_with_truncation_and_capsules_out_of_order() {
        let data = sample(10 * SYMBOL);
        let archive = pack(&data).unwrap();
        let mut reordered: Vec<u8> = archive
            .as_chunks::<CAPSULE>()
            .0
            .iter()
            .rev()
            .flatten()
            .copied()
            .collect();
        reordered.truncate(reordered.len() - CAPSULE - 17);
        assert_eq!(unpack(&reordered).unwrap(), data);
    }

    #[test]
    fn rejects_insufficient_capsules_and_mixed_archives() {
        let archive = pack(&sample(10 * SYMBOL)).unwrap();
        assert!(unpack(&archive[..CAPSULE]).is_err());
        let mut mixed = archive;
        mixed[..CAPSULE].copy_from_slice(&pack(b"another archive").unwrap()[..CAPSULE]);
        assert!(unpack(&mixed).is_err());
    }
}
