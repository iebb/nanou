# NanoU for NanoKVM Go

[简体中文](README.zh-CN.md)

This NanoKVM Go SDK app runs the 32-bit ARM UU host on the KVM. It forwards the device’s hardware-encoded H.264 video and translates incoming UU keyboard and pointer events into the firmware’s HID reports. The UU connection supports video, keyboard, pointer, text input, and optional target audio.

## Install and link

### NanoKVM Go with 256 MB RAM

Use the SSH installer for a fresh installation on the 256 MB Go. Uploading the ZIP through the web console can exhaust device memory because the firmware buffers the archive while installing. The SSH installer reads the ZIP on your computer and streams the extracted files directly to device storage. It works on both Go and Go+ and refuses to replace an existing installation.

1. Build the ZIP and make sure you can sign in to the Go over SSH as root. If SSH is off, Sipeed documents how to enable it under **Settings → Device**. Verify the SSH host key and the NanoKVM HTTPS certificate fingerprint for your device.
2. From the project root on your computer, run the command below. Enter the NanoKVM web password at the prompt. SSH uses your normal SSH credentials.

   ```sh
   python3 nanokvm-go/install-go.py root@192.168.1.42 nanokvm-go/NanoU-armv7.zip \
     --tls-pin YOUR_VERIFIED_SHA256_FINGERPRINT
   ```

   Add `--kvm-user YOUR_USERNAME` if your NanoKVM web account is named something other than `admin`.

### Other models and pairing

For a Go+ with enough free memory, upload the ARMv7 ZIP from **Settings → Apps → Installed** and enter the local NanoKVM username, password, and verified SHA-256 HTTPS certificate fingerprint.

Open **Apps → NanoU** on the touchscreen and scan its QR code with the official UU Remote mobile app. If video is unavailable, close competing KVM viewers and retry.

With boot startup off, exiting the touchscreen app stops the host. The package includes a private 32-bit Linux runtime and needs no system package installation or firmware update. The ARM binary runs as an unprivileged user when the SDK launcher runs as root.

## Device configuration

Edit NanoU’s app configuration under **Settings → Apps → Installed**. The NanoKVM username, password, and certificate fingerprint are used for the connection from NanoU to the device’s own video and input endpoints. Restart NanoU after changing them. The UU account is linked separately by scanning the app’s enrollment QR code.

| Setting | What it does |
| --- | --- |
| UU device name | Updates the device alias in UU Remote. Leave empty to keep the existing name. |
| Start NanoU at boot | Enter `true` to run in the background and start automatically after reboot. Open NanoU once on the touchscreen to apply the setting and pair if needed. Enter `false` and reopen NanoU to disable the background service. |
| Stream target audio | Enter `true` to hear the attached computer in UU Remote. Enable **Virtual Audio** and **MCP Service** on the NanoKVM Go, then provide the local **MCP API key for audio** in NanoU’s app settings. |
| Repair iPhone drag automatically | Enter `true` when the attached target is an iPhone with AssistiveTouch enabled. NanoU runs the repair before the first mouse input after reconnecting. Use Mouse Pointer mode in UU Remote. |
| Wake target on no signal | Enabled by default. When an active UU connection receives a no-signal notice from NanoKVM, send one small relative mouse movement without clicking. Enter `false` to disable. |
| Translate clicks to touchscreen taps | Enter `true` to turn primary clicks and drags into one-finger touches. Select **Multi-touch Screen** in the NanoKVM web console, then **Screen Touch** in the UU viewer with **Tablet Touch Mode** off. The attached phone must accept a USB touchscreen. To switch back to a mouse, disable this option and select **Follow Mouse** in the NanoKVM console. |
| Relative mouse sensitivity | Use 25–400 percent. The default is 100. Absolute pointer mode keeps its screen coordinates. |

Boot startup and audio default to off. Audio sends computer sound to the viewer. The touchscreen must be used for the first UU pairing even with boot startup enabled.

NanoU forwards the firmware’s H.264 stream and reports its actual display size to UU Remote, including after a resolution change. Adjust resolution, frame rate, and bitrate in the NanoKVM video settings.

## Video latency

One ARMv7 build serves both models. Linux sees about **119 MiB usable RAM on the Go** (256 MB installed) and **341 MiB on the Go+** (512 MB installed, measured at 341.2 MiB). Firmware reservations can affect these totals.

NanoU checks usable and available RAM about once a second while streaming. It budgets **2–4 MiB** for the Go’s H.264 queue and **4–16 MiB** for the Go+ queue, shrinking the budget as available RAM falls. If memory information is unavailable, it uses 4 MiB. A single keyframe up to 8 MiB may occupy the queue by itself to keep high-resolution video decodable.

Both models queue up to five frames, discard frames after 175 ms, and resume from a keyframe after dropping frames. If the 256 MB model is still short on memory during a session, try 1080p at 30 fps, lower the encoder bitrate, and close other video viewers.

## Build

With Docker, Git, Python with pip, zip, and unzip available, run `sh nanokvm-go/build.sh` from the project root. The build applies [the NanoKVM patch](host/nanokvm.patch) to the pinned [VallierDev UU host revision](https://github.com/VallierDev/uu-remote-linux/tree/e9844a0dd2fa9fdafaffb07e584d024eea5ea95d). It packages the compiled ARMv7 binary, the SDK app, and the compatible runtime libraries together. The host uses the upstream GPL-3.0-or-later license. Runtime library notices are included in the ZIP.

The app was developed against NanoKVM Go app firmware 0.2.7. Firmware changes to its direct video or HID protocol may require an update to the app.
