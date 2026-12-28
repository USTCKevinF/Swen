<div align="center">
  <img src="./public/logo/logo.png" alt="Swen" width="100"/>
  <h1>随问 · Swen</h1>

  [简体中文](README.md) · [English](README_EN.md)
</div>

随问是一个常驻菜单栏或系统托盘的桌面问答工具，支持 macOS 和 Windows x64 测试版。读论文时可以选中一句话让模型解释，看图片时可以框选文字提问。回答在浮窗中逐步显示，支持 Markdown、代码和数学公式。

| macOS | Windows | 用法 |
| --- | --- | --- |
| ⌥ Q | Alt+Q | 打开问答浮窗 |
| ⌥ E | Alt+E | 将选中的文字发给当前模型解释 |
| ⌥ W | Alt+W | 框选文字，在本机识别后向当前模型提问 |
| ⌘ V | Ctrl+V | 在输入框粘贴文字或图片，回车发送 |

点击菜单栏或系统托盘里的「配置」可以修改快捷键。macOS 可能需要辅助功能与屏幕录制权限。

## Windows x64 测试版

1. 在 [Windows 构建记录](https://github.com/USTCKevinF/Swen/actions/workflows/windows.yml) 中选择成功的运行，下载 `Swen-windows-x64-beta`。解压后安装 `*-setup.exe`，安装范围为当前用户。测试包尚未签名，建议先用 PowerShell 的 `Get-FileHash` 对照构建摘要中的 SHA-256。
2. 首次启动会打开设置。在 Windows 上单独添加供应商和密钥，选择模型后按 Alt+Q。若快捷键被其他软件占用，可从托盘点「打开随问」，再到设置中换键。
3. Alt+E 只读取前台应用通过 Windows UI 自动化公开的选区。部分程序不提供选区，这时可手动复制文字，再用 Alt+Q 和 Ctrl+V。
4. Alt+W 框选后只发送识别出的文字，按 Esc 或右键取消。识别依赖 Windows OCR 及相应的语言包。[微软仅对具备包身份的桌面应用正式支持此接口](https://learn.microsoft.com/uwp/api/windows.media.ocr)，NSIS 安装版在部分系统上可能不可用。想让模型看原图时，可用 Win+Shift+S 截图，按 Alt+Q 和 Ctrl+V，在确认当前模型支持图片后回车。

## 配置常用模型

1. 进入「配置 → 大模型设置」。选择 OpenRouter、DeepSeek 官方或阿里云百炼，也可以添加自定义 OpenAI 兼容平台。每个平台单独保存密钥。
2. 点击「选择模型」或「已选」，按名称或 ID 搜索并勾选模型。可以手动输入 ID。在「已选」中拖动排序并保存。
3. 从设置顶部或菜单栏的「切换模型」选择常用模型。刷新平台目录会保留名单和顺序。切换模型后，下一次提问从新上下文开始。

<img src="doc/screenshots/providers.png" width="49%" alt="配置服务平台和深度思考"/> <img src="doc/screenshots/switcher.png" width="49%" alt="按平台切换已勾选的模型"/>

图中使用示例配置。各模型的思考开关、可选强度和上下文轮数分别保存。强制思考的模型无法关闭思考。自定义接口默认只发通用参数，需要时可在平台设置中指定思考协议。

自定义平台的 Base URL 填到 API 根路径，例如 `https://example.com/v1`。随问自动追加 `/chat/completions`，也可从 `/models` 读取目录。请为远程服务使用 HTTPS。测试连接会发送真实请求，可能计费。

## 粘贴图片提问

在 macOS 上按 **⌥ Q** 再按 **⌘ V**，在 Windows 上按 **Alt+Q** 再按 **Ctrl+V**。可以连续粘贴，也可以一次粘贴多张，每组最多 4 张。点击缩略图可放大，左右键切换，按 Esc 返回。输入「图 1 的报错怎么修？图 2 的设置对吗？」后回车，也可只发图片让模型逐张说明。

- 选用支持图片输入的模型。刷新模型列表可读取平台声明的能力。对自定义平台或能力未知的已选模型，可在模型列表中点「图片」并保存。随问不会自动切换供应商。切换到看图模型后，未发送的图文草稿会保留。
- 粘贴时只在本机处理，每张限 20 MB、4000 万像素。默认长边最多 2048 像素，小字可选「高清」提高到 4096 像素。图片会重新编码，必要时继续压缩。按回车时才把附件栏中的图片随问题发往当前模型。
- 显示「追问带图」时，追问会再次发送这组图片，可能再次计费。下一次粘贴默认替换原图组，想一起对比可先点「追加」。点「清空」回到纯文字。失焦隐藏会保留图组，关闭对话或发起新的划词、OCR 提问会清除图组。
- 历史记录只保存图片数量、问题和回答，无法从历史恢复图片。框选识别只发送识别出的文本。

## 本地数据与网络请求

- 新密钥保存在 macOS 钥匙串或 Windows 凭据管理器。旧版升级会迁移原有单平台配置。若系统凭据存储不可用，界面会提示仍在沿用旧配置，恢复访问后重启应用即可重试迁移。
- 设置保存在本机，聊天历史使用 SQLite。问答会把输入、所选文字或 OCR 结果，以及配置范围内的上下文发送给当前服务商。
- 失焦隐藏浮窗后，草稿和当前对话仍在，正在生成的回答会继续。每轮收到正文后，在该轮结束时更新同一条历史记录。关闭浮窗、切换模型或新划词提问会结束本轮会话。
- 新消息自动滚到可见区域。往上翻阅时暂停跟随，回到底部后恢复。代码高亮、公式和 Mermaid 图表使用随应用打包的资源，按内容加载。
- 聊天使用连接池和流式传输。聚焦窗口时，仅对当前选用且地址匹配的 OpenRouter、DeepSeek、百炼北京或火山方舟北京官方接口预热。请求不带密钥或问题，同一服务至少间隔 65 秒。
- UI 使用 Vue 3 和 TypeScript，Rust 后端通过 Tauri 2 处理快捷键、窗口、模型请求和本地凭据。

## 在 Windows 上构建

使用 Node.js 24、Rust stable 的 x86_64-pc-windows-msvc 工具链、Visual Studio C++ 桌面开发工具和 WebView2。详见 [Tauri 环境要求](https://v2.tauri.app/start/prerequisites/)。在项目根目录执行以下命令。

```powershell
npm ci
npm run tauri -- build --ci --bundles nsis -- --locked
```

安装包生成在 `src-tauri/target/release/bundle/nsis/`。仓库的 Windows 工作流还会执行本机凭据读写、打包安装和首次启动检查。若运行器缺少交互桌面，快捷键和图片粘贴检查会标记跳过。

## 在 macOS 上构建

需要 Node.js 22 或更高版本、Rust stable 和 Xcode Command Line Tools。本版在 Apple Silicon Mac 上验证。开发模式与已安装的随问共用应用标识，请先退出正在运行的版本。

```sh
git clone https://github.com/USTCKevinF/Swen.git
cd Swen
npm ci
npm run tauri dev
```

运行 `bash tools/build-local.sh` 生成本地签名的「随问.app」。脚本会输出安装包路径。默认构建无需 Apple 分发证书。

### 运行测试

先运行 `npm run build` 生成前端资源，再执行以下命令。

```sh
node --test tests/*.test.mjs
node tests/ui-baseline.mjs
(cd src-tauri && cargo test --locked --release --features custom-protocol --lib)
```

---

## 🤝 贡献

欢迎贡献代码、报告问题或提出建议！

1. Fork 本仓库
2. 创建您的特性分支 (`git checkout -b feature/AmazingFeature`)
3. 提交您的修改 (`git commit -m 'Add some AmazingFeature'`)
4. 推送到分支 (`git push origin feature/AmazingFeature`)
5. 开启一个 Pull Request

---

## 📄 许可证

本项目采用 MIT 许可证。

---

## 👨‍💻 作者

**Wenjun Feng**
- 单位: University of Science and Technology of China
- 邮箱: fengwenjun@mail.ustc.edu.cn

---

## 🙏 致谢

感谢所有为开源社区做出贡献的开发者，以及以下项目：
- [Tauri](https://tauri.app/)
- [Vue.js](https://vuejs.org/)
- [Rust](https://www.rust-lang.org/)

---

<div align="center">

  **如果觉得 Swen 对您有帮助，欢迎 Star ⭐ 本项目！**

  Made with ❤️ by Wenjun Feng

</div>
