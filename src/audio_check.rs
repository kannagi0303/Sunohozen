//! Decode one packet at a time, without opening an audio output device.
use std::{fs::File, io, path::Path};
use symphonia::core::{
    codecs::{CODEC_TYPE_AAC, CODEC_TYPE_MP3, DecoderOptions},
    errors::Error,
    io::MediaSourceStream,
    probe::Hint,
};

pub(super) fn verify(path: &Path, cancelled: &impl Fn() -> bool) -> Result<(), Error> {
    let file = File::open(path)?;
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        hint.with_extension(&ext.to_ascii_lowercase());
    }
    let input = MediaSourceStream::new(Box::new(file), Default::default());
    let mut reader = symphonia::default::get_probe()
        .format(&hint, input, &Default::default(), &Default::default())?
        .format;
    let track = reader
        .default_track()
        .ok_or(Error::DecodeError("missing track"))?;
    let id = track.id;
    let params = &track.codec_params;
    // MP4 timelines may include AAC padding. MP3 duration may be estimated from bitrate, so equality would reject valid VBR.
    let expected = params
        .n_frames
        .filter(|&n| n > 0 && !matches!(params.codec, CODEC_TYPE_MP3 | CODEC_TYPE_AAC));
    let mut decoder =
        symphonia::default::get_codecs().make(params, &DecoderOptions { verify: true })?;
    let mut frames = 0u64;
    loop {
        if cancelled() {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        let packet = match reader.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        };
        if packet.track_id() != id {
            continue;
        }
        frames += decoder.decode(&packet)?.frames() as u64;
    }
    if frames == 0
        || expected.is_some_and(|n| n != frames)
        || decoder.finalize().verify_ok == Some(false)
    {
        return Err(Error::DecodeError("incomplete or inconsistent stream"));
    }
    Ok(())
}
