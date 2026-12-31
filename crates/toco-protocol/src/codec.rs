//! Bounded binary reader and writer for Minecraft 1.8.9 (protocol 47) wire primitives.

use crate::ProtocolError;

/// Default maximum UTF-8 string byte length accepted by protocol decoders (32767 * 4).
pub const MAX_STRING_BYTES: usize = 32_767 * 4;
/// Default maximum byte-array payload size accepted by protocol decoders (2 MiB).
pub const MAX_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;

/// 3D block coordinate encoded as a 64-bit packed Minecraft 1.8.9 Position (`x:26 | y:12 | z:26`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    /// Packs coordinates into the 1.8.9 64-bit Position wire layout.
    pub fn to_packed_1_8(self) -> i64 {
        let x = (i64::from(self.x) & 0x3FF_FFFF) << 38;
        let y = (i64::from(self.y) & 0xFFF) << 26;
        let z = i64::from(self.z) & 0x3FF_FFFF;
        x | y | z
    }

    /// Unpacks a 1.8.9 64-bit Position with proper two's-complement sign extension.
    pub fn from_packed_1_8(val: i64) -> Self {
        let x = (val >> 38) as i32;
        let y = ((val << 26) >> 52) as i32;
        let z = ((val << 38) >> 38) as i32;
        Self { x, y, z }
    }
}

/// Zero-copy bounded cursor over an incoming packet byte slice.
#[derive(Debug, Clone)]
pub struct PacketReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> PacketReader<'a> {
    pub const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub const fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub fn remaining_slice(&self) -> &'a [u8] {
        &self.buf[self.pos..]
    }

    pub fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], ProtocolError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(ProtocolError::UnexpectedEof)?;
        if end > self.buf.len() {
            return Err(ProtocolError::UnexpectedEof);
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    pub fn read_u8(&mut self) -> Result<u8, ProtocolError> {
        Ok(self.read_bytes(1)?[0])
    }

    pub fn read_i8(&mut self) -> Result<i8, ProtocolError> {
        Ok(self.read_u8()? as i8)
    }

    pub fn read_bool(&mut self) -> Result<bool, ProtocolError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(ProtocolError::InvalidBool(other)),
        }
    }

    pub fn read_i16(&mut self) -> Result<i16, ProtocolError> {
        let b = self.read_bytes(2)?;
        Ok(i16::from_be_bytes([b[0], b[1]]))
    }

    pub fn read_u16(&mut self) -> Result<u16, ProtocolError> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    pub fn read_i32(&mut self) -> Result<i32, ProtocolError> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_i64(&mut self) -> Result<i64, ProtocolError> {
        let b = self.read_bytes(8)?;
        Ok(i64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn read_f32(&mut self) -> Result<f32, ProtocolError> {
        let b = self.read_bytes(4)?;
        Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_f64(&mut self) -> Result<f64, ProtocolError> {
        let b = self.read_bytes(8)?;
        Ok(f64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn read_varint(&mut self) -> Result<i32, ProtocolError> {
        let (val, consumed) = decode_varint(self.remaining_slice())?;
        self.pos += consumed;
        Ok(val)
    }

    pub fn read_varlong(&mut self) -> Result<i64, ProtocolError> {
        let mut num_read = 0usize;
        let mut result = 0i64;
        loop {
            if num_read >= 10 {
                return Err(ProtocolError::VarLongTooLong);
            }
            let byte = self.read_u8()?;
            let value = i64::from(byte & 0x7F);
            result |= value << (7 * num_read);
            num_read += 1;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
        }
    }

    /// Reads a VarInt-length-prefixed UTF-8 string bounded by `max_bytes`.
    pub fn read_string(&mut self, max_bytes: usize) -> Result<String, ProtocolError> {
        let len_i32 = self.read_varint()?;
        if len_i32 < 0 {
            return Err(ProtocolError::NegativeLength(len_i32));
        }
        let len = len_i32 as usize;
        let effective_limit = max_bytes.min(MAX_STRING_BYTES);
        if len > effective_limit {
            return Err(ProtocolError::LengthExceedsLimit {
                actual: len,
                limit: effective_limit,
            });
        }
        let raw = self.read_bytes(len)?;
        let text = std::str::from_utf8(raw).map_err(|_| ProtocolError::InvalidUtf8)?;
        Ok(text.to_string())
    }

    /// Reads a VarInt-length-prefixed byte array bounded by `max_bytes`.
    pub fn read_prefixed_bytes(&mut self, max_bytes: usize) -> Result<Vec<u8>, ProtocolError> {
        let len_i32 = self.read_varint()?;
        if len_i32 < 0 {
            return Err(ProtocolError::NegativeLength(len_i32));
        }
        let len = len_i32 as usize;
        let effective_limit = max_bytes.min(MAX_PAYLOAD_BYTES);
        if len > effective_limit {
            return Err(ProtocolError::LengthExceedsLimit {
                actual: len,
                limit: effective_limit,
            });
        }
        Ok(self.read_bytes(len)?.to_vec())
    }

    /// Reads remaining unread bytes up to `max_bytes`.
    pub fn read_remaining_bounded(&mut self, max_bytes: usize) -> Result<Vec<u8>, ProtocolError> {
        let rem = self.remaining();
        let limit = max_bytes.min(MAX_PAYLOAD_BYTES);
        if rem > limit {
            return Err(ProtocolError::LengthExceedsLimit { actual: rem, limit });
        }
        Ok(self.read_bytes(rem)?.to_vec())
    }

    pub fn read_position(&mut self) -> Result<BlockPos, ProtocolError> {
        Ok(BlockPos::from_packed_1_8(self.read_i64()?))
    }
}

/// Growing byte buffer writer for outgoing Minecraft 1.8.9 packets.
#[derive(Debug, Default, Clone)]
pub struct PacketWriter {
    buf: Vec<u8>,
}

impl PacketWriter {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn write_i8(&mut self, v: i8) {
        self.buf.push(v as u8);
    }

    pub fn write_bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    pub fn write_i16(&mut self, v: i16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_varint(&mut self, v: i32) {
        encode_varint(v, &mut self.buf);
    }

    pub fn write_varlong(&mut self, v: i64) {
        let mut val = v as u64;
        loop {
            let mut temp = (val & 0x7F) as u8;
            val >>= 7;
            if val != 0 {
                temp |= 0x80;
            }
            self.buf.push(temp);
            if val == 0 {
                break;
            }
        }
    }

    pub fn write_string(&mut self, s: &str) -> Result<(), ProtocolError> {
        let len = s.len();
        if len > MAX_STRING_BYTES {
            return Err(ProtocolError::LengthExceedsLimit {
                actual: len,
                limit: MAX_STRING_BYTES,
            });
        }
        self.write_varint(len as i32);
        self.write_bytes(s.as_bytes());
        Ok(())
    }

    pub fn write_prefixed_bytes(&mut self, bytes: &[u8]) -> Result<(), ProtocolError> {
        let len = bytes.len();
        if len > MAX_PAYLOAD_BYTES {
            return Err(ProtocolError::LengthExceedsLimit {
                actual: len,
                limit: MAX_PAYLOAD_BYTES,
            });
        }
        self.write_varint(len as i32);
        self.write_bytes(bytes);
        Ok(())
    }

    pub fn write_position(&mut self, pos: BlockPos) {
        self.write_i64(pos.to_packed_1_8());
    }
}

/// Encodes a Minecraft VarInt (1 to 5 bytes) into `out`.
pub fn encode_varint(value: i32, out: &mut Vec<u8>) {
    let mut val = value as u32;
    loop {
        let mut temp = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            temp |= 0x80;
        }
        out.push(temp);
        if val == 0 {
            break;
        }
    }
}

/// Decodes a Minecraft VarInt from the beginning of `input`, returning `(value, bytes_read)`.
pub fn decode_varint(input: &[u8]) -> Result<(i32, usize), ProtocolError> {
    let mut num_read = 0usize;
    let mut result = 0i32;

    for &byte in input {
        if num_read >= 5 {
            return Err(ProtocolError::VarIntTooLong);
        }
        let value = i32::from(byte & 0x7F);
        result |= value << (7 * num_read);
        num_read += 1;

        if (byte & 0x80) == 0 {
            return Ok((result, num_read));
        }
    }

    Err(ProtocolError::UnexpectedEof)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_varlong_and_position_round_trip() {
        for sample in [0, 1, 47, 127, 128, 25565, i32::MAX, -1, i32::MIN] {
            let mut w = PacketWriter::default();
            w.write_varint(sample);
            let bytes = w.into_bytes();
            let mut r = PacketReader::new(&bytes);
            assert_eq!(r.read_varint(), Ok(sample));
            assert_eq!(r.remaining(), 0);
        }

        for sample in [0i64, 1, -1, i64::MAX, i64::MIN, 1_000_000_000_000] {
            let mut w = PacketWriter::default();
            w.write_varlong(sample);
            let bytes = w.into_bytes();
            let mut r = PacketReader::new(&bytes);
            assert_eq!(r.read_varlong(), Ok(sample));
        }

        let pos = BlockPos {
            x: -12345,
            y: 64,
            z: 98765,
        };
        assert_eq!(BlockPos::from_packed_1_8(pos.to_packed_1_8()), pos);
    }
}
