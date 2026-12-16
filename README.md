# nanokvm-mcp

Async Rust client and stdio MCP server for network Sipeed NanoKVM firmware 2.3+ (binary HID). Forked from [inahga/nanokvm-mcp](https://github.com/inahga/nanokvm-mcp). Not for the USB dongle. This fork changes the tool interface and removes the UART relay and web-terminal code.

## Run

`cargo install --locked --path .` installs `nanokvm-mcp`. Configure its environment before starting the MCP host:

- `NANOKVM_HOST`: device hostname or IP, optionally with port, without scheme.
- `NANOKVM_PASS`: Web UI password. Supply at runtime, not in a Nix expression or command line. `NANOKVM_USER` defaults to `admin`.
- HTTPS/WSS with certificate verification is the default. `NANOKVM_HTTPS=false` opts into unencrypted transport. See `nanokvm-mcp --help` for TLS and screen options.
- `NANOKVM_SCREEN_WIDTH` and `NANOKVM_SCREEN_HEIGHT`: native dimensions for mouse coordinates (default 1920×1080).
- `NANOKVM_ISO_DIR`: trusted directory for local ISO uploads. Leave unset to disable. Only allow trusted users to modify its contents.
- `NANOKVM_ALLOW_DESTRUCTIVE=true`: opt into power controls and ISO deletion. This is **not** a read-only switch. Keyboard, mouse and media tools can still change the target. Give access only to trusted clients.

Discovery works offline. Device calls require both host and password. Restart the server after changing configuration.

## Pi

```json
{"mcpServers":{"nanokvm":{"command":"nanokvm-mcp","exposure":"codemode"}}}
```

Use `api("mcp__nanokvm")` for full schemas. Exposure controls discovery, not authorization. For a read-only Pi configuration set `exposure` to `hidden` and `toolExposure` to `{"status":"codemode","screenshot":"codemode"}`.

| Tool | Example arguments |
|---|---|
| status | `{"action":"device"}` |
| screenshot | `{}` |
| key | `{"key":"a","ctrl":true}` |
| text | `{"action":{"kind":"paste","text":"hello","layout":"us"}}` |
| mouse | `{"action":{"kind":"move","x":400,"y":250}}` |
| capture | `{"action":"hdmi_reset"}` |
| media | `{"action":{"kind":"mount","file":"example.iso","as_cdrom":true}}` |
| upload_iso | `{"local_path":"/isos/example.iso"}` |
| power | `{"action":"press"}` |

Only status and screenshot are read-only. Use relative mouse actions for firmware screens. The HID text path rejects unsupported characters before the first keystroke. A transport failure can still interrupt an action; check the target before retrying.

## Rust

Use package `nanokvm-mcp` with `default-features = false` for the `nanokvm` library without the MCP runtime. Construct `NanoKvmClient::new(Config { ... })` and await client methods. The client uses typed input and device-specific JSON for variable firmware responses. Serialize multi-frame input gestures as the MCP server does.

Run `cargo test --locked`, `cargo test --locked --no-default-features` and `cargo clippy --locked --all-targets -- -D warnings`. The stdio integration test needs no device.
