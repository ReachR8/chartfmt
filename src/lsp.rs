//! Minimal stdio server with full-document sync. Never writes an editor buffer.
use crate::{commands, discover_config, output};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
};

const LIMIT: usize = 32 * 1024 * 1024;

fn read(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut len = None;
    let mut bytes = 0;
    loop {
        let mut line = String::new();
        let n = input.read_line(&mut line)?;
        if n == 0 && bytes == 0 {
            return Ok(None);
        }
        bytes += n;
        if n == 0 || bytes > 8192 {
            return Err(io::Error::other("invalid LSP header"));
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some((key, val)) = line.split_once(':')
            && key.eq_ignore_ascii_case("Content-Length")
        {
            len = val.trim().parse::<usize>().ok();
        }
    }
    let size = len
        .filter(|&n| n <= LIMIT)
        .ok_or_else(|| io::Error::other("invalid LSP Content-Length"))?;
    let mut body = vec![0; size];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}
fn send(out: &mut impl Write, data: Value) -> io::Result<()> {
    let body = data.to_string();
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    out.flush()
}

fn inspect(uri: &str, text: &str) -> Result<Option<chartfmt::Report>, String> {
    let mut config = chartfmt::Config::default();
    let mut helper = false;
    if let Ok(url) = url::Url::parse(uri)
        && let Ok(path) = url.to_file_path()
    {
        if commands::markdown(&path) {
            return Ok(None);
        }
        if let Some(settings) = discover_config(path.to_str().ok_or("non-UTF-8 path")?)? {
            if settings.excluded(&path).map_err(|e| e.to_string())? {
                return Ok(None);
            }
            config = settings.format;
        }
        if crate::selection::values(&path) {
            return Ok(Some(chartfmt::analyze_values(text, &config)));
        }
        helper = path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with('_') && s.ends_with(".tpl"));
        if !helper {
            return Ok(Some(commands::chart_helpers(&path).analyze(text, &config)));
        }
    }
    Ok(Some(if helper {
        chartfmt::analyze_chart_helper(text, &config)
    } else {
        chartfmt::analyze_with(text, &config)
    }))
}

fn diagnostics(uri: &str, text: &str) -> Value {
    let (number, severity, msg) = match inspect(uri, text) {
        Ok(Some(result)) => {
            if let Some(issue) = result.issue {
                (
                    issue.line,
                    2,
                    format!("{} · {}", issue.reason, issue.hint()),
                )
            } else if result.output != text {
                (
                    output::first_change(text, &result.output),
                    3,
                    "Run Format Document to apply chartfmt spacing.".to_owned(),
                )
            } else {
                return json!([]);
            }
        }
        Err(e) => (1, 1, e),
        _ => return json!([]),
    };
    let line = number.saturating_sub(1).min(text.matches('\n').count());
    let end = text.lines().nth(line).unwrap_or("").encode_utf16().count();
    json!([{"range":{"start":{"line":line,"character":0},"end":{"line":line,"character":end}},
        "severity":severity,"source":"chartfmt","message":msg}])
}
fn edits(uri: &str, text: &str) -> Value {
    if let Ok(Some(result)) = inspect(uri, text)
        && result.issue.is_none()
        && result.output != text
    {
        let line = text.matches('\n').count();
        let character = text
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .encode_utf16()
            .count();
        return json!([{"range":{"start":{"line":0,"character":0},"end":{"line":line,"character":character}},
            "newText":result.output}]);
    }
    json!([])
}

pub fn serve() -> io::Result<()> {
    let mut docs: HashMap<String, (String, Option<i64>)> = HashMap::new();
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut shutdown = false;
    let mut initialized = false;
    while let Some(msg) = read(&mut input)? {
        let method = msg["method"].as_str().unwrap_or("");
        if method == "exit" {
            return if shutdown {
                Ok(())
            } else {
                Err(io::Error::other("exit without shutdown"))
            };
        }
        let params = &msg["params"];
        let doc = &params["textDocument"];
        let uri = doc["uri"].as_str().unwrap_or("");
        let id = &msg["id"];
        let reply = |result: Value| json!({"jsonrpc":"2.0","id":id,"result":result});
        let error = |code: i32, message: &str| json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}});
        if shutdown || (!initialized && method != "initialize") {
            if !id.is_null() {
                send(
                    &mut out,
                    error(
                        if shutdown { -32600 } else { -32002 },
                        "server is not running",
                    ),
                )?;
            }
            continue;
        }
        match method {
            "workspace/didChangeWatchedFiles" => {
                for (uri, (text, version)) in &docs {
                    let mut data = json!({"uri":uri,"diagnostics":diagnostics(uri,text)});
                    if let Some(version) = version {
                        data["version"] = json!(version);
                    }
                    send(
                        &mut out,
                        json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":data}),
                    )?;
                }
            }
            "initialize" if !initialized => {
                initialized = true;
                send(
                    &mut out,
                    reply(
                        json!({"capabilities":{"textDocumentSync":1,"documentFormattingProvider":true,"positionEncoding":"utf-16"},"serverInfo":{"name":"chartfmt","version":env!("CARGO_PKG_VERSION")}}),
                    ),
                )?;
            }
            "shutdown" => {
                shutdown = true;
                send(&mut out, reply(Value::Null))?;
            }
            "textDocument/didOpen" | "textDocument/didChange" | "textDocument/didClose"
                if !uri.is_empty() =>
            {
                let findings = if method == "textDocument/didClose" {
                    docs.remove(uri);
                    json!([])
                } else {
                    let text = if method == "textDocument/didOpen" {
                        doc["text"].as_str()
                    } else {
                        params["contentChanges"]
                            .as_array()
                            .and_then(|a| a.last())
                            .filter(|c| c.get("range").is_none())
                            .and_then(|v| v["text"].as_str())
                    };
                    let Some(text) = text else {
                        continue;
                    };
                    docs.insert(uri.to_owned(), (text.to_owned(), doc["version"].as_i64()));
                    diagnostics(uri, text)
                };
                let mut data = json!({"uri":uri,"diagnostics":findings});
                if let Some(version) = doc["version"].as_i64() {
                    data["version"] = json!(version);
                }
                send(
                    &mut out,
                    json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":data}),
                )?;
            }
            "textDocument/formatting" => {
                let response = match docs.get(uri) {
                    Some((text, _)) => reply(edits(uri, text)),
                    None => error(-32602, "open the document before formatting"),
                };
                send(&mut out, response)?;
            }
            _ if !id.is_null() => send(&mut out, error(-32601, "method not found"))?,
            _ => {}
        }
    }
    Ok(())
}
