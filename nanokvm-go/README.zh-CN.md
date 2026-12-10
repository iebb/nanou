# NanoU for NanoKVM Go

[English](README.md) · [项目主页](../README.zh-CN.md)

NanoU 是运行在 NanoKVM Go 上的 32 位 ARM SDK 应用。它将设备硬件编码的 H.264 视频发送给官方 UU 远程客户端，并将 UU 的输入转换为固件的 HID 报告。支持视频、键盘、鼠标、文字输入及可选的目标电脑声音。

## 安装和绑定

### 256 MB 内存的 NanoKVM Go

首次安装请使用 SSH 安装程序。固件安装时会将 ZIP 读入内存，网页上传可能耗尽 256 MB 机型的内存。SSH 安装程序在电脑上读取 ZIP，将解压后的文件直接写入设备存储。Go 和 Go+ 均可使用此方式，已有安装不会被覆盖。

1. 按下文构建 ZIP，并确认可通过 SSH 以 root 身份登录设备。若 SSH 尚未开启，可在设备网页控制台的 **设置 → 设备** 中开启。请核验设备的 SSH 主机密钥和 HTTPS 证书指纹。
2. 在电脑上的项目根目录运行以下命令。按提示输入 NanoKVM 网页密码。SSH 使用原有的 SSH 登录凭据。

   ```sh
   python3 nanokvm-go/install-go.py root@192.168.1.42 nanokvm-go/NanoU-armv7.zip \
     --tls-pin YOUR_VERIFIED_SHA256_FINGERPRINT
   ```

   如果网页账号不是 `admin`，请加上 `--kvm-user YOUR_USERNAME`。

### 其他机型和绑定

如果 Go+ 有足够的可用内存，可在网页控制台的 **设置 → 应用 → 已安装** 上传 ARMv7 ZIP，然后填写本机 NanoKVM 用户名、密码和已核验的 HTTPS 证书 SHA-256 指纹。

在设备触屏上打开 **应用 → NanoU**，用官方 UU 远程客户端扫码绑定。如果画面不可用，请关闭其他正在观看 NanoKVM 视频的客户端后重试。

关闭开机启动时，退出触屏应用会停止服务。安装包附带应用专用的 32 位 Linux 运行库，无需安装系统软件包或更新固件。SDK 以 root 启动应用时，ARM 主机程序会降权运行。

## 设备配置

在网页控制台的 **设置 → 应用 → 已安装** 中编辑 NanoU 的配置。修改本机账号、密码或证书指纹后，请重新打开 NanoU。UU 账号通过触屏二维码单独绑定。

| 设置 | 用途 |
| --- | --- |
| **UU device name** | 更新 UU 远程设备列表中的名称。留空保留现有名称。 |
| **Start NanoU at boot** | 填写 `true` 后可在后台运行并随设备启动。在触屏上打开一次 NanoU 以应用设置，首次使用时仍需扫码。填写 `false` 并重新打开应用可停用后台服务。 |
| **Stream target audio** | 填写 `true` 后可在 UU 远程中听到目标电脑的声音。请先在 NanoKVM Go 上开启**虚拟音频**和 **MCP 服务**，再在 NanoU 中填写本机 MCP API 密钥。 |
| **Repair iPhone drag automatically** | 如果连接到 NanoKVM Go 的目标设备是已开启辅助触控的 iPhone，请填写 `true`。重新连接后，NanoU 会在处理第一次鼠标输入前自动修复拖拽。请在 UU 远程中使用鼠标指针模式。 |
| **Wake target on no signal** | 默认开启。UU 连接期间，如果 NanoKVM 报告无视频信号，NanoU 会轻微移动一次相对鼠标指针，不会点击。填写 `false` 可关闭。 |
| **Translate clicks to touchscreen taps** | 填写 `true` 可将左键点击和拖拽转换为单指触控。请在 NanoKVM 网页控制台选择**多点触控屏**，在 UU 远程选择**屏幕触控**并关闭**平板触控模式**。目标手机须支持 USB 触摸屏。切回鼠标时，关闭此选项并在 NanoKVM 控制台选择**跟随鼠标**。 |
| **Relative mouse sensitivity** | 相对鼠标移动的灵敏度，范围为 25–400%，默认 100%。绝对坐标模式仍按屏幕位置定位。 |

开机启动和声音传输默认关闭。声音从目标电脑传向 UU 客户端。

NanoU 转发固件输出的 H.264 视频，并在分辨率变化后把实际画面尺寸同步到 UU 远程。可在 NanoKVM 的视频设置中调整分辨率、帧率和码率。

## 视频延迟

两款设备使用同一个 ARMv7 安装包。Linux 可使用的总内存约为 **119 MiB（Go，标称 256 MB）** 和 **341 MiB（Go+，标称 512 MB，实测 341.2 MiB）**。这些数值会随固件预留的内存而变化。

串流时，NanoU 大约每秒检查一次总内存和当前可用内存，内存紧张时缩小 H.264 队列。Go 的队列预算为 **2–4 MiB**，Go+ 为 **4–16 MiB**。无法读取内存信息时使用 4 MiB。为保证高分辨率视频可以解码，最多 8 MiB 的单个关键帧可独占队列。

两款设备的队列最多保留五帧。排队超过 175 毫秒的帧会被丢弃，丢帧后从新的 H.264 关键帧恢复。如果 256 MB 机型在使用中仍然内存不足，可尝试 1080p 30 fps、降低编码码率并关闭其他视频客户端。

## 构建

安装 Docker、Git、带 pip 的 Python、zip 和 unzip，然后在项目根目录运行 `sh nanokvm-go/build.sh`。构建会将 [NanoKVM 补丁](host/nanokvm.patch)应用到固定的 [VallierDev UU 主机版本](https://github.com/VallierDev/uu-remote-linux/tree/e9844a0dd2fa9fdafaffb07e584d024eea5ea95d)，再将 ARMv7 主机程序、SDK 应用和运行库打包。主机程序沿用上游 GPL-3.0-or-later 许可，运行库的许可声明随 ZIP 提供。

本应用基于 NanoKVM Go 应用固件 0.2.7 开发。固件的直连视频协议或 HID 协议变更时，可能需要更新 NanoU。
