//! The JSON protocol of `flutter run --machine`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Something the user can ask of a running app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Hot reload: keeps the app's state.
    Reload,
    /// Hot restart: starts the app again with fresh state.
    Restart,
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Message {
    AppStart {
        app_id: String,
    },
    AppStarted,
    Progress(String),
    Log {
        text: String,
        error: bool,
    },
    Response {
        id: u64,
        result: Result<(), String>,
    },
    /// Valid protocol that FlutterLink has no use for.
    Ignored,
}

/// Parses one line. Flutter also prints ordinary text, which becomes a log line.
pub(crate) fn parse(line: &str) -> Message {
    let text = line.trim_end();
    let parsed = serde_json::from_str::<[Value; 1]>(text);
    let Ok([message]) = parsed else {
        return Message::Log {
            text: text.to_owned(),
            error: false,
        };
    };
    if let Some(id) = message["id"].as_u64() {
        return Message::Response {
            id,
            result: response(&message),
        };
    }
    let params = &message["params"];
    let string = |name: &str| params[name].as_str().unwrap_or_default().to_owned();
    match message["event"].as_str() {
        Some("app.start") => Message::AppStart {
            app_id: string("appId"),
        },
        Some("app.started") => Message::AppStarted,
        Some("app.progress") if params["message"].is_string() => {
            Message::Progress(string("message"))
        }
        Some("app.log") => Message::Log {
            text: string("log"),
            error: params["error"].as_bool().unwrap_or(false),
        },
        Some("daemon.logMessage") => Message::Log {
            text: string("message"),
            error: params["level"] == "error",
        },
        _ => Message::Ignored,
    }
}

/// Reloads answer with `{code, message}`; other commands with a plain value.
fn response(message: &Value) -> Result<(), String> {
    if let Some(error) = message.get("error") {
        return Err(error.as_str().map_or_else(|| error.to_string(), Into::into));
    }
    let result = &message["result"];
    match result["code"].as_i64() {
        Some(code) if code != 0 => Err(result["message"].as_str().unwrap_or("failed").to_owned()),
        _ if *result == json!(false) => Err("Flutter refused the request".to_owned()),
        _ => Ok(()),
    }
}

/// Builds the request line for an action on a started app.
pub(crate) fn request(id: u64, app_id: &str, action: Action) -> String {
    let (method, params) = match action {
        Action::Reload | Action::Restart => (
            "app.restart",
            json!({
                "appId": app_id,
                "fullRestart": action == Action::Restart,
                "pause": false,
                "reason": "manual",
            }),
        ),
        Action::Stop => ("app.stop", json!({ "appId": app_id })),
    };
    format!(
        "{}\n",
        json!([{ "id": id, "method": method, "params": params }])
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_events_and_plain_text() {
        for (line, expected) in [
            (
                r#"[{"event":"app.start","params":{"appId":"a1","deviceId":"x"}}]"#,
                Message::AppStart {
                    app_id: "a1".into(),
                },
            ),
            (
                r#"[{"event":"app.log","params":{"appId":"a1","log":"boom","error":true}}]"#,
                Message::Log {
                    text: "boom".into(),
                    error: true,
                },
            ),
            (
                r#"[{"event":"app.progress","params":{"id":"0","finished":true}}]"#,
                Message::Ignored,
            ),
            (
                "[not json]\r",
                Message::Log {
                    text: "[not json]".into(),
                    error: false,
                },
            ),
        ] {
            assert_eq!(parse(line), expected, "{line}");
        }
    }

    #[test]
    fn a_failed_reload_is_an_error() {
        let failed = parse(r#"[{"id":3,"result":{"code":1,"message":"Syntax error"}}]"#);
        assert_eq!(
            failed,
            Message::Response {
                id: 3,
                result: Err("Syntax error".into())
            }
        );
        let done = parse(r#"[{"id":4,"result":{"code":0,"message":"Reloaded"}}]"#);
        assert_eq!(
            done,
            Message::Response {
                id: 4,
                result: Ok(())
            }
        );
    }

    #[test]
    fn requests_are_one_escaped_line() {
        let line = request(7, "a\"\n1", Action::Restart);
        assert_eq!(line.matches('\n').count(), 1);
        let [value]: [Value; 1] = serde_json::from_str(&line).unwrap();
        assert_eq!(value["params"]["appId"], "a\"\n1");
        assert_eq!(value["params"]["fullRestart"], true);
    }
}
