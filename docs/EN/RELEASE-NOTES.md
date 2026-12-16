# Flint 0.1.19 · Open WebUI, ComfyUI, and services that work together

[简体中文](https://github.com/puzihao2018/Flint/blob/v0.1.19/docs/CN/RELEASE-NOTES.md)

0.1.18 was tagged but never released (its build failed); this release carries its changes.

**Two new apps.**
- **Open WebUI** 0.14.0: a chat web page for language models (CPU; macOS 14+, Windows, Linux). Connect it to a llama.cpp server with one click. It runs for one person, without a sign-in page, and listens on this computer only.
- **ComfyUI** 0.49.1: the node-based image generation editor (macOS 14+, Windows, Linux). It uses the Apple GPU on Apple Silicon and has an NVIDIA build (CUDA 13.2, driver 580 or newer) that Flint picks on computers with an NVIDIA GPU. **Use the CPU build instead** switches back in one click. Models, workflows and outputs live in the service's data folder.

**Services can use other services.** An app that talks to a language model offers **Connect to llama.cpp server** on its page (or `flint connect`). If that server is stopped, Flint offers to start it, and if its port changes, the app picks up the new address.

**Start all and Stop all**, in the service list, the quick panel and the tray menu (`flint start --all`, `flint stop --all`). Services that others use start first. Untick **Include in Start all** to leave one out.

**A friendlier start.** With no services yet, Flint opens on a short welcome with three tools suggested for this computer and one-click **Install**. New data folders start empty.

**A dark theme.** Flint follows the system's light or dark setting, or choose one in **Settings → Appearance**.

**Sizes follow the build.** The catalog and version chooser show the disk space of the build Flint would install on this computer, such as about 7.2 GB for ComfyUI's NVIDIA build on Linux.

**Services stay up, and say what is wrong.**
- A service that stops on its own is restarted (**Restart if it stops unexpectedly**, on by default for catalog tools), waiting longer between tries and giving up with the reason after repeated failures. When health checks keep failing, the service shows what the check saw.
- When an install or start fails because there is no internet connection, a download broke off, the disk is full or a system library is missing, the service says so in plain words with the next step, and **Retry** picks up where it stopped: finished downloads are kept and app archives resume.
- **Manage installed versions** on the service page lists every installed version with its size including models and who uses it, each with **Remove**. Old versions (including an old version that is its own service, such as "MinerU 4.0.12") are removed together with the models only they use, and Flint says how much space was freed.
- Confirmation boxes now wait for your answer. Before, **Remove**, **Quit** and **Install update** went ahead while the question was still on screen.
- When `flint serve` already runs, the app opens attached to it and shows the same services instead of refusing to start; when `flint serve` exits, the app takes over. `flint serve` started while the app runs waits and takes over when the app quits.
- **Install command line tool** in Settings puts `flint` on your PATH on macOS and Windows without admin rights, and `flint doctor` says whether it is there.

**Linux: install and update with apt.**

**Install with apt on Debian and Ubuntu (recommended).** Flint now has a signed apt repository. Add it once, and new versions of Flint arrive with your regular system updates:

```sh
sudo wget -qO /usr/share/keyrings/flint-archive-keyring.gpg https://puzihao2018.github.io/Flint/apt/flint.gpg
printf 'Types: deb\nURIs: https://puzihao2018.github.io/Flint/apt\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /usr/share/keyrings/flint-archive-keyring.gpg\n' | sudo tee /etc/apt/sources.list.d/flint.sources >/dev/null
sudo apt update && sudo apt install flint
```

Installing the .deb by hand does the same: the package adds Flint's apt repository itself, so later versions come through `sudo apt upgrade` and Ubuntu's Software Updater. `sudo apt remove flint` removes the repository again.

**Already using the .deb (0.1.15 to 0.1.17)?** Flint offers this update in the app one last time: click Update, and it asks for your password to install the package. From 0.1.19 on, apt keeps Flint updated. If the in-app update from 0.1.17 or earlier fails, download and install the 0.1.19 .deb once; after that apt keeps Flint updated.

**No in-app update button for .deb installs.** apt updates Flint there, so Flint no longer downloads or installs its own updates. Settings → Updates says so and, when a newer version is out, shows the command to run (`sudo apt update && sudo apt install --only-upgrade flint`). `flint doctor` shows how Flint was installed and what updates it.

**Other Linux distributions:** the AppImage is still available and keeps updating itself in the app, as do the macOS and Windows builds.

**Please note**
- **GPU builds are still not verified on real hardware.** This covers ComfyUI's NVIDIA and Apple GPU builds and llama.cpp's Metal, Vulkan and CUDA 12 builds. ComfyUI's NVIDIA build installs in CI but has not yet run on a real NVIDIA GPU.
- **ComfyUI custom nodes are not supported yet.**
- **Open WebUI** has no sign-in page, so anyone using this computer account can open it. Its licence adds one condition to BSD-3-Clause about keeping its name and logo; its page shows it.

**macOS:** open the DMG and drag Flint into Applications, or use **Update to 0.1.19** in Flint. Requires macOS 13 or later on Apple Silicon (Open WebUI and ComfyUI need macOS 14). The build uses an ad-hoc signature and has not been notarized by Apple.

**Windows:** run `Flint-0.1.19-windows-x64-setup.exe`. It installs for the current user without admin rights. The installer is not code-signed yet, so SmartScreen may warn you; choose **More info**, then **Run anyway**.

**Linux:** on Debian and Ubuntu, install with apt as shown above, or install the .deb (`sudo apt install ./Flint-0.1.19-linux-amd64.deb`), which adds the apt repository itself. On other distributions, make the AppImage executable and run it. It is built on Ubuntu 22.04.

Every package includes the `flint` command line. Before upgrading by hand, stop active services and quit Flint. Checksums are in SHA256SUMS.txt (macOS), SHA256SUMS-windows-x64.txt and SHA256SUMS-linux-amd64.txt.
