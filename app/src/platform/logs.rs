//! The panel reads the native runner's file or the Web player's onLog stream.
#[derive(Clone, Default, PartialEq, serde::Deserialize)]
pub struct Snapshot {
    pub revision: u64,
    pub text: String,
}

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{available, clear, install, read};

#[cfg(target_arch = "wasm32")]
pub fn available() -> bool {
    true
}

#[cfg(target_arch = "wasm32")]
pub async fn read(since: Option<u64>) -> Result<Option<Snapshot>, String> {
    request("logs.read", since.into()).await
}

#[cfg(target_arch = "wasm32")]
pub async fn clear() -> Result<Snapshot, String> {
    request("logs.clear", serde_json::Value::Null).await
}

#[cfg(target_arch = "wasm32")]
async fn request<T: serde::de::DeserializeOwned>(
    name: &str,
    args: serde_json::Value,
) -> Result<T, String> {
    let reply = nsh_core::element::host_call(name, args)
        .await
        .map_err(|e| e.to_string())?;
    serde_json::from_value(reply).map_err(|e| e.to_string())
}
