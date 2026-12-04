use crate::i18n::keys::ClipboardMenuKey as Key;

/// Clipboard item context menu text, in Simplified Chinese.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::Paste => "粘贴",
        Key::PasteAsPlainText => "粘贴为纯文本",
        Key::PasteAsPath => "粘贴为路径",
        Key::Copy => "复制",
        Key::CopyText => "复制文字",
        Key::SaveImage => "保存图片",
        Key::OpenLink => "打开链接",
        Key::SendEmail => "发送邮件",
        Key::RevealInFinder => "在访达中显示",
        Key::RevealInExplorer => "在资源管理器中显示",
        Key::Favorite => "收藏",
        Key::Unfavorite => "取消收藏",
        Key::PinItem => "置顶",
        Key::UnpinItem => "取消置顶",
        Key::MoveToGroup => "分组",
        Key::PasteAs => "粘贴为",
        Key::FormatMarkdown => "Markdown",
        Key::FormatMarkdownLink => "Markdown 链接",
        Key::FormatCodeBlock => "代码块",
        Key::FormatInlineCode => "行内代码",
        Key::PasteAsMarkdown => "粘贴为 Markdown",
        Key::PasteAsMarkdownLink => "粘贴为 Markdown 链接",
        Key::PasteAsCodeBlock => "粘贴为代码块",
        Key::PasteAsInlineCode => "粘贴为行内代码",
        Key::AddNote => "添加备注",
        Key::EditNote => "编辑备注",
        Key::EditText => "编辑文本",
        Key::AddToPasteStack => "加入粘贴队列",
        Key::Delete => "删除",
    }
}
