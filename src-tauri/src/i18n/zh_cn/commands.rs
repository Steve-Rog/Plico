use crate::i18n::keys::CommandKey as Key;

/// User-facing causes of Tauri command errors, in Simplified Chinese.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::DragSourceFilesMissing => "拖拽源文件已不存在",
        Key::PasteFilesMissing => "复制的文件已不存在：已被移动或删除",
        Key::DragImageMissing => "图片文件已不存在",
        Key::DragTextEmpty => "文本内容为空",
        Key::ExternalUrlUnsupported => "只能打开 http 或 https 开头的链接",
        Key::TicketAddressInvalid => "偏好设置中的工单地址不是有效的网址",
        Key::EditSensitiveMasked => {
            "此条目为敏感内容且已遮蔽：请在设置中关闭敏感数据遮蔽后再编辑"
        }
        Key::PreviewSensitiveMasked => {
            "此条目为敏感内容且已遮蔽：无法预览该格式"
        }
        Key::EditImageMissing => "图片已不可用",
        Key::EditImagePrepareFailed => "无法创建图片副本",
        Key::EditImageLaunchFailed => "无法打开图片编辑器",
        Key::EditedTextEmpty => "文本不能为空",
        Key::RecognizedTextMissing => "此图片中未找到文字",
        Key::PasteAsTooLarge => "文本太大，无法转换",
        Key::PasteAsTooComplex => "内容过于复杂，无法转换",
        Key::PasteAsFailed => "无法转换此项目",
        Key::PasteAsUnavailable => "此项目不支持该格式",
        Key::PasteAsKeysHeld => "请松开修饰键以粘贴",
        Key::LegacyMigrationFailed => {
            "Plico 无法导入 EcoPaste 的数据。原有数据未被改动：请退出 EcoPaste 后重新打开 Plico 重试。"
        }
        Key::DatabaseOpenFailed => {
            "Plico 无法打开历史记录数据库，将会退出。你的数据没有被删除，仍保存在以下文件夹中："
        }
        Key::BackupPasswordRequired => "请输入备份密码",
        Key::BackupPasswordTooShort => "备份密码至少需要 8 个字符",
        Key::BackupPlainWithPassword => "明文备份不使用密码",
        Key::BackupPickSaveLocation => "请选择备份保存位置",
        Key::BackupWrongExtension => "备份文件后缀必须是 .plicobak",
        Key::BackupPickFile => "请选择 .plicobak 或 .ecopastebak 备份文件",
        Key::BackupNotValid => "不是有效的 Plico 备份文件",
        Key::BackupTooLarge => "备份过大，无法导入",
        Key::BackupExportTooLarge => "历史记录过大，无法放入单个备份",
        Key::BackupNoSpace => "磁盘空间不足，无法导入备份",
        Key::BackupHeaderInvalid => "备份文件头无效",
        Key::BackupEncryptionUnsupported => "暂不支持该备份加密格式",
        Key::BackupWrongPassword => "备份密码不正确或文件已损坏",
        Key::BackupMissingManifest => "备份文件缺少 manifest.json",
        Key::BackupMissingDatabase => "备份文件缺少历史数据库",
        Key::BackupMissingSettings => "备份文件缺少设置文件",
        Key::BackupVersionUnsupported => "暂不支持该备份格式版本",
        Key::PinboardNameEmpty => "分组名称不能为空",
        Key::PinboardRuleInvalidApp => "请选择有效的来源应用",
        Key::AppPickedLauncher => "此文件用于启动或更新其他应用：请选择旁边 app-<版本> 文件夹中的应用 exe",
        Key::PinboardRuleMissing => "此自动规则已不存在",
        Key::PinboardRuleDuplicate => "此应用、类型和分组已有自动规则",
        Key::PinboardRuleMissingGroup => "目标分组已不存在",
        Key::PasteStackAddCount => "每次可向粘贴队列加入 1 到 500 项",
        Key::PasteStackSystemShortcut => "系统的剪切、复制和粘贴快捷键不能用作粘贴队列快捷键",
        Key::ShelfShortcutInvalid => "底栏快捷键必须是一个字母",
        Key::ShelfShortcutReserved => "该字母为保留键，无法分配",
        Key::ShelfShortcutTaken => "该字母已被其他底栏快捷键使用",
        Key::PinboardNameTooLong => "分组名称不能超过 32 个字符",
        Key::SvgPickFile => "请选择 SVG 文件",
        Key::SvgReadFailed => "无法读取 SVG 文件",
        Key::SvgNotUtf8 => "SVG 文件必须是 UTF-8 文本",
        Key::SvgTooLarge => "SVG 图标不能超过 256 KB",
        Key::SvgInvalid => "请选择有效的 SVG 图标",
        Key::SvgUnsafe => "SVG 图标不能包含脚本或 foreignObject",
        Key::LegacyImportNoType => "请至少选择一种导入类型",
        Key::LegacyImportNoDatabase => "未找到可导入的 EcoPaste 数据库",
        Key::StorageDirsNested => "新旧数据目录不能互相包含",
        Key::StorageTargetForeign => "目标目录是其他环境（开发 / 生产）的 Plico 数据目录",
        Key::StorageTargetNotEmpty => "目标目录不为空，且不是 Plico 数据目录",
        Key::DeleteProtected => "此条目受保护，无法在此处删除",
        Key::ItemNotFound => "此条目已不存在",
        Key::CopyFoundLink => "数据文件夹中包含链接或特殊文件：已取消移动，数据保留在原位置",
        Key::AdminTasksRemoveCancelled => "管理员启动任务仍然存在",
        Key::AdminTasksRemoveFailed => "无法删除管理员启动任务",
        Key::LanPairingUnavailable => "暂时无法配对",
        Key::LanShuttingDown => "局域网共享正在关闭",
        Key::LanAuthorizationUnavailable => "已配对设备不可用",
        Key::LanServiceUnavailable => "局域网共享不可用",
        #[cfg(target_os = "macos")]
        Key::LanOpenNetworkSettingsFailed => "无法打开本地网络设置",
        Key::LanBindFailed => "无法在局域网上打开端口",
        Key::LanKeyStoreUnavailable => "此设备的密钥不可用",
        Key::LanPeerStoreUnreadable => "无法读取已配对设备列表",
        Key::LanStateVersionUnsupported => "局域网设置来自更新版本的 Plico",
        Key::LanStateUnreadable => "无法读取局域网设置",
        Key::LanLocalNetworkDenied => "本地网络访问被拒绝。请在“系统设置”>“隐私与安全性”>“本地网络”中允许 Plico 访问，然后重新启动共享。",
        Key::LanFirewallRuleMissing => "缺少 Plico 的 Windows 防火墙规则",
        Key::LanFirewallDeclined => "授权被拒绝：Windows 防火墙规则未更改",
        Key::LanFirewallChangeFailed => "无法更改 Windows 防火墙规则",
        Key::LanManaged => "防火墙由你的组织管理：其他设备可能无法连接到此电脑",
        Key::LanInboundBlocked => "Windows 阻止了所有传入连接：其他设备无法连接到此电脑",
        Key::LanElevatedUnsupported => "以管理员身份运行 Plico 时无法使用局域网共享",
    }
}
