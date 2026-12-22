use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};
use tempfile::tempdir;

fn initialize() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}})
}

fn rpc(home: &std::path::Path, allow_notes: bool, messages: &[Value]) -> Vec<Value> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lacish"));
    command.arg("mcp");
    if allow_notes {
        command.arg("--allow-notes");
    }
    let mut child = command
        .env("LACISH_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let input = child.stdin.as_mut().unwrap();
        for message in messages {
            serde_json::to_writer(&mut *input, message).unwrap();
            input.write_all(b"\n").unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn stdio_protocol_and_tools_are_isolated_and_read_only_by_default() {
    let home = tempdir().unwrap();
    let script = home.path().join("hello.sh");
    std::fs::write(&script, "#!/bin/sh\necho no\n").unwrap();
    let added = Command::new(env!("CARGO_BIN_EXE_lacish"))
        .args([
            "add",
            script.to_str().unwrap(),
            "-n",
            "hello",
            "--cwd",
            home.path().to_str().unwrap(),
            "--json",
        ])
        .env("LACISH_HOME", home.path().join("data"))
        .output()
        .unwrap();
    assert!(
        added.status.success(),
        "{}",
        String::from_utf8_lossy(&added.stderr)
    );
    let entry: Value = serde_json::from_slice(&added.stdout).unwrap();
    let id = entry["id"].as_str().unwrap();

    let messages = vec![
        initialize(),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":"ping","method":"ping"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"lacish_search","arguments":{"query":"hello"}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"lacish_run","arguments":{"id":id}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"lacish_show","arguments":{"id":id,"extra":true}}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"lacish_show","arguments":{"id":id}}}),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"lacish_note","arguments":{"id":id,"text":"unwanted"}}}),
    ];
    let responses = rpc(&home.path().join("data"), false, &messages);
    assert_eq!(responses.len(), 8); // initialized is a notification
    assert_eq!(responses[0]["id"], 1);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(responses[1]["id"], "ping");
    assert_eq!(responses[2]["result"]["tools"].as_array().unwrap().len(), 2);
    assert_eq!(
        responses[3]["result"]["structuredContent"]["entries"][0]["id"],
        id
    );
    assert_eq!(
        responses[3]["result"]["content"][0]["text"],
        serde_json::to_string(&responses[3]["result"]["structuredContent"]).unwrap()
    );
    assert_eq!(responses[4]["error"]["code"], -32601);
    assert_eq!(responses[5]["error"]["code"], -32602);
    assert_eq!(responses[6]["result"]["structuredContent"]["id"], id);
    assert_eq!(responses[6]["result"]["structuredContent"]["notes"], "");
    assert_eq!(responses[7]["error"]["code"], -32601);
    assert_eq!(responses[7]["error"]["message"], "Unknown or disabled tool");
    let bad_args = rpc(
        &home.path().join("data"),
        false,
        &[
            initialize(),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"lacish_show","arguments":{}}}),
            json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"lacish_search","arguments":{"query":"hello","extra":true}}}),
        ],
    );
    assert_eq!(bad_args[1]["error"]["code"], -32602);
    assert_eq!(bad_args[2]["error"]["code"], -32602);

    let opted_in = rpc(
        &home.path().join("data"),
        true,
        &[
            initialize(),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"lacish_note","arguments":{"id":id,"text":"safe note"}}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"lacish_show","arguments":{"id":id}}}),
        ],
    );
    assert_eq!(
        opted_in[1]["result"]["structuredContent"]["notes"],
        "safe note"
    );
    assert_eq!(
        opted_in[2]["result"]["structuredContent"]["notes"],
        "safe note"
    );
    let appended = rpc(
        &home.path().join("data"),
        true,
        &[
            initialize(),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"lacish_note","arguments":{"id":id,"text":"more","append":true}}}),
        ],
    );
    assert_eq!(
        appended[1]["result"]["structuredContent"]["notes"],
        "safe note\nmore"
    );
}

#[test]
fn unsupported_client_version_negotiates_latest_and_note_inputs_are_validated() {
    let home = tempdir().unwrap();
    let unsupported = json!({"jsonrpc":"2.0","id":8,"method":"initialize","params":{"protocolVersion":"1900-01-01","capabilities":{},"clientInfo":{"name":"test","version":"1"}}});
    let responses = rpc(
        home.path(),
        true,
        &[
            unsupported,
            json!({"jsonrpc":"2.0","method":"notifications/unknown"}),
            json!({"jsonrpc":"2.0","id":9,"method":"tools/list"}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"lacish_note","arguments":{"id":"absent","text":"test","append":"false"}}}),
            json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"lacish_show","arguments":{"id":"absent"}}}),
        ],
    );
    assert_eq!(responses.len(), 4);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(responses[1]["error"]["code"], -32002);
    assert_eq!(responses[2]["error"]["code"], -32602);
    assert_eq!(responses[3]["result"]["isError"], true);
    assert_eq!(
        responses[3]["result"]["content"][0]["text"],
        "No entry with that ID"
    );
}

#[test]
fn malformed_and_oversized_lines_get_errors_without_desynchronizing() {
    let home = tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lacish"))
        .args(["mcp"])
        .env("LACISH_HOME", home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"not-json\n").unwrap();
        stdin.write_all(&vec![b'x'; 1024 * 1024 + 4]).unwrap();
        stdin.write_all(b"\n").unwrap();
        serde_json::to_writer(&mut *stdin, &initialize()).unwrap();
        stdin.write_all(b"\n").unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let lines: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["error"]["code"], -32700);
    assert_eq!(lines[1]["error"]["code"], -32700);
    assert_eq!(lines[2]["id"], 1);
}
