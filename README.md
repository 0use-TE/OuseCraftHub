# OuseCraft

Windows x64 启动器。使用 Tauri 2、系统 WebView2 和 Windows 自带的 tar.exe。首次运行时选择安装文件夹，默认使用启动器所在目录。

在项目根目录运行 `cargo build --release --locked`，产物位于 `target\release\ousecraft.exe`。无需 npm。开发机需要 Rust MSVC 工具链和 Visual Studio C++ Build Tools。

## 安装与迁移

首次打开时选择一个独立文件夹，建议预留 3 GB。选择「开始安装」后，程序会把游戏、Java 和模组缓存放在该目录的 .minecraft 下。使用自定义位置时，程序还会把 OuseCraft.exe 复制到该目录。安装中断后，打开目标目录中的启动器并再次点击安装，即可接着下载。

启动器识别旧版 %LOCALAPPDATA%\OuseCraft\1.21.1 下的资源，复用核验通过的分包并沿用可用的启动器设置。保留旧目录，单人存档、截图、个人修改和旧的模组缓存不会自动导入。首次加入服务器可能需要重新确认同步。

「更多 → 更改安装位置」可新装或切换已有实例。原实例不会被删除。需要完整迁移时，退出游戏和启动器，把 OuseCraft.exe、settings.json、.minecraft 一起移到新目录，然后打开该目录中的启动器。WebView2 等系统组件仍可在 Windows 用户目录写入缓存。

## 部署

NAS 目录为 /vol1/opt/docker/ousecraft-hub。下载站在 18446，皮肤站在 18445，游戏使用 25565，均为 TCP。Nginx 以只读方式挂载 public、packages 和相邻 acme 项目的 0usecraft.cn 证书目录。每六小时检查配置并重载。

将 deploy 里的脚本及配置复制到 NAS 部署目录。已有资源无需重新生成。准备新资源时，在独立的同级暂存目录按顺序运行 prepare.py、process.py、package.py。脚本依赖 Python 3.11、requests、Docker、原 minecraft-forge 客户端备份与库、atm10-8.7 的 NeoForge 21.1.268 安装器和 eclipse-temurin:21-jdk 镜像。java.zip 使用 Temurin 21.0.13.1+2 Windows x64 JRE，包校验值见 package.py。

发布前将新的 packages/manifest.json 的 SHA-256 写入本地 manifest.sha256，重新编译。保留旧版部署以便回滚。将 index.html 和编译后的 OuseCraft.exe 放入 public，分包及清单放入 packages，保证 nginx 可读。在部署目录执行 `docker compose up -d`。清单变动后用户需重新下载启动器。

## 验证

在 work/test 中准备好解压的客户端后，运行 `cargo test --release --locked` 检查启动参数。`cargo test --release --locked -- --include-ignored` 还会从下载站安装到 work/clean。启动器先访问公网域名，失败后使用 NAS 局域网地址并继续验证域名证书。

下载站公开提供启动器。分包路径的 User-Agent 检查只用于过滤普通访问，不能限制下载者身份。仅分发获授权的内容。启动器使用皮肤站账号，密码只用于发起认证，不保存到本地。

## 游戏设置

点击右上角滑杆图标调整设置。默认服为 0usecraft.cn，使用 Java 版默认端口 25565、最大堆 4 GB、自动进服和窗口模式。默认端口传给游戏时省略端口号。关闭自动进服会进入游戏主菜单。修改后点保存，下次启动游戏生效。

设置保存在安装目录的 settings.json 中。恢复默认后点击保存即可重置。切换游戏地址不会切换皮肤站、下载源或 NeoForge 实例。

