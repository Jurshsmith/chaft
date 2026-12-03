use std::time::Duration;

use chaft_net::NetError;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::timeout,
};

use crate::*;

pub(crate) async fn read_frame<S>(stream: &mut S) -> Result<Vec<u8>, NetError>
where
    S: AsyncRead + Unpin,
{
    read_frame_with_timeout(stream, FRAME_IO_TIMEOUT).await
}

pub(crate) const FRAME_INITIAL_ALLOC_CAP: usize = 64 * 1024;

pub(crate) async fn read_frame_with_timeout<S>(
    stream: &mut S,
    timeout_duration: Duration,
) -> Result<Vec<u8>, NetError>
where
    S: AsyncRead + Unpin,
{
    let mut len_buf = [0u8; 4];
    let mut len_read = 0usize;
    timeout(timeout_duration, async {
        while len_read < 4 {
            let read = stream.read(&mut len_buf[len_read..]).await?;
            if read == 0 {
                return Err(if len_read == 0 {
                    std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "early eof")
                } else {
                    std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "truncated sync frame length header",
                    )
                });
            }
            len_read += read;
        }
        Ok::<(), std::io::Error>(())
    })
    .await
    .map_err(|_| frame_timeout_error("length read", timeout_duration))??;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > MAX_FRAME_LEN {
        return Err(NetError::Protocol(format!(
            "frame length {len} exceeds max {MAX_FRAME_LEN}"
        )));
    }
    let mut bytes = Vec::with_capacity(len.min(FRAME_INITIAL_ALLOC_CAP));
    let mut chunk = [0u8; 16 * 1024];
    timeout(timeout_duration, async {
        while bytes.len() < len {
            let remaining = len - bytes.len();
            let to_read = remaining.min(chunk.len());
            let read = stream.read(&mut chunk[..to_read]).await?;
            if read == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "unexpected EOF while reading sync frame body",
                ));
            }
            bytes.extend_from_slice(&chunk[..read]);
        }
        Ok::<(), std::io::Error>(())
    })
    .await
    .map_err(|_| frame_timeout_error("body read", timeout_duration))??;
    Ok(bytes)
}

pub(crate) async fn write_frame<S>(stream: &mut S, bytes: &[u8]) -> Result<(), NetError>
where
    S: AsyncWrite + Unpin,
{
    write_frame_with_timeout(stream, bytes, FRAME_IO_TIMEOUT).await
}

pub(crate) async fn write_frame_with_timeout<S>(
    stream: &mut S,
    bytes: &[u8],
    timeout_duration: Duration,
) -> Result<(), NetError>
where
    S: AsyncWrite + Unpin,
{
    if bytes.len() > MAX_FRAME_LEN {
        return Err(NetError::Protocol(format!(
            "frame length {} exceeds max {}",
            bytes.len(),
            MAX_FRAME_LEN
        )));
    }
    timeout(timeout_duration, stream.write_u32(bytes.len() as u32))
        .await
        .map_err(|_| frame_timeout_error("length write", timeout_duration))??;
    timeout(timeout_duration, stream.write_all(bytes))
        .await
        .map_err(|_| frame_timeout_error("body write", timeout_duration))??;
    Ok(())
}

pub(crate) fn frame_timeout_error(operation: &str, timeout_duration: Duration) -> NetError {
    NetError::Protocol(format!(
        "sync frame {operation} timed out after {} ms",
        timeout_duration.as_millis()
    ))
}

pub(crate) fn response_error(error: Option<String>) -> Result<(), NetError> {
    match error {
        Some(error) if error.len() > MAX_SYNC_RESPONSE_ERROR_BYTES => {
            Err(NetError::Protocol(format!(
                "peer error message length {} exceeds max {}",
                error.len(),
                MAX_SYNC_RESPONSE_ERROR_BYTES
            )))
        }
        Some(error) => Err(NetError::Protocol(error)),
        None => Ok(()),
    }
}
