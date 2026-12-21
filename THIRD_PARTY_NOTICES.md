# Third-party notices: local AI cleanup and Prompt mode

Parts added for AI cleanup and Prompt mode on this computer
(managers/llm_server.rs, local_cleanup.rs, styles/). Sotto itself is based on
Handy by CJ Pais (MIT, see LICENSE); the Rust crates, JavaScript packages and
speech models are listed in the installer's THIRD-PARTY-NOTICES.txt. scripts/gen-notices.py copies everything below the first
"## " heading of this file into the student installer's notices file, so edit
the licence texts here, then run that script again.

## OpenWhispr (MIT)

Ported to Rust with changes: the output safety net in
src-tauri/src/local_cleanup.rs (from src/utils/cleanupOutput.ts), and ideas
for the server process (src/helpers/llamaServer.js) and the cleanup prompt
(src/locales/en/prompts.json). Source: https://github.com/OpenWhispr/openwhispr

MIT License

Copyright (c) 2024 OpenWhispr Team

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## llama.cpp (MIT)

llama-server and its libraries, shipped in resources/llama/: release b13492
on Windows (scripts/fetch-llama-server.ps1) and on Apple Silicon Macs, and
release b13171 on Intel Macs, the last one with an Intel Mac build
(scripts/fetch-llama-server.sh).
Source: https://github.com/ggml-org/llama.cpp

MIT License

Copyright (c) 2023-2026 The ggml authors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## LLVM OpenMP runtime (libomp.dll; Apache-2.0 with LLVM Exceptions)

Shipped with llama.cpp on Windows. Full text: resources/llama/LICENSE-LLVM-OpenMP.

## OpenWhispr Text Edit 0.8B model (GNU AGPL-3.0)

The AI cleanup model. Made by OpenWhispr (Gizmo Labs Inc.), fine-tuned from
Qwen3.5-0.8B (Apache-2.0, Qwen team, Alibaba Cloud). Its model card lists
training data under CC-BY-4.0: Abhishek Barali's dictation-cleanup dataset and
Google's Disfl-QA. Model page and licence:
https://huggingface.co/OpenWhispr/openwhispr-text-edit-0.8b-GGUF

The weights are licensed under the GNU Affero General Public License v3.0:
https://www.gnu.org/licenses/agpl-3.0.html

- Sotto does not include this file in its installer and does not host a copy.
  When the user turns AI cleanup on, the app asks first and then downloads the
  file straight from OpenWhispr's Hugging Face page (a fixed revision, checked
  against its SHA-256).
- It is loaded by a separate program (llama-server) that listens on this
  computer only (127.0.0.1). Nothing is offered to anyone over a network.
- Use is non-commercial: personal, school and research use. For commercial
  use, get OpenWhispr's own commercial licence.
- Please do not pass on copies of the file. Each computer downloads its own.

## Qwen3.5-2B and Qwen3.5-0.8B (Apache-2.0)

Qwen3.5-2B is also what Prompt mode uses, in every edition. The 0.8B model is
offered only in the default (non-student) build. Both are downloaded only when the
user chooses them, from
https://huggingface.co/unsloth/Qwen3.5-2B-GGUF and
https://huggingface.co/unsloth/Qwen3.5-0.8B-GGUF (GGUF quantizations of
Qwen/Qwen3.5-2B and Qwen/Qwen3.5-0.8B by the Qwen team, Alibaba Cloud).
Licence: https://www.apache.org/licenses/LICENSE-2.0
