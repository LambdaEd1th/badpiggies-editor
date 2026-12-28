use wasm_bindgen::JsValue;
use web_sys::{Blob, Url};

pub fn object_url(bytes: &[u8]) -> Result<String, String> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let blob = Blob::new_with_u8_array_sequence(&parts).map_err(js_error)?;
    Url::create_object_url_with_blob(&blob).map_err(js_error)
}

// The host channel takes JSON. Share a blob URL, not a second encoded copy
// of a potentially large Unity file.
pub async fn download(name: String, bytes: Vec<u8>) -> Result<(), String> {
    let url = object_url(&bytes)?;
    drop(bytes);
    let result = nsh_core::element::host_call(
        "files.download",
        serde_json::json!({ "name": name, "url": url }),
    )
    .await;
    if let Err(error) = result {
        let _ = Url::revoke_object_url(&url);
        return Err(error.to_string());
    }
    Ok(())
}

fn js_error(value: JsValue) -> String {
    format!("{value:?}")
}
