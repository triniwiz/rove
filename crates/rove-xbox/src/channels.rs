//! The JSON messages of the `message` and `control` data channels.

use serde_json::{json, Value};

use crate::util::uuid;

/// Label and protocol of each data channel, in the order they're created.
pub const MESSAGE: (&str, &str) = ("message", "messageV1");
pub const CONTROL: (&str, &str) = ("control", "controlV1");
pub const INPUT: (&str, &str) = ("input", "1.0");
pub const CHAT: (&str, &str) = ("chat", "chatV1");

/// A fixed key that every client sends. It isn't tied to an account.
const ACCESS_KEY: &str = "4BDB3609-C1F1-4195-9B37-FEFF45DA8B8E";

pub fn handshake() -> String {
    json!({ "type": "Handshake", "version": "messageV1", "id": uuid(), "cv": "0" }).to_string()
}

pub fn is_handshake_ack(message: &str) -> bool {
    serde_json::from_str::<Value>(message).is_ok_and(|m| m["type"] == "HandshakeAck")
}

/// Describes the client, once the console has acknowledged the handshake.
pub fn client_configuration(width: u32, height: u32) -> Vec<String> {
    let message = |target: &str, content: Value| {
        json!({
            "type": "Message",
            "content": content.to_string(),
            "id": uuid(),
            "target": target,
            "cv": "",
        })
        .to_string()
    };
    vec![
        // No system dialogs of our own, so the console draws them into the video.
        message("/streaming/systemUi/configuration", json!({ "version": [0, 2, 0], "systemUis": [] })),
        message("/streaming/properties/clientappinstallidchanged", json!({ "clientAppInstallId": uuid() })),
        message("/streaming/characteristics/orientationchanged", json!({ "orientation": 0 })),
        message("/streaming/characteristics/touchinputenabledchanged", json!({ "touchInputEnabled": false })),
        message("/streaming/characteristics/clientdevicecapabilities", json!({})),
        message(
            "/streaming/characteristics/dimensionschanged",
            json!({
                "horizontal": width,
                "vertical": height,
                "preferredWidth": width,
                "preferredHeight": height,
                "safeAreaLeft": 0,
                "safeAreaTop": 0,
                "safeAreaRight": width,
                "safeAreaBottom": height,
                "supportsCustomResolution": true,
            }),
        ),
    ]
}

pub fn authorization() -> String {
    json!({ "message": "authorizationRequest", "accessKey": ACCESS_KEY }).to_string()
}

pub fn gamepad_changed(index: u8, added: bool) -> String {
    json!({ "message": "gamepadChanged", "gamepadIndex": index, "wasAdded": added }).to_string()
}

pub fn keyframe_request() -> String {
    json!({ "message": "videoKeyframeRequested", "ifrRequested": true }).to_string()
}
