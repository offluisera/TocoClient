//! Framed Minecraft TCP transport supporting optional zlib compression and AES-128/CFB8 encryption.
//!
//! Enforces hard upper bounds on both wire frame size and decompressed payload size (`MAX_PACKET_BYTES`).

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use toco_protocol::{decode_varint, encode_varint};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::crypto::Aes128Cfb8Pair;
use crate::{MAX_PACKET_BYTES, NetError};

/// Framed asynchronous Minecraft 1.8.9 packet stream.
pub struct MinecraftStream {
    tcp: TcpStream,
    cipher: Option<Aes128Cfb8Pair>,
    compression_threshold: Option<usize>,
}

impl MinecraftStream {
    pub fn new(tcp: TcpStream) -> Self {
        let _ = tcp.set_nodelay(true);
        Self {
            tcp,
            cipher: None,
            compression_threshold: None,
        }
    }

    /// Enables AES-128/CFB8 encryption for all subsequent reads and writes.
    pub fn enable_encryption(&mut self, shared_secret: &[u8; 16]) {
        self.cipher = Some(Aes128Cfb8Pair::new(shared_secret));
    }

    /// Updates zlib packet compression (`threshold < 0` disables compression per Protocol 47).
    pub fn set_compression_threshold(&mut self, threshold: i32) {
        if threshold < 0 {
            self.compression_threshold = None;
        } else {
            self.compression_threshold = Some(threshold as usize);
        }
    }

    pub fn compression_threshold(&self) -> Option<usize> {
        self.compression_threshold
    }

    /// Reads one complete framed packet payload (`packet_id || fields`), decrypting and decompressing safely.
    pub async fn read_packet(&mut self) -> Result<Vec<u8>, NetError> {
        let frame_len_i32 = self.read_framed_varint().await?;
        if frame_len_i32 <= 0 {
            return Err(NetError::InvalidFrameLength(frame_len_i32));
        }
        let frame_len = frame_len_i32 as usize;
        if frame_len > MAX_PACKET_BYTES {
            return Err(NetError::PacketTooLarge {
                size: frame_len,
                limit: MAX_PACKET_BYTES,
            });
        }

        let mut frame = vec![0u8; frame_len];
        self.read_exact_decrypted(&mut frame).await?;

        let Some(_threshold) = self.compression_threshold else {
            return Ok(frame);
        };

        let (data_len_i32, consumed) = decode_varint(&frame)?;
        if data_len_i32 < 0 {
            return Err(NetError::InvalidFrameLength(data_len_i32));
        }
        let data_len = data_len_i32 as usize;
        let remainder = &frame[consumed..];

        if data_len == 0 {
            return Ok(remainder.to_vec());
        }
        if data_len > MAX_PACKET_BYTES {
            return Err(NetError::PacketTooLarge {
                size: data_len,
                limit: MAX_PACKET_BYTES,
            });
        }

        // Guard against zip bombs with `.take(MAX_PACKET_BYTES + 1)`
        let mut decoder = ZlibDecoder::new(remainder).take(MAX_PACKET_BYTES as u64 + 1);
        let mut inflated = Vec::with_capacity(data_len.min(64 * 1024));
        decoder
            .read_to_end(&mut inflated)
            .map_err(|err| NetError::Compression(err.to_string()))?;

        if inflated.len() > MAX_PACKET_BYTES {
            return Err(NetError::PacketTooLarge {
                size: inflated.len(),
                limit: MAX_PACKET_BYTES,
            });
        }
        if inflated.len() != data_len {
            return Err(NetError::Compression(format!(
                "decompressed length mismatch: expected {data_len}, got {}",
                inflated.len()
            )));
        }
        Ok(inflated)
    }

    /// Writes one complete framed packet payload (`packet_id || fields`), compressing and encrypting if active.
    pub async fn write_packet(&mut self, payload: &[u8]) -> Result<(), NetError> {
        if payload.len() > MAX_PACKET_BYTES {
            return Err(NetError::PacketTooLarge {
                size: payload.len(),
                limit: MAX_PACKET_BYTES,
            });
        }

        let body = if let Some(threshold) = self.compression_threshold {
            let mut framed_body = Vec::with_capacity(payload.len() + 8);
            if payload.len() >= threshold {
                encode_varint(payload.len() as i32, &mut framed_body);
                let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
                encoder
                    .write_all(payload)
                    .map_err(|err| NetError::Compression(err.to_string()))?;
                let compressed = encoder
                    .finish()
                    .map_err(|err| NetError::Compression(err.to_string()))?;
                framed_body.extend_from_slice(&compressed);
            } else {
                encode_varint(0, &mut framed_body);
                framed_body.extend_from_slice(payload);
            }
            framed_body
        } else {
            payload.to_vec()
        };

        if body.len() > MAX_PACKET_BYTES {
            return Err(NetError::PacketTooLarge {
                size: body.len(),
                limit: MAX_PACKET_BYTES,
            });
        }

        let mut wire = Vec::with_capacity(body.len() + 5);
        encode_varint(body.len() as i32, &mut wire);
        wire.extend_from_slice(&body);

        if let Some(cipher) = &mut self.cipher {
            cipher.encrypt_in_place(&mut wire);
        }

        self.tcp.write_all(&wire).await?;
        self.tcp.flush().await?;
        Ok(())
    }

    async fn read_framed_varint(&mut self) -> Result<i32, NetError> {
        let mut num_read = 0usize;
        let mut result = 0i32;

        loop {
            if num_read >= 5 {
                return Err(NetError::Protocol(
                    toco_protocol::ProtocolError::VarIntTooLong,
                ));
            }
            let mut byte = [0u8; 1];
            self.read_exact_decrypted(&mut byte).await?;
            let value = i32::from(byte[0] & 0x7F);
            result |= value << (7 * num_read);
            num_read += 1;

            if (byte[0] & 0x80) == 0 {
                return Ok(result);
            }
        }
    }

    async fn read_exact_decrypted(&mut self, buf: &mut [u8]) -> Result<(), NetError> {
        self.tcp.read_exact(buf).await?;
        if let Some(cipher) = &mut self.cipher {
            cipher.decrypt_in_place(buf);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn framed_stream_round_trips_compressed_and_encrypted_packets() {
        let listener = TcpListener::bind("127.0.0.1:0").await;
        assert!(listener.is_ok());
        let Ok(listener) = listener else {
            return;
        };
        let addr = listener.local_addr().ok();
        assert!(addr.is_some());
        let Some(addr) = addr else {
            return;
        };

        let secret = [0x7Bu8; 16];
        let server_task = tokio::spawn(async move {
            let Ok((sock, _)) = listener.accept().await else {
                return;
            };
            let mut srv = MinecraftStream::new(sock);
            srv.enable_encryption(&secret);
            srv.set_compression_threshold(32);

            if let Ok(pkt) = srv.read_packet().await {
                let _ = srv.write_packet(&pkt).await;
            }
            if let Ok(pkt) = srv.read_packet().await {
                let _ = srv.write_packet(&pkt).await;
            }
        });

        let tcp = TcpStream::connect(addr).await;
        assert!(tcp.is_ok());
        if let Ok(sock) = tcp {
            let mut cli = MinecraftStream::new(sock);
            cli.enable_encryption(&secret);
            cli.set_compression_threshold(32);

            // Below threshold (uncompressed)
            let small = b"short-pkt".to_vec();
            assert!(cli.write_packet(&small).await.is_ok());
            assert_eq!(cli.read_packet().await.ok(), Some(small));

            // Above threshold (zlib compressed + AES/CFB8 encrypted)
            let large = b"toco-compressed-payload-".repeat(20);
            assert!(cli.write_packet(&large).await.is_ok());
            assert_eq!(cli.read_packet().await.ok(), Some(large));
        }

        let _ = server_task.await;
    }
}
