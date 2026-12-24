//! "ChipCAM": hands the open SolidCraft design to ChipCAM, as it is right now.
//!
//! The plugin is sandboxed (no network, no processes) and runs on a scratch copy of the session,
//! so it cannot save the design's own file for the user. Instead it writes a copy of the current
//! design, unsaved changes included, into the one folder it may write (grant "handoff", CAM
//! Studio's handoff folder) with `file.save` to `grant:handoff/...`. Saving to another path only
//! changes the scratch copy, which is thrown away, so the open design keeps its own file and its
//! unsaved state. The request file chipcam.json names both the design and the copy; ChipCAM
//! reads the copy but keeps the design's own path for its name and its <design>.cam.json.

wit_bindgen::generate!({ world: "chipcam", path: "wit" });

use craft::plugin::commands;
use craft::plugin::files;
use craft::plugin::log::{self, Level};
use craft::plugin::types::{FieldFailure, PluginError};
use serde_json::{json, Value};

const GRANT: &str = "handoff";
const REQUEST: &str = "chipcam.json";
const SNAPSHOT: &str = "chipcam-live.sc";

fn bad(field: &str, reason: &str) -> PluginError {
    PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.into() })
}

fn send() -> Result<Value, PluginError> {
    let reply = commands::run("doc.info", "{}")?;
    let info: Value = serde_json::from_str(&reply).map_err(|e| bad("doc.info", &format!("reply is not JSON: {e}")))?;
    let path = info.get("path").and_then(Value::as_str).unwrap_or("").to_string();
    if !path.is_empty() && !path.to_ascii_lowercase().ends_with(".sc") {
        return Err(bad("design", "ChipCAM opens SolidCraft .sc designs; this one is saved as something else."));
    }
    let unsaved = info.get("unsaved").and_then(Value::as_bool).unwrap_or(false);

    // Current state, saved changes or not, as a copy in the handoff folder.
    let snapshot = match commands::run("file.save", &json!({ "path": format!("grant:{GRANT}/{SNAPSHOT}") }).to_string()) {
        Ok(_) => Some(SNAPSHOT),
        Err(e) => {
            log::log(Level::Warn, &format!("could not write the current design copy: {e:?}"));
            None
        }
    };
    if snapshot.is_none() && path.is_empty() {
        return Err(bad("design", "Couldn't hand the design to ChipCAM. Save it first (Ctrl+S) and try again."));
    }
    let request = json!({
        "design": path,
        "snapshot": snapshot,
        "unsaved": unsaved,
        "from": "SolidCraft ChipCAM 0.6.0",
        "document_id": info.get("document_id").cloned().unwrap_or(Value::Null),
        "modified_ns": info.get("disk").and_then(|d| d.get("modified_ns")).cloned().unwrap_or(Value::Null),
    });
    files::write_file(GRANT, REQUEST, request.to_string().as_bytes())?;
    log::log(Level::Info, &format!("sent {path} to ChipCAM (current copy: {})", snapshot.is_some()));
    let note = match (snapshot.is_some(), path.is_empty(), unsaved) {
        (true, _, _) => "Sent to ChipCAM with your latest changes. Your design file was not saved.",
        (false, _, true) => "Sent to ChipCAM, but the current copy couldn't be written; ChipCAM uses the saved file, without your unsaved changes.",
        (false, _, false) => "Sent to ChipCAM (from the saved file).",
    };
    Ok(json!({ "sent": true, "design": path, "snapshot": snapshot, "unsaved": unsaved, "message": note }))
}

struct Plugin;

impl exports::craft::plugin::entry::Guest for Plugin {
    fn execute(entry: String, _params: String) -> Result<String, PluginError> {
        match entry.as_str() {
            "send" => Ok(send()?.to_string()),
            other => Err(bad("entry", &format!("unknown entry {other}"))),
        }
    }
}

export!(Plugin);
