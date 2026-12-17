use crate::{ToolError, ToolOutput, ToolResult};
use serde_json::{json, Value};

pub async fn run(session_url: &str, name: &str, args: &Value) -> ToolResult<ToolOutput> {
    let mut body = args
        .as_object()
        .cloned()
        .ok_or_else(|| ToolError::msg("Expected an argument object"))?;
    body.insert("action".into(), name.into());
    let (status, text) = post_session(session_url, "subagents", &Value::Object(body))
        .await
        .map_err(|error| ToolError::msg(format!("Reviewer action failed: {error}")))?;
    if !status.is_success() {
        return Err(ToolError::msg(format!("{status}: {text}")));
    }
    Ok(match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(object)) => {
            let data = match name {
                "spawn" => json!({
                    "id": object.get("id").cloned().unwrap_or(Value::Null),
                    "role": object.get("role").cloned().unwrap_or(Value::Null),
                    "tier": object.get("tier").cloned().unwrap_or(Value::Null),
                }),
                "steer" | "stop" => json!({
                    "id": object.get("id").cloned().unwrap_or(Value::Null),
                    "status": object.get("status").cloned().unwrap_or(Value::Null),
                }),
                "result" => json!({
                    "id": object.get("id").cloned().unwrap_or(Value::Null),
                    "status": object.get("status").cloned().unwrap_or(Value::Null),
                    "reports": object.get("reports").cloned().unwrap_or_else(|| json!([])),
                }),
                _ => Value::Object(object),
            };
            ToolOutput::structured(text, data)
        }
        Ok(value) => ToolOutput::structured(text, value),
        Err(_) => ToolOutput::text(text),
    })
}

/// POST a JSON body to one route of the Session's own server. `run` and `build` share it, so
/// there is one client and one timeout pair; the caller decides what a non-2xx reply means.
pub async fn post_session(
    session_url: &str,
    path: &str,
    body: &Value,
) -> ToolResult<(reqwest::StatusCode, String)> {
    let response = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(3))
        .timeout(std::time::Duration::from_secs(90))
        .build()
        .map_err(|error| ToolError::msg(error.to_string()))?
        .post(format!("{session_url}/{path}"))
        .json(body)
        .send()
        .await
        .map_err(|error| ToolError::msg(error.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| ToolError::msg(error.to_string()))?;
    Ok((status, text))
}
