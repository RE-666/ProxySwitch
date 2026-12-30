use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FRAME_PREFIX: &str = "\x1ePSIPC1:";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum UiToDaemon {
    Ready,
    Request {
        id: u64,
        method: String,
        #[serde(default)]
        params: Value,
    },
    WindowClosed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DaemonToUi {
    Response {
        id: u64,
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        data: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    Event {
        event: String,
        payload: Value,
    },
    Control {
        action: String,
    },
}

pub fn encode_frame<T: Serialize>(msg: &T) -> Result<String, String> {
    let json = serde_json::to_string(msg).map_err(|e| format!("IPC 序列化失败: {}", e))?;
    Ok(format!("{}{}\n", FRAME_PREFIX, json))
}

pub fn decode_frame<T: for<'de> Deserialize<'de>>(line: &str) -> Option<T> {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    let body = trimmed.strip_prefix(FRAME_PREFIX)?;
    serde_json::from_str(body).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip_and_noise_tolerance() {
        let req = UiToDaemon::Request {
            id: 42,
            method: "apply_profile".to_string(),
            params: serde_json::json!({ "profileId": "clash-7890" }),
        };
        let encoded = encode_frame(&req).unwrap();
        let decoded: UiToDaemon = decode_frame(&encoded).unwrap();
        match decoded {
            UiToDaemon::Request { id, method, params } => {
                assert_eq!(id, 42);
                assert_eq!(method, "apply_profile");
                assert_eq!(params["profileId"], "clash-7890");
            }
            _ => panic!("unexpected variant"),
        }

        assert!(decode_frame::<UiToDaemon>("random third-party stdout noise\n").is_none());
        assert!(decode_frame::<DaemonToUi>("\x1ePSIPC1:{invalid json\n").is_none());
    }

    #[test]
    fn handles_large_snapshot_payload() {
        let big = "x".repeat(64 * 1024);
        let msg = DaemonToUi::Event {
            event: "state-updated".to_string(),
            payload: serde_json::json!({ "blob": big }),
        };
        let encoded = encode_frame(&msg).unwrap();
        let decoded: DaemonToUi = decode_frame(&encoded).unwrap();
        match decoded {
            DaemonToUi::Event { event, payload } => {
                assert_eq!(event, "state-updated");
                assert_eq!(payload["blob"].as_str().unwrap().len(), 64 * 1024);
            }
            _ => panic!("unexpected variant"),
        }
    }
}
