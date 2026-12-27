# Third-Party Licenses & Model Attributions

Redemption 2.0 separates its shell binary from optional local AI runtime and model files.

| Component | Source | License | Distribution |
| --- | --- | --- | --- |
| **Redemption 2.0** | This repository (`DARKGHOST46/redemption-2.0`) | `MIT OR Apache-2.0` | Source & `Redemption-2.0.exe` release asset |
| **Qwen3-1.7B (`Q4_K_M` GGUF)** | [`ggml-org/Qwen3-1.7B-GGUF`](https://huggingface.co/ggml-org/Qwen3-1.7B-GGUF) | `Apache-2.0` | Downloaded & SHA-256 verified by `packaging/setup-ai.ps1` |
| **llama.cpp (`b13735` Vulkan x64)** | [`ggml-org/llama.cpp`](https://github.com/ggml-org/llama.cpp/releases/tag/b13735) | `MIT` | Trimmed runtime release zip or fetched by `packaging/setup-ai.ps1` |

- `Qwen3-1.7B-Q4_K_M.gguf` SHA-256: `d2387ca2dbfee2ffabce7120d3770dadca0b293052bc2f0e138fdc940d9bc7b5` (`1,282,439,264` bytes)
- `llama-b13735-bin-win-vulkan-x64.zip` SHA-256: `846bee5b71f06f9b371939bba1d1abcda13944891eb5d7abe24ca66ba386514e`

No telemetry is sent externally and no model weights are committed to Git.
