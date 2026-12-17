//! Stream PCM into FLAC frames, then independently decode before publishing.
use claxon::FlacReader;
use flacenc::{
    bitsink::ByteSink,
    component::{BitRepr, Stream},
    config::Encoder,
    encode_fixed_size_frame,
    error::Verify,
    source::{Context, Fill, FrameBuf},
};
use hound::{SampleFormat, WavReader};
use std::{
    fs::File,
    io::{BufWriter, Seek, Write},
    path::Path,
};
use tempfile::NamedTempFile;

const BLOCK: usize = 4096;
const ENCODE: &str = "無法無損編碼此 WAV";
const WRITE: &str = "FLAC 寫入失敗，請確認可用空間";
const VERIFY: &str = "FLAC 與原始 WAV 不一致，已中止保存";

fn encode(wav: &Path, file: &mut File) -> Result<(), &'static str> {
    let mut reader = WavReader::open(wav).map_err(|_| "無法讀取 WAV 格式")?;
    let spec = reader.spec();
    if reader.duration() == 0 || spec.sample_rate == 0 {
        return Err("WAV 缺少有效音訊");
    }
    if spec.sample_format != SampleFormat::Int || !matches!(spec.bits_per_sample, 8 | 16 | 24) {
        return Err("僅支援 8、16、24 位元整數 PCM WAV，不會降低位元深度");
    }

    let channels = usize::from(spec.channels);
    let depth = usize::from(spec.bits_per_sample);
    let mut stream = Stream::new(spec.sample_rate as usize, channels, depth).map_err(|_| ENCODE)?;
    let config = Encoder::default().into_verified().map_err(|_| ENCODE)?;
    let mut input = (
        FrameBuf::with_size(channels, BLOCK).map_err(|_| ENCODE)?,
        Context::new(depth, channels),
    );
    let mut output = BufWriter::new(file);
    let mut bytes = ByteSink::new();
    // Reserve the exact STREAMINFO size. Only the header stays in Stream.
    stream.write(&mut bytes).map_err(|_| ENCODE)?;
    output.write_all(bytes.as_slice()).map_err(|_| WRITE)?;

    let mut pcm = Vec::with_capacity(BLOCK * channels);
    let mut samples = reader.samples::<i32>();
    for number in 0.. {
        pcm.clear();
        for sample in samples.by_ref().take(BLOCK * channels) {
            pcm.push(sample.map_err(|_| "WAV 音訊不完整")?);
        }
        if pcm.is_empty() {
            break;
        }
        if pcm.len() % channels != 0 {
            return Err("WAV 聲道資料不完整");
        }
        input.fill_interleaved(&pcm).map_err(|_| ENCODE)?;
        let frame = encode_fixed_size_frame(&config, &input.0, number, stream.stream_info())
            .map_err(|_| ENCODE)?;
        bytes.clear();
        frame.write(&mut bytes).map_err(|_| ENCODE)?;
        output.write_all(bytes.as_slice()).map_err(|_| WRITE)?;
        stream.stream_info_mut().update_frame_info(&frame);
    }
    // With fixed blocks, the shorter final frame is excluded from block size bounds.
    let info = stream.stream_info_mut();
    info.set_block_sizes(BLOCK, BLOCK).map_err(|_| ENCODE)?;
    info.set_md5_digest(&input.1.md5_digest());
    bytes.clear();
    stream.write(&mut bytes).map_err(|_| ENCODE)?;
    output.rewind().map_err(|_| WRITE)?;
    output
        .write_all(bytes.as_slice())
        .and_then(|_| output.flush())
        .map_err(|_| WRITE)
}

fn verify(wav: &Path, flac: &Path) -> Result<(), &'static str> {
    let mut source = WavReader::open(wav).map_err(|_| VERIFY)?;
    let mut decoded = FlacReader::open(flac).map_err(|_| VERIFY)?;
    let spec = source.spec();
    let info = decoded.streaminfo();
    if info.channels != u32::from(spec.channels)
        || info.sample_rate != spec.sample_rate
        || info.bits_per_sample != u32::from(spec.bits_per_sample)
        || info.samples != Some(u64::from(source.duration()))
    {
        return Err(VERIFY);
    }
    let mut actual = decoded.samples();
    for expected in source.samples::<i32>() {
        if actual.next().ok_or(VERIFY)?.map_err(|_| VERIFY)? != expected.map_err(|_| VERIFY)? {
            return Err(VERIFY);
        }
    }
    if actual.next().is_some() {
        return Err(VERIFY);
    }
    Ok(())
}

pub(super) fn convert(wav: &Path, target: &Path, progress: &impl Fn(String)) -> Result<(), String> {
    let mut tmp = NamedTempFile::new_in(target.parent().ok_or("找不到音訊資料夾")?)
        .map_err(|_| "無法建立轉檔暫存")?;
    encode(wav, tmp.as_file_mut())?;
    progress("驗證中".into());
    verify(wav, tmp.path())?;
    tmp.as_file().sync_all().map_err(|_| WRITE)?;
    tmp.persist_noclobber(target)
        .map_err(|_| "無法保存 FLAC，既有檔案保留")?;
    Ok(())
}
