# 编写内置配方

[English](../EN/RECIPES.md)

安装到 Flint 受管 Python 环境中的内置应用不需要写 Rust，只需在 `registry/` 中放入三类文件，构建 Flint 时会自动收录：

| 文件 | 内容 |
|---|---|
| `<id>.recipe.yaml` | 如何安装和运行：launcher.yaml schema 0.3，`environment.mode: managed` |
| `<id>.json` | 目录条目：名称、英文描述、上游地址、许可证、`exposes`、分类、`support` 平台和各版本（见[版本配方](RELEASES.md)） |
| `<id>-<版本>-<平台>[-<变体>].lock` | 每个版本和平台（`macos-arm64`、`linux-x64`、`windows-x64`）的锁定依赖，可按运行时变体分别提供 |

## recipe.yaml

```yaml
schemaVersion: "0.3"
id: example
environment:
  mode: managed
  kind: python-uv
  python: "3.12"
  # 生成锁文件所依据的依赖，以及保证可复现的截止时间。
  packages: ["example-server==${version}"]
  lockedAt: "2026-12-14T00:00:00Z"
  # 各平台额外的软件包索引，生成锁文件和安装时都会使用。
  indexes:
    linux-x64: ["https://download.pytorch.org/whl/cpu"]
# 按优先顺序列出运行时变体；Flint 安装本机支持的第一个（见 `flint doctor`），通常以 cpu 结尾。
variants: [cuda12, cpu]
parameters:
  port:
    default: 5001
# 应用所有进程的额外环境变量。
env:
  EXAMPLE_HOME: "${dataDir}"
# 依赖安装后执行的步骤，会显示在应用包页面。
install:
  - script: example-tools
    args: [models, download, --to, "${cacheDir}"]
    label: Download models
service:
  protocol: http-api          # 或 mcp-http
  run:
    script: example-serve     # 环境中的命令行入口
    args: [--host, "${host}", --port, "${port}"]
  healthPath: /health
  # 对健康检查响应 JSON 的检查，必须全部满足。
  check:
    - path: status
      equals: ok
    - path: version
      equals: "${version}"
    - path: models.0.id
      exists: true
```

每条命令（`run` 或安装步骤）必须且只能指定以下之一：

- `script`：受管环境中的命令行入口。Flint 通过环境自带的 Python 调用它，因此运行时被移动或共用后仍可使用。不要写环境内部的路径。
- `module`：执行 `python -m <module>`。
- `program`：其他程序，查找方式与终端相同。

参数是数据，不会作为 shell 代码执行。可用占位符：`${port}`、`${host}`、`${dataDir}`（实例数据目录）、`${cacheDir}`（实例缓存目录）。`check` 中的 `equals` 还可使用 `${version}`，即正在运行的版本。

## 锁文件

`uv run --with pyyaml python scripts/lock-recipe.py <id>` 会为每个版本和 `support` 中的每个平台生成 `<id>-<版本>-<平台>.lock`，依据 `packages`、`python`、该平台的 `indexes` 和 `lockedAt`。Linux 目标遵循目录中的 `requires.glibc`，macOS 遵循 `requires.macos`。加 `--check` 校验已提交的锁文件，CI 会执行。

## Flint 如何使用它

1. 选择运行时变体并创建 `runtimes/<id>/<版本>+<变体>/`（见[架构](ARCHITECTURE.md)）。
2. 用 uv 和指定 Python 创建环境，再按锁文件 `uv pip sync`（附带该平台的额外 `indexes`）：优先使用 `<id>-<版本>-<平台>-<变体>.lock`，否则使用 `<id>-<版本>-<平台>.lock`。
3. 按顺序执行安装步骤，每步以其 label 显示为一个阶段。
4. 启动 `service.run`，等待 `healthPath` 返回 2xx（MCP 服务需完成 initialize 握手），再执行所有 `check`。

每个进程的 `HF_HOME` 都指向 Flint 共享缓存，Hugging Face 下载可在应用间复用。

## 检查清单

- `flint catalog --json` 能看到该应用包，`availability` 表明可在本机运行，`flint doctor` 显示将使用的变体。
- `cargo test -p flint-core` 通过：它会解析每个配方、与目录条目核对，并要求每个版本在每个 `support` 平台都有锁文件。
- 在 `support` 列出的每个平台上验证安装、启动、健康检查和一次真实请求，最好像 `.github/workflows/mineru.yml` 一样放进 CI，它还会输出实测大小，用于目录中的 `sizes`。

`flint add` 暂不接受 schema 0.3：受管环境目前只用于内置配方。自己的应用请使用 0.2（见[接入规范](COMMAND-CONTRACT.md)）。
