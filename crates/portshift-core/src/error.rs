use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PortShiftError {
    #[error("未检测到支持 DDC/CI 的外接显示器")]
    NoExternalDisplays,

    #[error("未找到指定的显示器: {0}")]
    DisplayNotFound(String),

    #[error("DDC/CI 通信失败 ({operation}): {detail}")]
    DdcCommunication {
        operation: String,
        detail: String,
        attempts: u32,
    },

    #[error("显示器不支持该 VCP 功能码: 0x{0:02X}")]
    UnsupportedVcp(u8),

    #[error("无法解析显示器能力表: {0}")]
    CapabilitiesParse(String),

    #[error("无效的 MAC 地址: {0}")]
    InvalidMacAddress(String),

    #[error("发送 Wake-on-LAN 魔术包失败: {0}")]
    WolSendFailed(String),

    #[error("配置文件读写失败: {0}")]
    ConfigIo(String),

    #[error("配置文件格式错误: {0}")]
    ConfigParse(String),

    #[error("当前平台暂不支持: {0}")]
    UnsupportedPlatform(String),
}

impl PortShiftError {
    /// Returns actionable troubleshooting hints for users when DDC fails.
    pub fn diagnostic_hint(&self) -> Option<&'static str> {
        match self {
            PortShiftError::NoExternalDisplays => Some(
                "请确认外接显示器已连接且通电；Apple Silicon 建议使用 Type-C/雷电或 Type-C 转 DP 直连，避免经过拦截 DDC 的廉价扩展坞。",
            ),
            PortShiftError::DdcCommunication { .. } => Some(
                "请检查：1) 显示器 OSD 菜单中 DDC/CI 已开启；2) 开启 HDR 时可适当调大 read_wait_ms（120-200ms）与重试次数；3) 尽量显卡直连显示器。",
            ),
            PortShiftError::UnsupportedVcp(_) => {
                Some("该显示器固件未开放标准 VCP 控制，请查看固件 Capabilities 字符串。")
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticError {
    pub message: String,
    pub hint: Option<String>,
}

impl From<PortShiftError> for DiagnosticError {
    fn from(err: PortShiftError) -> Self {
        let hint = err.diagnostic_hint().map(ToOwned::to_owned);
        Self {
            message: err.to_string(),
            hint,
        }
    }
}

pub type Result<T> = std::result::Result<T, PortShiftError>;
