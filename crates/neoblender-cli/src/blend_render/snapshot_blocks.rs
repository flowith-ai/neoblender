//! Bound both sides of each compressed block. Recheck the decoded stream
//! against its normal content digest before handing it to the renderer.
use super::{ensure, plain, CHUNK};
use lz4_flex::block;
use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

pub(super) fn pack(src: &Path, dst: &Path, buf: &mut [u8]) -> io::Result<()> {
    let mut remaining = plain(src)?;
    let mut input = File::open(src)?;
    let mut output = File::create_new(dst)?;
    let mut encoded = vec![0; block::get_maximum_output_size(CHUNK)];
    while remaining > 0 {
        let n = remaining.min(CHUNK as u64) as usize;
        input.read_exact(&mut buf[..n])?;
        let len = block::compress_into(&buf[..n], &mut encoded).map_err(io::Error::other)?;
        if len < n {
            output.write_all(&(len as u32).to_le_bytes())?;
            output.write_all(&encoded[..len])?;
        } else {
            output.write_all(&0u32.to_le_bytes())?;
            output.write_all(&buf[..n])?;
        }
        remaining -= n as u64;
    }
    ensure(input.read(&mut [0])? == 0)
}

pub(super) fn unpack(src: &Path, dst: &Path, mut remaining: u64, buf: &mut [u8]) -> io::Result<()> {
    let mut input = File::open(src)?;
    let mut output = File::create_new(dst)?;
    let mut encoded = vec![0; CHUNK];
    while remaining > 0 {
        let n = remaining.min(CHUNK as u64) as usize;
        let mut header = [0u8; 4];
        input.read_exact(&mut header)?;
        let len = u32::from_le_bytes(header) as usize;
        ensure(len < n)?;
        if len == 0 {
            input.read_exact(&mut buf[..n])?;
        } else {
            input.read_exact(&mut encoded[..len])?;
            let written = block::decompress_into(&encoded[..len], &mut buf[..n]).map_err(io::Error::other)?;
            ensure(written == n)?;
        }
        output.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    ensure(input.read(&mut [0])? == 0)
}
