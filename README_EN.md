<div align="center">
  <img src="./public/logo/logo.png" alt="Swen" width="100"/>
  <h1>随问 · Swen</h1>

  [简体中文](README.md) · [English](README_EN.md)
</div>

Swen is a macOS menu bar app for quick questions. Select a sentence in a paper or capture text from an image to ask about it. Answers stream into a small window with Markdown, code and math support.

| Shortcut | Action |
| --- | --- |
| ⌥ Q | Open the chat window |
| ⌥ E | Explain selected text |
| ⌥ W | Capture a region and ask about the text recognized locally |

Change these shortcuts in Settings. macOS may request Accessibility and Screen Recording permissions for selection and capture.

## Choose models

1. In Model Settings, configure OpenRouter, DeepSeek, Alibaba Cloud or a custom OpenAI-compatible service. Each provider has its own key.
2. Open the provider's model list. Search by name or ID, check the models you use, then reorder and save your selection. You can also add an ID manually.
3. Use the menu bar or the switcher in Settings. Refreshing the catalog preserves your choices. Switching models starts a fresh conversation.

<img src="doc/screenshots/providers.png" width="49%" alt="Provider settings"/> <img src="doc/screenshots/switcher.png" width="49%" alt="Selected models by provider"/>

The screenshots show sample settings. Reasoning and context preferences are saved per model and provider. Models that require reasoning keep it enabled. Custom providers use generic parameters unless you select a reasoning protocol.

Set the Base URL to the API root such as `https://example.com/v1`. Swen appends `/chat/completions` and can fetch the catalog from `/models`. Use HTTPS for remote providers. Testing a connection can incur charges.

## Data and network access

- New keys go into macOS Keychain. Swen migrates existing single-provider settings. If Keychain is unavailable, Swen displays a warning and continues using the old configuration and retries migration at the next launch.
- Settings and SQLite history stay on your Mac. Swen sends questions, selected or recognized text and the configured conversation context to your selected provider.
- Hiding the window on blur preserves drafts and lets the current answer continue. Each turn with a response updates the same history entry. Closing the window, switching models or asking about a new selection starts a fresh conversation.
- Scroll up to pause automatic scrolling and return to the bottom to resume. Code highlighting, math and Mermaid diagrams load on demand from bundled assets.
- The Rust backend streams responses over pooled connections. On focus, Swen can warm up an exact official endpoint for the active OpenRouter, DeepSeek, DashScope Beijing or Ark Beijing service. Warm-ups carry no key or prompt and are spaced at least 65 seconds apart per host.
- Swen uses Tauri 2 with Vue 3 and TypeScript.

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
