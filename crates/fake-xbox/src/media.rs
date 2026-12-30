use std::path::Path;
use std::process::Command;

/// Encoded media to stream in a loop: and 20 ms Opus packets.
pub struct Clip {
    /// Pictures a second.
    pub fps: u32,
    pub video: Vec<Vec<u8>>,
    pub audio: Vec<Vec<u8>>,
}

impl Clip {
    /// Makes a moving test picture and a quiet tone of `size`, such as
    /// `1280x720`, with ffmpeg, which must be on the `PATH`.
    pub fn test_pattern(dir: &Path, size: &str, fps: u32) -> Result<Self, String> {
        let video = dir.join("fake-xbox.h264");
        let picture = format!("testsrc2=size={size}:rate={fps},format=yuv420p");
        // An access unit delimiter before each picture, to split on, and a keyframe every second.
        let x264 = format!("aud=1:keyint={fps}:scenecut=0:bframes=0:repeat-headers=1");
        ffmpeg(
            &[
                "-f",
                "lavfi",
                "-i",
                &picture,
                "-t",
                "10",
                "-c:v",
                "libx264",
                "-profile:v",
                "main",
                "-preset",
                "veryfast",
                "-tune",
                "zerolatency",
                "-b:v",
                "8M",
                "-x264-params",
                &x264,
                "-f",
                "h264",
            ],
            &video,
        )?;
        Self::load(dir, &video, fps)
    }

    /// Replays H.264 video saved by `rove xbox stream`, with the same tone.
    pub fn recording(dir: &Path, file: &Path, fps: u32) -> Result<Self, String> {
        let video = dir.join("fake-xbox.h264");
        let file = file.to_str().ok_or("the file name isn't UTF-8")?;
        ffmpeg(&["-i", file, "-c", "copy", "-bsf:v", "h264_metadata=aud=insert", "-f", "h264"], &video)?;
        Self::load(dir, &video, fps)
    }

    fn load(dir: &Path, video: &Path, fps: u32) -> Result<Self, String> {
        let audio = dir.join("fake-xbox.opus");
        let tone = "sine=frequency=330:sample_rate=48000,volume=0.2";
        ffmpeg(
            &[
                "-f",
                "lavfi",
                "-i",
                tone,
                "-t",
                "10",
                "-ac",
                "2",
                "-c:a",
                "libopus",
                "-frame_duration",
                "20",
                "-f",
                "ogg",
            ],
            &audio,
        )?;
        let read = |p: &Path| std::fs::read(p).map_err(|e| e.to_string());
        let clip = Self { fps, video: pictures(&read(video)?), audio: ogg_packets(&read(&audio)?) };
        if clip.video.is_empty() {
            Err("no pictures in the clip".into())
        } else {
            Ok(clip)
        }
    }
}

fn ffmpeg(args: &[&str], out: &Path) -> Result<(), String> {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .arg(out)
        .status()
        .map_err(|e| format!("couldn't run ffmpeg: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("ffmpeg: {status}"))
    }
}

/// Splits an Annex B stream before each access unit delimiter (NAL type 9).
fn pictures(stream: &[u8]) -> Vec<Vec<u8>> {
    let mut starts: Vec<usize> =
        (0..stream.len().saturating_sub(4)).filter(|&i| stream[i..i + 5] == [0, 0, 0, 1, 9]).collect();
    starts.push(stream.len());
    starts.windows(2).map(|w| stream[w[0]..w[1]].to_vec()).collect()
}

/// The packets of an Ogg file, without the two Opus header packets.
fn ogg_packets(mut file: &[u8]) -> Vec<Vec<u8>> {
    let (mut packets, mut packet) = (Vec::new(), Vec::new());
    while file.len() > 27 && file.starts_with(b"OggS") {
        let segments = file[26] as usize;
        let (sizes, mut body) = file[27..].split_at(segments);
        for &size in sizes {
            let (part, rest) = body.split_at(size as usize);
            packet.extend_from_slice(part);
            body = rest;
            // A packet goes on for as long as its segments are full.
            if size < 255 {
                packets.push(std::mem::take(&mut packet));
            }
        }
        file = body;
    }
    packets.into_iter().skip(2).collect()
}
