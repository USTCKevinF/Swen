<div align="center">
  <img src="./public/logo/logo.png" alt="Swen" width="100"/>
  <h1>随问 · Swen</h1>

  [简体中文](README.md) · [English](README_EN.md)
</div>

Swen is a menu bar and system tray app for quick questions on macOS and Windows x64 (beta). Select a sentence in a paper or capture text from an image to ask about it. Answers stream into a small window with Markdown, code and math support.

| macOS | Windows | Action |
| --- | --- | --- |
| ⌥ Q | Alt+Q | Open the chat window |
| ⌥ E | Alt+E | Send selected text to the active model for an explanation |
| ⌥ W | Alt+W | Select a region and ask about the locally recognized text |
| ⌘ V | Ctrl+V | Paste text or images in the input field and press Enter to send |

Change the shortcuts in Settings. macOS may request Accessibility and Screen Recording permissions.

## Windows x64 beta

1. Download `Swen-windows-x64-beta` from a successful [Windows build](https://github.com/USTCKevinF/Swen/actions/workflows/windows.yml). Extract the archive and run `*-setup.exe` to install for the current user. Beta installers are unsigned. Check the SHA-256 hash with PowerShell's `Get-FileHash` against the workflow summary.
2. Add a provider and key in Settings on first launch and choose a model. Alt+Q opens chat. If a shortcut conflicts, use the tray menu to open Swen and configure a different shortcut.
3. Alt+E reads the selection exposed by the foreground app through UI Automation. If the app does not expose selected text, copy it manually, then use Alt+Q and Ctrl+V.
4. Alt+W sends the text recognized locally. Press Esc or right-click to cancel. Recognition depends on Windows OCR and the appropriate language packs. [Microsoft officially supports this API only with package identity](https://learn.microsoft.com/uwp/api/windows.media.ocr), so it may be unavailable with the NSIS installer. To send an image instead, capture it with Win+Shift+S, press Alt+Q and Ctrl+V, check the destination model and press Enter.

## Choose models

1. In Model Settings, configure OpenRouter, DeepSeek, Alibaba Cloud or a custom OpenAI-compatible service. Each provider has its own key.
2. Open the provider's model list. Search by name or ID, check the models you use, then reorder and save your selection. You can also add an ID manually.
3. Use the menu bar or the switcher in Settings. Refreshing the catalog preserves your choices. Switching models starts a fresh conversation.

<img src="doc/screenshots/providers.png" width="49%" alt="Provider settings"/> <img src="doc/screenshots/switcher.png" width="49%" alt="Selected models by provider"/>

The screenshots show sample settings. Reasoning and context preferences are saved per model and provider. Models that require reasoning keep it enabled. Custom providers use generic parameters unless you select a reasoning protocol.

Set the Base URL to the API root such as `https://example.com/v1`. Swen appends `/chat/completions` and can fetch the catalog from `/models`. Use HTTPS for remote providers. Testing a connection can incur charges.

## Ask about images

Press **⌥ Q** then **⌘ V** on macOS, or **Alt+Q** then **Ctrl+V** on Windows. Paste up to four images together or one at a time. Click a thumbnail to zoom, use the arrow keys to browse and press Esc to return. Ask about each image by number, or press Enter with just the images for a description of each.

- Select a model that accepts images. Refresh the catalog to check input capabilities. For custom providers or selected models with unknown capabilities, toggle **Images** in the model list and save. Switching to a compatible model preserves unsent image drafts. Swen never switches providers automatically.
- Swen processes images locally on paste. Each source can be up to 20 MB and 40 megapixels. The long edge is capped at 2048 pixels or 4096 in HD for fine print. Swen re-encodes the image and compresses further if needed. Enter sends the visible attachments to the selected model.
- Follow-ups marked **Reuse** send the same group again and may incur additional charges. The next paste replaces it unless you select **Add**. Select **Clear** for text only. Hiding the window retains the group. Closing the conversation or asking about a new selection or OCR result clears it.
- History saves the image count, question and answer. The images cannot be recovered from history. The capture shortcut performs OCR locally and sends the extracted text only.

## Data and network access

- New keys go into macOS Keychain or Windows Credential Manager. Swen migrates existing single-provider settings. If credential storage is unavailable, Swen displays a warning and continues using the old configuration and retries migration at the next launch.
- Settings and SQLite history stay on your device. Swen sends questions, selected or recognized text and the configured conversation context to your selected provider.
- Hiding the window on blur preserves drafts and lets the current answer continue. Each turn with a response updates the same history entry. Closing the window, switching models or asking about a new selection starts a fresh conversation.
- Scroll up to pause automatic scrolling and return to the bottom to resume. Code highlighting, math and Mermaid diagrams load on demand from bundled assets.
- The Rust backend streams responses over pooled connections. On focus, Swen can warm up an exact official endpoint for the active OpenRouter, DeepSeek, DashScope Beijing or Ark Beijing service. Warm-ups carry no key or prompt and are spaced at least 65 seconds apart per host.
- Swen uses Tauri 2 with Vue 3 and TypeScript.

## Build on Windows

Use Node.js 24, stable Rust for x86_64-pc-windows-msvc, Visual Studio desktop C++ tools and WebView2. See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). Run these commands from the project root.

```powershell
npm ci
npm run tauri -- build --ci --bundles nsis -- --locked
```

The installer appears in `src-tauri/target/release/bundle/nsis/`. The Windows workflow also exercises credential storage, installation and first launch. It reports skipped shortcut and paste tests when an interactive desktop is unavailable.

## Build on macOS

Install Node.js 22 or later, stable Rust and Xcode Command Line Tools. This version was tested on Apple Silicon. Quit any running copy first because development and installed builds share the same app identifier.

```sh
git clone https://github.com/USTCKevinF/Swen.git
cd Swen
npm ci
npm run tauri dev
```

Run `bash tools/build-local.sh` for a locally signed app. The script prints the bundle location. No Apple distribution certificate is needed for local builds.

### Tests

Generate frontend assets with `npm run build` first.

```sh
node --test tests/*.test.mjs
node tests/ui-baseline.mjs
(cd src-tauri && cargo test --locked --release --features custom-protocol --lib)
```

---

## 🤝 Contributing

Contributions are welcome! Please feel free to submit code, report issues, or suggest improvements.

1. Fork the repository
2. Create your feature branch (`git checkout -b feature/AmazingFeature`)
3. Commit your changes (`git commit -m 'Add some AmazingFeature'`)
4. Push to the branch (`git push origin feature/AmazingFeature`)
5. Open a Pull Request

---

## 📄 License

This project is licensed under the MIT License.

---

## 👨‍💻 Author

**Wenjun Feng**
- Institution: University of Science and Technology of China
- Email: fengwenjun@mail.ustc.edu.cn

---

## 🙏 Acknowledgments

Thanks to all developers who contribute to the open-source community, and the following projects:
- [Tauri](https://tauri.app/)
- [Vue.js](https://vuejs.org/)
- [Rust](https://www.rust-lang.org/)

---

<div align="center">

  **If you find Swen helpful, please consider giving it a Star ⭐!**

  Made with ❤️ by Wenjun Feng

</div>
