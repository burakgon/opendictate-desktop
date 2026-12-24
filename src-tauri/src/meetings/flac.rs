//! A small FLAC encoder (fixed predictors, Rice-coded residuals) for the audio that is kept with
//! a meeting: about half the size of a WAV file, and every web view can play it.

use std::io::{self, Read, Write};

const BLOCK: usize = 4096;
const MAX_ORDER: usize = 4;

#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    pending: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u64, bits: u32) {
        debug_assert!(bits <= 32);
        self.pending = (self.pending << bits) | (value & ((1u64 << bits) - 1));
        self.count += bits;
        while self.count >= 8 {
            self.count -= 8;
            self.bytes.push((self.pending >> self.count) as u8);
        }
    }

    fn unary(&mut self, mut zeros: u32) {
        while zeros >= 32 {
            self.put(0, 32);
            zeros -= 32;
        }
        self.put(1, zeros + 1);
    }

    fn align(&mut self) {
        if self.count > 0 {
            self.put(0, 8 - self.count);
        }
    }
}

fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |crc, b| (0..8).fold(crc ^ b, |c, _| if c & 0x80 != 0 { (c << 1) ^ 0x07 } else { c << 1 }))
}

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |crc, b| (0..8).fold(crc ^ (u16::from(*b) << 8), |c, _| if c & 0x8000 != 0 { (c << 1) ^ 0x8005 } else { c << 1 }))
}

/// The frame number in the extended UTF-8 FLAC uses.
fn put_number(bits: &mut Bits, n: u32) {
    if n < 0x80 {
        return bits.put(u64::from(n), 8);
    }
    let extra = (1..6).find(|e| n < 1 << (5 * e + 6)).unwrap_or(6);
    let lead = (0xFFu32 << (7 - extra) & 0xFF) | (n >> (6 * extra));
    bits.put(u64::from(lead & 0xFF), 8);
    for i in (0..extra).rev() {
        bits.put(u64::from(0x80 | (n >> (6 * i) & 0x3F)), 8);
    }
}

fn residual(samples: &[i16], order: usize) -> Vec<i32> {
    let s = |i: usize| i32::from(samples[i]);
    (order..samples.len())
        .map(|i| match order {
            0 => s(i),
            1 => s(i) - s(i - 1),
            2 => s(i) - 2 * s(i - 1) + s(i - 2),
            3 => s(i) - 3 * s(i - 1) + 3 * s(i - 2) - s(i - 3),
            _ => s(i) - 4 * s(i - 1) + 6 * s(i - 2) - 4 * s(i - 3) + s(i - 4),
        })
        .collect()
}

fn zigzag(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}

/// The best Rice parameter for `values`, and how many bits they take with it.
fn rice(values: &[i32]) -> (u32, u64) {
    let sum: u64 = values.iter().map(|v| u64::from(zigzag(*v))).sum();
    let guess = (sum / values.len().max(1) as u64).max(1).ilog2();
    (guess.saturating_sub(1)..=guess + 1)
        .map(|k| k.min(14))
        .map(|k| (k, values.iter().map(|v| u64::from(zigzag(*v) >> k) + 1 + u64::from(k)).sum()))
        .min_by_key(|(_, bits)| *bits)
        .unwrap_or((0, 0))
}

fn frame(samples: &[i16], number: u32, rate_code: u64) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.put(0b1111_1111_1111_1000, 16);
    let full = samples.len() == BLOCK;
    bits.put(if full { 0b1100 } else { 0b0111 }, 4);
    bits.put(rate_code, 4);
    bits.put(0b0000_1000, 8); // mono (0000), 16 bits per sample (100), and a zero
    put_number(&mut bits, number);
    if !full {
        bits.put(samples.len() as u64 - 1, 16);
    }
    let crc = crc8(&bits.bytes);
    bits.put(u64::from(crc), 8);

    let (order, rest) = (0..=MAX_ORDER.min(samples.len() - 1))
        .map(|o| (o, residual(samples, o)))
        .min_by_key(|(_, r)| r.iter().map(|v| u64::from(v.unsigned_abs())).sum::<u64>())
        .expect("order 0 always works");
    bits.put(0b0001_0000 | (order as u64) << 1, 8);
    for s in &samples[..order] {
        bits.put(*s as u16 as u64, 16);
    }
    // Loud and quiet passages get parameters of their own.
    let partitions = if full { 4u32 } else { 0 };
    bits.put(0b00, 2);
    bits.put(u64::from(partitions), 4);
    let size = samples.len() >> partitions;
    let mut rest = rest.as_slice();
    for p in 0..1usize << partitions {
        let (part, tail) = rest.split_at(if p == 0 { size - order } else { size });
        rest = tail;
        let (k, _) = rice(part);
        bits.put(u64::from(k), 4);
        for v in part {
            let z = zigzag(*v);
            bits.unary(z >> k);
            bits.put(u64::from(z), k);
        }
    }
    bits.align();
    let crc = crc16(&bits.bytes);
    bits.put(u64::from(crc), 16);
    bits.bytes
}

/// Reads until `buf` is full or the input ends.
fn fill(input: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match input.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

/// Encodes 16 kHz mono 16-bit little-endian PCM. `total` is the number of samples in it.
pub fn encode(mut pcm: impl Read, total: u64, mut out: impl Write) -> io::Result<()> {
    let rate = u64::from(crate::audio::TARGET_RATE);
    let mut head = Bits::default();
    head.bytes.extend(b"fLaC");
    head.put(0x80, 8); // the only metadata block: STREAMINFO
    head.put(34, 24);
    head.put(BLOCK as u64, 16);
    head.put(BLOCK as u64, 16);
    head.put(0, 24);
    head.put(0, 24);
    head.put(rate, 20);
    head.put(0, 3); // mono
    head.put(15, 5); // 16 bits
    head.put(total >> 32, 4);
    head.put(total & 0xFFFF_FFFF, 32);
    head.bytes.extend([0; 16]); // no checksum of the audio
    out.write_all(&head.bytes)?;
    let mut buf = vec![0u8; BLOCK * 2];
    let mut number = 0;
    loop {
        let n = fill(&mut pcm, &mut buf)? / 2;
        if n == 0 {
            return out.flush();
        }
        let samples: Vec<i16> = buf[..n * 2].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        out.write_all(&frame(&samples, number, 0b0101))?;
        number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(samples: &[i16]) -> Vec<u8> {
        let pcm: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut out = Vec::new();
        encode(pcm.as_slice(), samples.len() as u64, &mut out).unwrap();
        let mut reader = claxon::FlacReader::new(out.as_slice()).unwrap();
        assert_eq!(reader.streaminfo().sample_rate, 16_000);
        let back: Vec<i16> = reader.samples().map(|s| s.unwrap() as i16).collect();
        assert_eq!(back, samples);
        out
    }

    #[test]
    fn decodes_to_the_same_samples() {
        let voice: Vec<i16> = crate::meetings::speech::tests::voice(3.3, 0.4, 130.0).iter().map(|v| (v * 32_000.0) as i16).collect();
        let size = roundtrip(&voice).len();
        assert!(size < voice.len() * 2 * 8 / 10, "{size}");
        roundtrip(&vec![0; 10_000]);
        roundtrip(&[1, -1, i16::MAX, i16::MIN, 0]);
        roundtrip(&[42]);
        roundtrip(&(0..BLOCK * 3).map(|i| if i % 2 == 0 { i16::MAX } else { i16::MIN }).collect::<Vec<_>>());
        roundtrip(&[]);
    }

    #[test]
    fn writes_long_frame_numbers() {
        for n in [0, 0x7F, 0x80, 0x7FF, 0x800, 0xFFFF, 0x1_0000] {
            let mut bits = Bits::default();
            put_number(&mut bits, n);
            assert_eq!(bits.bytes, char::from_u32(n).unwrap_or(' ').to_string().into_bytes(), "{n:x}");
        }
    }
}
