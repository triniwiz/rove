use base64::prelude::{Engine, BASE64_STANDARD};
use rove_core::VideoCodec;

use super::Config;
use crate::crypto::encrypt;
use crate::session::Keys;

const MTU: u32 = 1454;
const ROUND_TRIP: u32 = 3;

pub fn document(config: &Config, handshake: &[u8; 16]) -> String {
    let codec = match config.codec {
        VideoCodec::H264 => "avc",
        VideoCodec::H265 => "hevc",
    };
    let Config { width, height, fps, bitrate_kbps, .. } = config;
    let handshake = BASE64_STANDARD.encode(handshake);
    [
        r#"{"sessionId":"sessionId4321","streamResolutions":[{"resolution":{"width":"#.to_owned(),
        format!(r#"{width},"height":{height}}},"maxFps":{fps},"score":10}}],"network":{{"bwKbpsSent":"#),
        format!(r#"{bitrate_kbps},"bwLoss":0.001000,"mtu":{MTU},"rtt":{ROUND_TRIP},"ports":[53,2053]}},"#),
        r#""slotId":1,"appSpecification":{"minFps":30,"minBandwidth":0,"extTitleId":"ps3","version":1,"#
            .into(),
        r#""timeLimit":1,"startTimeout":100,"afkTimeout":100,"afkTimeoutDisconnect":100},"#.into(),
        r#""konan":{"ps3AccessToken":"accessToken","ps3RefreshToken":"refreshToken"},"#.into(),
        r#""requestGameSpecification":{"model":"bravia_tv","platform":"android","audioChannels":"5.1","#
            .into(),
        r#""language":"sp","acceptButton":"X","connectedControllers":["xinput","ds3","ds4"],"#.into(),
        r#""yuvCoefficient":"bt601","videoEncoderProfile":"hw4.1","audioEncoderProfile":"audio1","#.into(),
        r#""adaptiveStreamMode":"resize"},"userProfile":{"onlineId":"psnId","npId":"npId","region":"US","#
            .into(),
        format!(r#""languagesUsed":["en","jp"]}},"videoCodec":"{codec}","dynamicRange":"SDR","#),
        format!(r#""handshakeKey":"{handshake}"}}"#),
    ]
    .concat()
}

pub fn hide(document: String, keys: &Keys) -> String {
    let mut document = document.into_bytes();
    document.push(0);
    let mut stream = vec![0; document.len()];
    encrypt(&keys.key, keys.first_vector(), &mut stream);
    document.iter_mut().zip(stream).for_each(|(byte, key)| *byte ^= key);
    BASE64_STANDARD.encode(document)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_json_with_the_chosen_settings() {
        let config = Config { width: 1280, height: 720, fps: 30, bitrate_kbps: 9000, ..Config::default() };
        let json: serde_json::Value = serde_json::from_str(&document(&config, &[1; 16])).unwrap();
        let size = &json["streamResolutions"][0];
        assert_eq!((&size["resolution"]["height"], &size["maxFps"]), (&720.into(), &30.into()));
        assert_eq!(json["network"]["bwKbpsSent"], 9000);
        assert_eq!(json["videoCodec"], "avc");
        assert_eq!(json["handshakeKey"], "AQEBAQEBAQEBAQEBAQEBAQ==");
    }
}
