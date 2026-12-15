use crate::i18n::lan_send::{OutcomeText, THIS_KIND};
use crate::lan::SendResult;

/// Why a LAN send did not deliver, in Simplified Chinese.
pub fn problem(result: SendResult, device: &str, this_device: &str) -> Option<OutcomeText> {
    let text = match result {
        SendResult::Delivered => return None,
        SendResult::Offline => OutcomeText::new(
            format!("无法连接到 {device}"),
            "请确认它已开机、已打开 Plico，并且在同一网络中。",
        ),
        SendResult::ReceiveOff => OutcomeText::new(
            format!("{device} 不接收来自这台 {THIS_KIND} 的卡片"),
            format!("请在 {device} 的「偏好设置 → 设备」中为 {this_device} 开启「接收」。"),
        ),
        SendResult::Refused => OutcomeText::new(
            format!("{device} 拒绝了该文本"),
            "文本可能包含密码或密钥，或者过长。",
        ),
        SendResult::Busy => OutcomeText::new(format!("{device} 正忙"), "请稍后重试。"),
        SendResult::Sensitive => OutcomeText::new("敏感卡片", "Plico 不会发送密码和敏感数据。"),
        SendResult::TooLarge => OutcomeText::new("文本过长，无法发送", "最大为 256 KB。"),
        SendResult::Incompatible => OutcomeText::new(
            "Plico 版本不兼容",
            format!("请更新这台 {THIS_KIND} 和 {device} 上的 Plico。"),
        ),
        SendResult::Unconfirmed => OutcomeText::new(
            "未确认送达",
            format!("{device} 可能已收到：再次发送前请查看它的历史记录。"),
        ),
        SendResult::NotPaired => {
            OutcomeText::new(format!("{device} 无法识别这台 {THIS_KIND}"), "请重新配对。")
        }
        SendResult::Failed => OutcomeText::new("发送失败", format!("文本未送达 {device}。")),
        SendResult::Cancelled => OutcomeText::new(
            "已取消发送",
            format!("共享已关闭，或 {device} 已不再配对。"),
        ),
    };

    Some(text)
}
