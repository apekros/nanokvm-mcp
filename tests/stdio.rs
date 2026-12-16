#![cfg(feature = "mcp")]

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn offline_discovery_and_policy() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_nanokvm-mcp"))
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut send = |req: Value| writeln!(input, "{req}").unwrap();
    let mut receive = || serde_json::from_str::<Value>(&output.next().unwrap().unwrap()).unwrap();
    send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}
        }}),
    );
    assert!(receive()["result"]["capabilities"]["tools"].is_object());
    send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let list = receive();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 9);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let read = matches!(name, "status" | "screenshot");
        assert_eq!(tool["annotations"]["readOnlyHint"], read);
        assert_eq!(tool["annotations"]["destructiveHint"], !read);
        assert_eq!(tool["inputSchema"]["type"], "object");
    }
    for (id, name, args, expected) in [
        (
            3,
            "power",
            json!({"action":"cycle"}),
            "disabled by operator",
        ),
        (4, "status", json!({"action":"device"}), "NANOKVM_HOST"),
        (
            5,
            "mouse",
            json!({"action":{"kind":"click","x":2}}),
            "missing field",
        ),
    ] {
        send(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}}),
        );
        let reply = receive();
        assert!(reply.to_string().contains(expected), "{reply}");
    }
    drop(input);
    assert!(child.wait().unwrap().success());
}
