use anyhow::Result;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

use crate::library::{self, Store};

const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

pub fn serve(store: &Store, allow_notes: bool) -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    let mut initialized = false;
    let mut negotiated = false;

    loop {
        let Some(line) = read_message(&mut input)? else {
            return Ok(());
        };
        let response = match serde_json::from_slice::<Value>(&line) {
            Ok(message) => handle_message(
                message,
                store,
                allow_notes,
                &mut initialized,
                &mut negotiated,
            ),
            Err(_) => Some(error_response(Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = response {
            serde_json::to_writer(&mut output, &response)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

// Read no more than the protocol limit into memory, while consuming an oversized
// line through its newline so the next request can still be handled.
fn read_message(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut message = Vec::new();
    let mut oversized = false;
    loop {
        let available = input.fill_buf()?;
        if available.is_empty() {
            return if message.is_empty() && !oversized {
                Ok(None)
            } else if oversized {
                Ok(Some(Vec::new()))
            } else {
                Ok(Some(message))
            };
        }
        let count = available
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(available.len(), |i| i + 1);
        if !oversized {
            if message.len().saturating_add(count) > MAX_MESSAGE_BYTES {
                oversized = true;
                message.clear();
            } else {
                message.extend_from_slice(&available[..count]);
            }
        }
        let done = available[count - 1] == b'\n';
        input.consume(count);
        if done {
            return Ok(Some(if oversized { Vec::new() } else { message }));
        }
    }
}

fn handle_message(
    message: Value,
    store: &Store,
    allow_notes: bool,
    initialized: &mut bool,
    negotiated: &mut bool,
) -> Option<Value> {
    let Some(object) = message.as_object() else {
        return Some(error_response(Value::Null, -32600, "Invalid Request"));
    };
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return Some(error_response(Value::Null, -32600, "Invalid Request"));
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(error_response(Value::Null, -32600, "Invalid Request"));
    }
    let Some(id) = object.get("id") else {
        if method == "notifications/initialized" && *negotiated {
            *initialized = true;
        }
        return None;
    };
    if !(id.is_string() || id.is_i64() || id.is_u64()) {
        return Some(error_response(Value::Null, -32600, "Invalid Request"));
    }
    let params = object.get("params").unwrap_or(&Value::Null);
    let request_id = id.clone();

    let result = match method {
        "initialize" => {
            if *negotiated || *initialized {
                return Some(error_response(request_id, -32600, "Already initialized"));
            }
            let Some(p) = params.as_object() else {
                return Some(error_response(request_id, -32602, "Invalid params"));
            };
            let Some(version) = p.get("protocolVersion").and_then(Value::as_str) else {
                return Some(error_response(request_id, -32602, "Invalid params"));
            };
            if !p.get("capabilities").is_some_and(Value::is_object)
                || !p.get("clientInfo").is_some_and(Value::is_object)
            {
                return Some(error_response(request_id, -32602, "Invalid params"));
            }
            let version = PROTOCOL_VERSIONS
                .iter()
                .find(|supported| **supported == version)
                .unwrap_or(&PROTOCOL_VERSIONS[0]);
            *negotiated = true;
            Ok(
                json!({"protocolVersion": version, "capabilities": {"tools": {"listChanged": false}}, "serverInfo": {"name": "lacish", "version": env!("CARGO_PKG_VERSION")}}),
            )
        }
        "ping" => Ok(json!({})),
        "tools/list" if *initialized => Ok(json!({"tools": tool_descriptions(allow_notes)})),
        "tools/call" if *initialized => call_tool(store, allow_notes, params),
        "tools/list" | "tools/call" => {
            return Some(error_response(request_id, -32002, "Server not initialized"));
        }
        _ => return Some(error_response(request_id, -32601, "Method not found")),
    };
    Some(match result {
        Ok(value) => json!({"jsonrpc":"2.0", "id":request_id, "result":value}),
        Err((code, message)) => error_response(request_id, code, message),
    })
}

fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":id, "error":{"code":code,"message":message}})
}

fn tool_descriptions(allow_notes: bool) -> Vec<Value> {
    let mut tools = vec![
        json!({"name":"lacish_search", "description":"Search the local Lacish script library; an empty query lists all saved entries.", "inputSchema":{"type":"object","properties":{"query":{"type":"string","description":"Search text; empty string returns all entries."}},"required":["query"],"additionalProperties":false}}),
        json!({"name":"lacish_show", "description":"Show one saved entry by its exact ID. Does not execute it.", "inputSchema":{"type":"object","properties":{"id":{"type":"string","description":"Exact full entry ID."}},"required":["id"],"additionalProperties":false}}),
    ];
    if allow_notes {
        tools.push(json!({"name":"lacish_note", "description":"Set or append a note on one entry. Notes are local plaintext, not a secret store.", "inputSchema":{"type":"object","properties":{"id":{"type":"string"},"text":{"type":"string"},"append":{"type":"boolean","default":false}},"required":["id","text"],"additionalProperties":false}}));
    }
    tools
}

fn tool_result(result: Result<Value>) -> Value {
    match result {
        Ok(value) => {
            let mut response = json!({"content":[{"type":"text","text":value.to_string()}]});
            response["structuredContent"] = value;
            response
        }
        Err(error) => json!({"isError":true,"content":[{"type":"text","text":error.to_string()}]}),
    }
}

fn call_tool(
    store: &Store,
    allow_notes: bool,
    params: &Value,
) -> std::result::Result<Value, (i64, &'static str)> {
    let Some(object) = params.as_object() else {
        return Err((-32602, "Invalid params"));
    };
    let Some(name) = object.get("name").and_then(Value::as_str) else {
        return Err((-32602, "Invalid params"));
    };
    let Some(arguments) = object.get("arguments").and_then(Value::as_object) else {
        return Err((-32602, "Invalid params"));
    };
    match name {
        "lacish_search" => {
            if arguments.len() != 1 || !arguments.contains_key("query") {
                return Err((-32602, "Invalid arguments"));
            }
            let Some(query) = arguments.get("query").and_then(Value::as_str) else {
                return Err((-32602, "Invalid arguments"));
            };
            Ok(tool_result(store.read().map(|entries| {
                let matches = library::search(&entries, query)
                    .into_iter()
                    .map(|index| &entries[index]);
                let mut result = json!({});
                result["entries"] = crate::records(matches);
                result
            })))
        }
        "lacish_show" => {
            if arguments.len() != 1 || !arguments.contains_key("id") {
                return Err((-32602, "Invalid arguments"));
            }
            let Some(id) = arguments.get("id").and_then(Value::as_str) else {
                return Err((-32602, "Invalid arguments"));
            };
            Ok(tool_result(store.get(id).map(|entry| entry.record())))
        }
        "lacish_note" if allow_notes => {
            if arguments.len() < 2
                || arguments.len() > 3
                || !arguments.contains_key("id")
                || !arguments.contains_key("text")
                || arguments
                    .keys()
                    .any(|key| key != "id" && key != "text" && key != "append")
            {
                return Err((-32602, "Invalid arguments"));
            }
            let (Some(id), Some(text)) = (
                arguments.get("id").and_then(Value::as_str),
                arguments.get("text").and_then(Value::as_str),
            ) else {
                return Err((-32602, "Invalid arguments"));
            };
            let append = match arguments.get("append") {
                None => false,
                Some(value) => value.as_bool().ok_or((-32602, "Invalid arguments"))?,
            };
            Ok(tool_result(
                store.note(id, text, append).map(|entry| entry.record()),
            ))
        }
        _ => Err((-32601, "Unknown or disabled tool")),
    }
}
