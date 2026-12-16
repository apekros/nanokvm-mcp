use base64::{Engine, engine::general_purpose::STANDARD as B64};
use nanokvm::{Error, Layout, MouseButton, NanoKvmClient, process_image};
use rmcp::{
    ErrorData as McpError, ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::*,
    schemars::{self, JsonSchema},
    tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::sync::Mutex;

type Reply = Result<CallToolResult, McpError>;

pub struct NanoKvmServer {
    client: Option<Arc<NanoKvmClient>>,
    allow_destructive: bool,
    // Serialize whole gestures, not just individual key-down/key-up frames.
    input: Mutex<()>,
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl NanoKvmServer {
    pub fn new(client: Option<Arc<NanoKvmClient>>, allow_destructive: bool) -> Self {
        Self {
            client,
            allow_destructive,
            input: Mutex::new(()),
            tool_router: Self::tool_router(),
        }
    }

    fn device(&self) -> Result<&NanoKvmClient, McpError> {
        self.client.as_deref().ok_or_else(|| {
            McpError::internal_error(
                "Set NANOKVM_HOST and NANOKVM_PASS, then restart the server.",
                None,
            )
        })
    }

    fn require_destructive(&self) -> Result<(), McpError> {
        if self.allow_destructive {
            Ok(())
        } else {
            Err(McpError::invalid_params(
                "Power and ISO deletion disabled by operator (NANOKVM_ALLOW_DESTRUCTIVE).",
                None,
            ))
        }
    }

    #[tool(
        description = "Read one device, video, input, LED or storage status.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn status(&self, Parameters(args): Parameters<Command<Query>>) -> Reply {
        let c = self.device()?;
        let data = match args.action {
            Query::Device => c.info().await,
            Query::Hardware => c.hardware().await,
            Query::Leds => c.led_status().await,
            Query::Hdmi => c.hdmi_status().await,
            Query::Hid => c.hid_mode().await.map(|mode| json!({ "mode": mode })),
            Query::Images => c.list_images().await,
            Query::Mounted => c.mounted_image().await,
            Query::Cdrom => c.cdrom().await,
            Query::UploadEnabled => c
                .iso_upload_enabled()
                .await
                .map(|enabled| json!({ "device_enabled": enabled })),
        }
        .map_err(to_mcp)?;
        Ok(CallToolResult::success(vec![Content::text(
            data.to_string(),
        )]))
    }

    #[tool(
        description = "Capture a JPEG. Defaults: at most 1920×1080, quality 80.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn screenshot(&self, Parameters(args): Parameters<Screenshot>) -> Reply {
        let (w, h, q) = (
            args.max_width.unwrap_or(1920),
            args.max_height.unwrap_or(1080),
            args.quality.unwrap_or(80),
        );
        if w == 0 || h == 0 || !(1..=100).contains(&q) {
            return Err(McpError::invalid_params(
                "Expected positive dimensions and quality 1–100",
                None,
            ));
        }
        let raw = self
            .device()?
            .screenshot(Duration::from_secs(10))
            .await
            .map_err(to_mcp)?;
        let jpeg = process_image(&raw, w, h, q).map_err(to_mcp)?;
        Ok(CallToolResult::success(vec![Content::image(
            B64.encode(jpeg),
            "image/jpeg",
        )]))
    }

    #[tool(
        description = "Press and release a key, optionally with modifiers.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn key(&self, Parameters(k): Parameters<Key>) -> Reply {
        let _guard = self.input.lock().await;
        done(
            self.device()?
                .send_key(&k.key, k.ctrl, k.shift, k.alt, k.meta)
                .await,
        )
    }

    #[tool(
        description = "Paste up to 1024 characters (US or German layout), or type via US HID.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn text(&self, Parameters(args): Parameters<Command<TextInput>>) -> Reply {
        let _guard = self.input.lock().await;
        let c = self.device()?;
        done(match args.action {
            TextInput::Paste { text, layout } => c.paste_text(&text, layout).await,
            TextInput::Type { text } => c.send_text_ws(&text).await,
        })
    }

    #[tool(
        description = "Move or click in native screen pixels. Use relative actions for BIOS. Positive scroll is down.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn mouse(&self, Parameters(args): Parameters<Command<Mouse>>) -> Reply {
        let _guard = self.input.lock().await;
        let c = self.device()?;
        done(match args.action {
            Mouse::Move { x, y } => c.mouse_move(x, y).await,
            Mouse::Click { x, y, button } => c.mouse_click(button, Some((x, y))).await,
            Mouse::MoveRelative { dx, dy } => c.mouse_move_relative(dx.into(), dy.into()).await,
            Mouse::ClickRelative { button } => c.mouse_click_relative(button).await,
            Mouse::Scroll { amount } => c.mouse_scroll(amount.into()).await,
        })
    }

    #[tool(
        description = "Reset HID input or change HDMI capture state.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn capture(&self, Parameters(args): Parameters<Command<Capture>>) -> Reply {
        let _guard = self.input.lock().await;
        let c = self.device()?;
        done(match args.action {
            Capture::HidReset => c.reset_hid().await,
            Capture::HdmiReset => c.reset_hdmi().await,
            Capture::HdmiEnable => c.enable_hdmi().await,
            Capture::HdmiDisable => c.disable_hdmi().await,
        })
    }

    #[tool(
        description = "Mount or unmount an image on the target. Deletion requires operator opt-in.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn media(&self, Parameters(args): Parameters<Command<Media>>) -> Reply {
        let c = self.device()?;
        done(match args.action {
            Media::Mount { file, as_cdrom } => c.mount_image(&file, as_cdrom).await,
            Media::Unmount => c.unmount_image().await,
            Media::Delete { file } => {
                self.require_destructive()?;
                c.delete_image(&file).await
            }
        })
    }

    #[tool(
        description = "Upload a local ISO from the operator-configured ISO directory. Disabled by default.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn upload_iso(&self, Parameters(args): Parameters<Upload>) -> Reply {
        done(
            self.device()?
                .upload_iso(&args.local_path)
                .await
                .map(|_| ()),
        )
    }

    #[tool(
        description = "Physically press power/reset or force a power cycle (3s pause). Requires operator opt-in. Confirm intent first.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn power(&self, Parameters(args): Parameters<Command<Power>>) -> Reply {
        self.require_destructive()?;
        let c = self.device()?;
        done(match args.action {
            Power::Press => c.power_short().await,
            Power::ForceOff => c.power_long().await,
            Power::Reset => c.reset().await,
            Power::Cycle => c.power_cycle(3000).await,
        })
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for NanoKvmServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Control a Sipeed NanoKVM. Only status and screenshot are read-only.",
        )
    }
}

fn to_mcp(e: Error) -> McpError {
    match e {
        Error::InvalidArgument(msg) => McpError::invalid_params(msg, None),
        other => McpError::internal_error(other.to_string(), None),
    }
}

fn done(result: nanokvm::Result<()>) -> Reply {
    result.map_err(to_mcp)?;
    Ok(CallToolResult::success(vec![Content::text("OK")]))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Command<T> {
    action: T,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Query {
    Device,
    Hardware,
    Leds,
    Hdmi,
    Hid,
    Images,
    Mounted,
    Cdrom,
    UploadEnabled,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Capture {
    HidReset,
    HdmiReset,
    HdmiEnable,
    HdmiDisable,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Power {
    Press,
    ForceOff,
    Reset,
    Cycle,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "snake_case")]
enum TextInput {
    Paste {
        text: String,
        #[serde(default)]
        layout: Layout,
    },
    Type {
        text: String,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "snake_case")]
enum Mouse {
    Move {
        x: i32,
        y: i32,
    },
    Click {
        x: i32,
        y: i32,
        #[serde(default)]
        button: MouseButton,
    },
    MoveRelative {
        dx: i16,
        dy: i16,
    },
    ClickRelative {
        #[serde(default)]
        button: MouseButton,
    },
    Scroll {
        amount: i8,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "snake_case")]
enum Media {
    Mount {
        file: String,
        #[serde(default)]
        as_cdrom: bool,
    },
    Unmount,
    Delete {
        file: String,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Key {
    key: String,
    #[serde(default)]
    ctrl: bool,
    #[serde(default)]
    shift: bool,
    #[serde(default)]
    alt: bool,
    #[serde(default)]
    meta: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Screenshot {
    max_width: Option<u32>,
    max_height: Option<u32>,
    quality: Option<u8>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Upload {
    local_path: String,
}
