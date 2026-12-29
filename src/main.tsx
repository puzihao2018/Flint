import {
  addCatalogTranslations,
  describe,
  type EngineMessage,
  resolveLocale,
  translate,
  type LanguagePreference,
  type Preferences,
  type ThemePreference,
} from "./i18n";
import { listen } from "@tauri-apps/api/event";
import { version } from "../package.json";
import { BrandMark } from "./BrandMark";
import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { LogicalSize } from "@tauri-apps/api/dpi";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Play,
  Square,
  ArrowUpRight,
  Copy,
  Check,
  Plus,
  Settings2,
  LayoutGrid,
  Package,
  Terminal,
  FolderOpen,
  X,
  ChevronRight,
  LoaderCircle,
  RefreshCw,
  Power,
  AlertCircle,
  Download,
  Server,
  Globe,
  ArrowLeft,
  Trash2,
  ArrowUpCircle,
  Link2,
  Info,
} from "lucide-react";
import "./style.css";

type UpdateStatus = {
  state:
    | "idle"
    | "checking"
    | "upToDate"
    | "available"
    | "downloading"
    | "installing"
    | "unconfigured"
    | "failed";
  current: string;
  version?: string | null;
  notes?: string | null;
  releaseUrl?: string | null;
  /** "apt" when apt updates this install: no in-app download or install. */
  managedBy?: "apt" | null;
  /** The command that installs the update where Flint does not. */
  updateCommand?: string | null;
  downloaded: number;
  total?: number | null;
  error?: EngineMessage | null;
  checkedAt?: number | null;
};
type CommandSpec = {
  program: string;
  args: string[];
  env: Record<string, string>;
};
type Config = {
  appId?: string | null;
  run?: CommandSpec | null;
  installSteps?: CommandSpec[];
  version: string;
  id: string;
  name: string;
  recipe: string;
  /** The runtime this service runs on, "package/version+variant". */
  runtime?: string | null;
  /** The model a built-in service loads: a file path or a Hugging Face repo id. */
  model?: string | null;
  port: number;
  command: string;
  cwd: string;
  protocol: string;
  healthPath: string;
  tier: string;
  modelSource: string;
  installed: boolean;
  modelsReady: boolean;
  /** Start this service whenever Flint starts. */
  autoStart?: boolean;
  /** Left out of "Start all". */
  skipStartAll?: boolean;
  /** Restart after an unexpected stop; unset: on for catalog tools. */
  restartOnFailure?: boolean | null;
  /** The runtime before the last version switch, for switching back. */
  previousRuntime?: string | null;
  /** What it does about new releases (built-in services). */
  updatePolicy?: "notify" | "auto-patch" | "off";
  /** Other services it uses, by what for (e.g. openai-api), with the
   *  address it last started with. */
  connections?: Record<string, { service: string; url: string }>;
  /** On/off settings that differ from the recipe's defaults. */
  options?: Record<string, boolean>;
};
type Change = "patch" | "minor" | "breaking";
/** A newer release of a built-in service (`update` on its view). */
type UpdateInfo = {
  version: string;
  change: Change;
  releases: { version: string; change: Change; notes: string; api?: string }[];
  /** The update upgrades a copy of the data one way; the current version keeps the original. */
  copiesData?: boolean;
};
/** The latest version switch of a service. */
type SwitchInfo = {
  from: string;
  to: string;
  state: "switching" | "switched" | "rolled_back" | "failed";
  verified: boolean;
  freshData: boolean;
  error: EngineMessage | null;
};
/** Ask before acting. The dialog plugin replaces `window.confirm` with an
 * async version that resolves when the user answers, so always await it. */
const ask = async (message: string): Promise<boolean> =>
  await (window.confirm(message) as unknown as Promise<boolean> | boolean);
/** One installed runtime (`runtimes`). */
type Runtime = {
  id: string;
  package: string;
  name: string;
  version: string;
  variant: string;
  installed: boolean;
  sizeBytes: number;
  lastUsed?: number | null;
  services: string[];
  upToDate?: boolean | null;
  busy: boolean;
  running: boolean;
  previousFor: string[];
  state: "running" | "inUse" | "switchBack" | "unused";
  models?: { path: string; bytes: number };
  parked: { service: string; path: string; bytes: number }[];
  totalBytes: number;
};
/** A version a built-in service can switch to (`versions`). */
type VersionChoice = {
  version: string;
  variant: string;
  runtime: string;
  label: string;
  current: boolean;
  previous: boolean;
  installed: boolean;
  available: boolean;
  sameData: boolean;
  /** Switching copies the data, and this version upgrades the copy one way. */
  copiesData?: boolean;
  /** Goes back to the data as it was before the current version upgraded a copy. */
  olderData?: boolean;
  /** Why this machine can't run it; shown greyed out, not selectable. */
  unavailable?: EngineMessage;
  /** Measured disk use of this build here. */
  bytes?: number;
  /** The installed runtime, when there is one. */
  onDisk?: Runtime;
};
type Service = {
  config: Config;
  status: string;
  stage: EngineMessage | null;
  error: EngineMessage | null;
  pid: number | null;
  startedAt: number | null;
  endpoint: string;
  commandPreview: string;
  switch?: SwitchInfo | null;
  update?: UpdateInfo | null;
  /** Pages to open and copyable examples, once it runs. */
  usage?: {
    open: { label: string; url: string }[];
    examples: { title: string; text: string }[];
  } | null;
};
/** What "Start all" or "Stop all" did for one service. */
type GroupResult = {
  id: string;
  outcome: "started" | "running" | "skipped" | "failed" | "stopping";
  reason?: EngineMessage | null;
};
/** An error to show: an engine message, or plain text such as a UI key. */
type Shown = string | EngineMessage;
const shown = (e: unknown): Shown =>
  typeof e === "object" && e !== null && "code" in e
    ? (e as EngineMessage)
    : String(e);
type RemovalOptions = { environment: boolean; models: boolean; data: boolean };
type RemovalPreview = {
  managed: boolean;
  shared: boolean;
  items: { key: keyof RemovalOptions; path: string; bytes: number }[];
};
/** Sizes as people read them on disks and downloads: GB, MB, KB (1000s). */
const formatBytes = (bytes: number) =>
  bytes >= 1e9
    ? `${(bytes / 1e9).toFixed(1)} GB`
    : bytes >= 1e6
      ? `${Math.round(bytes / 1e6)} MB`
      : `${Math.max(1, Math.ceil(bytes / 1e3))} KB`;
/** Runtime variants in plain words. */
const variantNames: Record<string, string> = {
  cpu: "CPU",
  metal: "Apple GPU",
  cuda12: "NVIDIA GPU",
  cuda13: "NVIDIA GPU",
  cuda: "NVIDIA GPU",
  directml: "DirectML",
  vulkan: "Vulkan",
  rocm: "AMD GPU",
};
const variantName = (v: string | null | undefined) =>
  v ? (variantNames[v] ?? v.toUpperCase()) : "";

/** Every service operation goes through the core's single entry point. */
const core = <T = unknown,>(method: string, params?: object) =>
  invoke<T>("core", {
    request: params === undefined ? { method } : { method, params },
  });
type HostInfo = { attached: boolean; host?: string; pid?: number };
type CoreEvent =
  | { event: "service_changed"; service: Service }
  | { event: "service_removed"; id: string }
  | { event: "catalog_changed"; serial: number | null };
/** Where the catalog comes from (`flint catalog-online`). */
type CatalogStatus = {
  online: boolean;
  url: string;
  serial: number | null;
  checkedAt: number | null;
  error: EngineMessage | null;
  packages: string[];
};
type Release = {
  version: string;
  label: string;
  api?: string;
  notes: string;
  releaseUrl: string;
  /** Services registered for this release. */
  services: string[];
  /** Why this machine can't run it (e.g. it needs a newer macOS). */
  unavailable?: EngineMessage;
  /**
   * Disk space measured by CI, per platform: the environment, plus models
   * per tier for recipes that have tiers. Absent where nothing was measured.
   */
  /**
   * Disk space measured by CI for the build Flint would install on this
   * machine: the environment, plus models per tier for recipes that have
   * tiers. Absent where nothing was measured for that build.
   */
  size?: {
    environment: number;
    /** Model bytes per tier, for packages with tiers (MinerU). */
    models?: Record<string, number>;
    /** Models or other files the install downloads, for packages without tiers. */
    downloads?: number;
  } | null;
};
/** "About 0.6 GB" lines for a release on this platform, measured only. */
const measuredSizes = (r: Release | undefined) => {
  const s = r?.size;
  if (!s) return [];
  const tiers = Object.entries(s.models ?? {});
  return tiers.length === 0
    ? [{ tier: null, bytes: s.environment + (s.downloads ?? 0) }]
    : tiers.map(([tier, models]) => ({
        tier,
        bytes: s.environment + models,
      }));
};
/** The newest release this machine can run (the default to install). */
const newestRunnable = (p: { releases: Release[] }) =>
  p.releases.filter((r) => !r.unavailable).at(-1);
/** A built-in package in the market. */
type Package = {
  id: string;
  name: string;
  description: string;
  upstream: string;
  protocol: string;
  categories: string[];
  releases: Release[];
  /** verified: tested in CI or validated by hand on every platform it lists. */
  tier: "verified" | "community";
  /** Why a package marked verified shows as community (a lapsed validation). */
  tierNote?: EngineMessage;
  /** How each release was checked on this machine's platform. */
  checked?: {
    platform: string;
    releases: Record<
      string,
      { how: "ci" | "hand" | "stale" | "unsupported"; message?: EngineMessage }
    >;
  };
  /** Its own translations of its description and notes, by locale. */
  translations?: Partial<Record<"zh-CN" | "en", Record<string, string>>>;
  /** bundled: built into this Flint; online: from the signed online catalog. */
  source: "bundled" | "online";
  indexSerial?: number;
  license?: string;
  licenseUrl?: string;
  /** The licence's unusual terms in one plain sentence. */
  licenseNote?: string;
  /** What installing does, in order (data recipes). */
  installSteps?: string[];
  /** What the service offers: http-api, mcp, web-ui. */
  exposes?: string[];
  /** What it offers other services, e.g. openai-api. */
  provides?: string[];
  /** What it can use from other services, e.g. openai-api. */
  uses?: string[];
  /** On/off settings of each service (recipe `options`). */
  options?: {
    name: string;
    label: string;
    help?: string | null;
    default: boolean;
  }[];
  /** A data:image URI; the first letter is shown when absent. */
  icon?: string;
  /** The port a new service asks for; Flint takes the next free one if busy. */
  defaultPort?: number;
  /** Packages that load a model the user chooses (e.g. llama.cpp). */
  model?: { required: boolean; huggingface: boolean; extensions: string[] };
  /** Whether it runs on this machine, and with which runtime variant. */
  availability: {
    available: boolean;
    variant: string | null;
    /** False for a variant nobody has run on real hardware yet. */
    verified?: boolean;
    /** What has been checked for such a variant (e.g. installs in CI). */
    note?: EngineMessage | null;
    /** Why the NVIDIA build is not used here (driver too old). */
    fallback?: EngineMessage | null;
    reason: EngineMessage | null;
    /** This machine as a platform key, e.g. linux-x64. */
    platform: string;
  };
};
/** Names for what one service can use from another. */
const capabilityLabel: Record<string, string> = {
  "openai-api": "OpenAI 兼容的模型接口",
};
const exposesLabel: Record<string, string> = {
  "http-api": "本地 HTTP API",
  mcp: "供 AI Agent 使用的 MCP 服务",
  "web-ui": "浏览器中使用的网页界面",
};
/** Letter-tile colours per category (text contrast at least 5.8:1). */
const tileColours: Record<string, [string, string]> = {
  documents: ["#e9d9a7", "#5e4d22"],
  data: ["#d6e4f0", "#234a6b"],
  llm: ["#e5dcf0", "#4b3270"],
  developer: ["#dfe6d3", "#3d5230"],
  browser: ["#f2dccf", "#7a3b1c"],
  search: ["#d5ebe6", "#1f5a4f"],
  speech: ["#f0d8e0", "#73304a"],
  image: ["#dde3f3", "#2f3f78"],
};
/** Set by App on every render from the colour setting. */
let darkTiles = false;
/** Background and letter colour for a package's tile, by its first category. */
const tileStyle = (p?: Package) => {
  const [light, deep] =
    tileColours[p?.categories[0] ?? ""] ?? tileColours.documents;
  // In the dark theme the pair swaps: same contrast, dark tile.
  return darkTiles
    ? { background: deep, color: light }
    : { background: light, color: deep };
};
/** The package's icon, or its first letter. */
const PackageIcon = ({ p }: { p: Package }) =>
  p.icon?.startsWith("data:image/") ? (
    <img src={p.icon} alt="" />
  ) : (
    <>{p.name.slice(0, 1)}</>
  );
/** Built-in apps come from the catalog; "custom" is the user's own command. */
const builtin = (c: { recipe: string }) => c.recipe !== "custom";
/** "cpu" from "docling/1.42.0+cpu". */
const runtimeVariant = (c: Config) => c.runtime?.split("+")[1] ?? "";
/** "mineru/4.1.2+metal" -> "4.1.2". */
const runtimeVersion = (runtime?: string | null) =>
  runtime?.split("/")[1]?.split("+")[0] ?? "";
const protocolLabel = (protocol: string) =>
  protocol === "mcp-http" ? "MCP" : "HTTP API";
/** "GitHub · owner" for a GitHub URL, otherwise the host name. */
const upstreamLabel = (url: string) => {
  try {
    const u = new URL(url);
    const owner = u.pathname.split("/")[1];
    return u.hostname === "github.com" && owner
      ? `GitHub · ${owner}`
      : u.hostname;
  } catch {
    return url;
  }
};
/** This machine, as `flint doctor` reports it. */
type Hardware = {
  os: string;
  arch: string;
  glibc: string | null;
  memoryBytes: number | null;
  gpus: { vendor: string; name: string; vramBytes: number | null }[];
  variants: string[];
  /** Where a new terminal finds the `flint` command, if it does. */
  cli?: { onPath: string | null };
};
/**
 * Three tools to suggest on an empty Flint: available here, one per
 * category. MinerU, Flint's first app, comes first where it runs;
 * llama.cpp leads when this machine has a GPU runtime (it needs one to
 * be pleasant).
 */
const suggestFor = (packages: Package[], hardware: Hardware | null) => {
  const gpu = hardware?.variants.some((v) => v !== "cpu") ?? false;
  const order = [
    ...(gpu ? ["llama-cpp"] : []),
    "mineru",
    "markitdown-mcp",
    "docling",
    "searxng",
    "playwright-mcp",
    "chroma",
    "speaches",
    "llama-cpp",
  ];
  const rank = (p: Package) => {
    const i = order.indexOf(p.id);
    return i < 0 ? order.length : i;
  };
  const picked: Package[] = [];
  for (const p of packages
    .filter((p) => p.availability.available && p.releases.length > 0)
    .sort((a, b) => rank(a) - rank(b)))
    if (
      picked.length < 3 &&
      !picked.some((q) => q.categories[0] === p.categories[0])
    )
      picked.push(p);
  return picked;
};
type Snapshot = {
  services: Service[];
  dataRoot: string;
  platform: string;
  catalog: Package[];
};
const labels: Record<string, string> = {
  stopped: "已停止",
  starting: "启动中",
  running: "运行中",
  installing: "部署中",
  stopping: "停止中",
  removing: "删除中",
  error: "异常",
  unhealthy: "检查未通过",
  interrupted: "上次运行中断",
};
const active = (s: Service) =>
  [
    "running",
    "starting",
    "unhealthy",
    "installing",
    "stopping",
    "removing",
  ].includes(s.status);
const fresh = (): Config => ({
  version: "4.1.2",
  id: "",
  name: "",
  recipe: "custom",
  port: 3000,
  command: "",
  cwd: "",
  protocol: "http-api",
  healthPath: "/healthz",
  tier: "standard",
  modelSource: "huggingface",
  installed: true,
  modelsReady: true,
  autoStart: false,
});
const tray = new URLSearchParams(location.search).has("tray");

function App() {
  const [preferences, setPreferences] = useState<Preferences>({
    language: "system",
    locale: resolveLocale("system", navigator.language),
  });
  const [languagePending, setLanguagePending] = useState(false);
  const t = (key: string, values?: Record<string, string | number>) =>
    translate(preferences.locale, key, values);
  const d = (value: unknown) => describe(preferences.locale, value);
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const sync = async () => {
      try {
        const result = await invoke<Preferences>("get_preferences", {
          systemLocale: navigator.language,
        });
        if (!disposed) setPreferences(result);
      } catch (error) {
        if (!disposed) setError(shown(error));
      }
    };
    void listen<Preferences>("preferences-changed", (event) => {
      if (!disposed) setPreferences(event.payload);
    })
      .then((stop) => {
        if (disposed) stop();
        else {
          unlisten = stop;
          void sync();
        }
      })
      .catch((error) => {
        if (!disposed) {
          setError(shown(error));
          void sync();
        }
      });
    window.addEventListener("languagechange", sync);
    return () => {
      disposed = true;
      unlisten?.();
      window.removeEventListener("languagechange", sync);
    };
  }, []);
  // Colours follow the setting, or the system while it is "system".
  const [systemDark, setSystemDark] = useState(
    () => window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false,
  );
  useEffect(() => {
    const query = window.matchMedia?.("(prefers-color-scheme: dark)");
    if (!query) return;
    const change = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    query.addEventListener("change", change);
    return () => query.removeEventListener("change", change);
  }, []);
  const theme = preferences.theme ?? "system";
  const dark = theme === "dark" || (theme === "system" && systemDark);
  darkTiles = dark;
  useEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    // The native title bar follows too (null: follow the system).
    void getCurrentWindow()
      .setTheme(theme === "system" ? null : theme)
      .catch(() => {});
  }, [dark, theme]);
  const changeTheme = async (theme: ThemePreference) => {
    try {
      setPreferences(await invoke<Preferences>("set_theme", { theme }));
    } catch (error) {
      setError(shown(error));
    }
  };
  useEffect(() => {
    document.documentElement.lang = preferences.locale;
    document.title = translate(preferences.locale, "Flint · 本地服务");
  }, [preferences.locale]);
  const changeLanguage = async (language: LanguagePreference) => {
    setLanguagePending(true);
    try {
      setPreferences(
        await invoke<Preferences>("set_language", {
          language,
          systemLocale: navigator.language,
        }),
      );
    } catch (error) {
      setError(shown(error));
    } finally {
      setLanguagePending(false);
    }
  };

  const [host, setHost] = useState<HostInfo>();
  const [data, setData] = useState<Snapshot | null>(null),
    [page, setPage] = useState("services"),
    [releaseVersion, setReleaseVersion] = useState(""),
    [marketPackage, setMarketPackage] = useState<string | null>(null),
    [marketQuery, setMarketQuery] = useState(""),
    [marketCategory, setMarketCategory] = useState("all"),
    [selected, setSelected] = useState("mineru"),
    [tab, setTab] = useState("overview"),
    [logs, setLogs] = useState(""),
    [modal, setModal] = useState<Config | null>(null),
    [error, setError] = useState<Shown>(""),
    [notice, setNotice] = useState(""),
    [pending, setPending] = useState(false),
    [copied, setCopied] = useState("");
  const [removal, setRemoval] = useState<Config | null>(null);
  const [removalPreview, setRemovalPreview] = useState<RemovalPreview | null>(
    null,
  );
  const [removalOptions, setRemovalOptions] = useState<RemovalOptions>({
    environment: false,
    models: false,
    data: false,
  });
  const [removalError, setRemovalError] = useState<Shown>("");
  const removalBytes =
    removalPreview?.items.reduce(
      (sum, item) => sum + (removalOptions[item.key] ? item.bytes : 0),
      0,
    ) ?? 0;

  const [update, setUpdate] = useState<UpdateStatus | null>(null);
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<UpdateStatus>("update-status", (event) => {
      if (!disposed) setUpdate(event.payload);
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    void invoke<UpdateStatus>("update_status")
      .then((status) => !disposed && setUpdate(status))
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
  const updating =
    update?.state === "downloading" || update?.state === "installing";
  const checkForUpdates = async () => {
    try {
      setUpdate(await invoke<UpdateStatus>("check_for_updates"));
    } catch (e) {
      setError(shown(e));
    }
  };
  const installUpdate = async () => {
    if (
      data?.services.some(active) &&
      !(await ask(
        t("安装更新会停止所有由 Flint 启动的服务，然后重启 Flint。继续？"),
      ))
    )
      return;
    try {
      await invoke("install_update");
    } catch (e) {
      setError(shown(e));
    }
  };
  const [hardware, setHardware] = useState<Hardware | null>(null);
  const [cliNote, setCliNote] = useState("");
  /** The first service installed from an empty Flint, to point at "Use it". */
  const [firstInstall, setFirstInstall] = useState<string | null>(null);
  useEffect(() => {
    if (tray) return;
    core<Hardware>("doctor")
      .then(setHardware)
      .catch(() => setHardware(null));
  }, []);
  const [loginLaunch, setLoginLaunch] = useState<boolean | null>(null);
  useEffect(() => {
    if (tray) return;
    invoke<boolean>("launch_at_login")
      .then(setLoginLaunch)
      .catch(() => setLoginLaunch(null));
  }, []);
  const toggleLoginLaunch = async (enabled: boolean) => {
    try {
      setLoginLaunch(await invoke<boolean>("set_launch_at_login", { enabled }));
    } catch (e) {
      setError(shown(e));
    }
  };
  /** Let `s` use service `to` for `what`, or disconnect it (`to` null). */
  const connect = async (s: Service, what: string, to: string | null) => {
    try {
      await core("connect", { id: s.config.id, uses: what, to });
      if (to && s.status === "running")
        setNotice(t("重新启动 {name} 后生效", { name: s.config.name }));
    } catch (e) {
      setError(shown(e));
    }
  };
  const setOption = async (s: Service, name: string, enabled: boolean) => {
    try {
      await core("set_option", { id: s.config.id, name, enabled });
      if (s.status === "running")
        setNotice(t("重新启动 {name} 后生效", { name: s.config.name }));
    } catch (e) {
      setError(shown(e));
    }
  };
  const installCli = async () => {
    try {
      const done = await invoke<{ path: string; changed: string | null }>(
        "install_cli",
      );
      setCliNote(
        done.changed
          ? t(
              "已安装到 {path}，并更新了 {changed}。请打开新的终端窗口后运行 flint。",
              {
                path: done.path,
                changed: done.changed,
              },
            )
          : t("已安装到 {path}。请打开新的终端窗口后运行 flint。", {
              path: done.path,
            }),
      );
      setHardware(await core<Hardware>("doctor"));
    } catch (e) {
      setError(shown(e));
    }
  };
  const toggleRestart = async (s: Service, enabled: boolean) => {
    try {
      await core("set_restart", { id: s.config.id, enabled });
    } catch (e) {
      setError(shown(e));
    }
  };
  const toggleStartAll = async (s: Service, included: boolean) => {
    try {
      await core("set_start_all", { id: s.config.id, included });
    } catch (e) {
      setError(shown(e));
    }
  };
  /** Start every service in Start all, or stop every running one. */
  const runAll = async (method: "start_all" | "stop_all") => {
    try {
      const results = await core<GroupResult[]>(method);
      const name = (id: string) =>
        data?.services.find((s) => s.config.id === id)?.config.name ?? id;
      const problems = results.filter(
        (r) => r.outcome === "failed" || r.outcome === "skipped",
      );
      if (problems.length)
        setError(
          problems
            .map((r) => `${name(r.id)}: ${r.reason ? d(r.reason) : ""}`)
            .join("; "),
        );
      else if (
        !results.some(
          (r) => r.outcome === "started" || r.outcome === "stopping",
        )
      )
        setNotice(
          method === "start_all"
            ? t("所有服务都已在运行")
            : t("没有正在运行的服务"),
        );
    } catch (e) {
      setError(shown(e));
    }
  };
  const anyRunning = (data?.services ?? []).some(
    (s) => s.status === "running" || s.status === "starting",
  );
  const allButtons = (className: string) =>
    (data?.services.length ?? 0) > 1 && (
      <span className={className}>
        <button
          className="icon-button"
          title={t("全部启动")}
          aria-label={t("全部启动")}
          onClick={() => void runAll("start_all")}
        >
          <Play size={14} />
        </button>
        {anyRunning && (
          <button
            className="icon-button"
            title={t("全部停止")}
            aria-label={t("全部停止")}
            onClick={() => void runAll("stop_all")}
          >
            <Square size={13} />
          </button>
        )}
      </span>
    );
  const toggleAutoStart = async (s: Service, enabled: boolean) => {
    try {
      await core("set_auto_start", { id: s.config.id, enabled });
    } catch (e) {
      setError(shown(e));
    }
  };
  const toggleUpdateChecks = async (enabled: boolean) => {
    try {
      setPreferences(
        await invoke<Preferences>("set_check_updates", { enabled }),
      );
      if (enabled) void checkForUpdates();
    } catch (e) {
      setError(shown(e));
    }
  };
  const updateProgress = () =>
    update?.state === "installing"
      ? t("正在安装，Flint 即将重启…")
      : update?.total
        ? t("正在下载更新 {percent}%", {
            percent: Math.floor((update.downloaded / update.total) * 100),
          })
        : t("正在下载更新…");
  const updateButton = (className: string) =>
    !update?.managedBy && (update?.state === "available" || updating) ? (
      <button
        className={className}
        disabled={updating}
        onClick={() => void installUpdate()}
        title={update?.notes ?? undefined}
      >
        {updating ? (
          <LoaderCircle className="spin" size={16} />
        ) : (
          <ArrowUpCircle size={16} />
        )}
        {updating
          ? updateProgress()
          : t("更新到 {version}", { version: update?.version ?? "" })}
      </button>
    ) : null;

  const refresh = async () => {
    try {
      const snapshot = await core<Snapshot>("snapshot");
      addCatalogTranslations(snapshot.catalog);
      setData(snapshot);
    } catch (e) {
      setError(shown(e));
    }
  };
  useEffect(() => {
    // Who manages the services: this app, or a `flint serve` it attached
    // to. When that changes (the app took over), reload everything.
    void invoke<HostInfo>("host_info").then(setHost, () => {});
    const off = listen<HostInfo>("host-changed", ({ payload }) => {
      setHost(payload);
      void refresh();
    });
    return () => void off.then((stop) => stop());
  }, []);
  useEffect(() => {
    // Subscribe before the first snapshot so no change falls in between. The
    // slow poll only covers events a sleeping webview might have missed.
    let unlisten: (() => void) | undefined;
    let alive = true;
    void listen<CoreEvent>("core-event", ({ payload }) => {
      if (payload.event === "catalog_changed") {
        void refresh();
        void loadCatalogStatus();
        return;
      }
      setData((prev) => {
        if (!prev) return prev;
        if (payload.event === "service_removed")
          return {
            ...prev,
            services: prev.services.filter((s) => s.config.id !== payload.id),
          };
        const next = payload.service;
        const known = prev.services.some((s) => s.config.id === next.config.id);
        const services = known
          ? prev.services.map((s) =>
              s.config.id === next.config.id ? next : s,
            )
          : [...prev.services, next].sort((a, b) =>
              a.config.id.localeCompare(b.config.id),
            );
        return { ...prev, services };
      });
    }).then((stop) => {
      if (alive) unlisten = stop;
      else stop();
      void refresh();
    });
    const t = setInterval(refresh, 15000);
    return () => {
      alive = false;
      unlisten?.();
      clearInterval(t);
    };
  }, []);
  useEffect(() => {
    if (tray && data)
      void getCurrentWindow()
        .setSize(
          new LogicalSize(390, Math.min(560, 144 + data.services.length * 130)),
        )
        .catch(() => {});
  }, [data?.services.length]);
  const current =
    data?.services.find((s) => s.config.id === selected) ?? data?.services[0];
  const [runtimes, setRuntimes] = useState<Runtime[] | null>(null);
  const [runtimeOp, setRuntimeOp] = useState("");
  const loadRuntimes = () =>
    core<Runtime[]>("runtimes")
      .then(setRuntimes)
      .catch((e) => setError(shown(e)));
  const [catalogStatus, setCatalogStatus] = useState<CatalogStatus | null>(
    null,
  );
  const [catalogChecking, setCatalogChecking] = useState(false);
  const loadCatalogStatus = () =>
    core<CatalogStatus>("catalog_status")
      .then(setCatalogStatus)
      .catch(() => {});
  const checkCatalog = async () => {
    setCatalogChecking(true);
    try {
      setCatalogStatus(await core<CatalogStatus>("refresh_catalog"));
    } catch {
      // The status records why the check failed.
      await loadCatalogStatus();
    } finally {
      setCatalogChecking(false);
    }
  };
  const toggleOnlineCatalog = (enabled: boolean) =>
    core<CatalogStatus>("set_online_catalog", { enabled })
      .then(setCatalogStatus)
      .catch((e) => setError(shown(e)));
  useEffect(() => {
    if (page === "settings") {
      void loadRuntimes();
      void loadCatalogStatus();
    }
  }, [page]);
  /** Run a runtime operation, then reload the list. */
  const [manageVersions, setManageVersions] = useState(false);
  /** Remove an installed version, asking first; parked data only if agreed. */
  const removeVersion = async (
    r: Runtime,
    switchBack: boolean,
    services: string[] = [],
  ) => {
    const size = formatBytes(r.totalBytes);
    const serviceNames = services
      .map(
        (id) =>
          data?.services.find((s) => s.config.id === id)?.config.name ?? id,
      )
      .join(", ");
    if (
      !(await ask(
        services.length
          ? t(
              "删除 {name} {version} 和服务“{services}”？将删除该服务、它的运行环境和只有这个版本使用的模型，约释放 {size}。",
              {
                name: r.name,
                version: r.version,
                services: serviceNames,
                size,
              },
            )
          : switchBack
            ? t(
                "删除 {name} {version}？约释放 {size}。它是为“切换回上一个版本”保留的，删除后切换回去需要重新下载。",
                { name: r.name, version: r.version, size },
              )
            : t("删除 {name} {version}？约释放 {size}。", {
                name: r.name,
                version: r.version,
                size,
              }),
      ))
    )
      return;
    const parked = r.parked.reduce((sum, p) => sum + p.bytes, 0);
    const dropData = services.length
      ? await ask(
          t(
            "也删除“{services}”的数据（它生成的文件和设置）吗？选择“取消”则保留在数据目录中。",
            { services: serviceNames },
          ),
        )
      : r.parked.length > 0 &&
        (await ask(
          t(
            "还有为这个版本保存的服务数据（{size}），切换回这个版本时会恢复。也删除这些数据吗？选择“取消”则保留。",
            { size: formatBytes(parked) },
          ),
        ));
    await runtimeAction(
      r.id,
      "runtime_remove",
      { runtime: r.id, data: dropData, services: services.length > 0 },
      (result) =>
        setNotice(
          t("已释放 {size}", {
            size: formatBytes((result as { freedBytes: number }).freedBytes),
          }),
        ),
    );
    if (current)
      setVersions(
        await core<VersionChoice[]>("versions", { id: current.config.id }),
      );
  };
  const runtimeAction = async (
    key: string,
    method: string,
    params: object,
    done?: (result: unknown) => void,
  ) => {
    setRuntimeOp(key);
    try {
      done?.(await core(method, params));
    } catch (e) {
      setError(shown(e));
    } finally {
      setRuntimeOp("");
      await loadRuntimes();
    }
  };
  const [versions, setVersions] = useState<VersionChoice[]>([]);
  /** The CPU build of a service's version, when it runs on another one. */
  const cpuChoice = (s: Service) =>
    runtimeVariant(s.config) !== "cpu" && s.switch?.state !== "switching"
      ? versions.find(
          (v) =>
            v.variant === "cpu" && v.version === s.config.version && !v.current,
        )
      : undefined;
  const [switchTarget, setSwitchTarget] = useState<VersionChoice | null>(null);
  const [updateDialog, setUpdateDialog] = useState(false);
  useEffect(() => {
    if (!current || !builtin(current.config)) {
      setVersions([]);
      return;
    }
    let alive = true;
    core<VersionChoice[]>("versions", { id: current.config.id })
      .then((v) => alive && setVersions(v))
      .catch(() => alive && setVersions([]));
    return () => {
      alive = false;
    };
  }, [current?.config.id, current?.config.runtime, current?.switch?.state]);
  useEffect(() => {
    if (tab !== "logs" || !current) return;
    let alive = true;
    const read = () =>
      core<string>("logs", { id: current.config.id })
        .then((s) => {
          if (alive) setLogs(s);
        })
        .catch((e) => {
          if (alive) setLogs(d(e));
        });
    void read();
    const t = setInterval(read, 1200);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [tab, current?.config.id]);
  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(() => setNotice(""), 3500);
    return () => clearTimeout(t);
  }, [notice]);
  const action = async (s: Service, a: string) => {
    setPending(true);
    try {
      await core(a, { id: s.config.id });
    } catch (e) {
      setError(shown(e));
    } finally {
      setPending(false);
    }
  };
  /** Move a service to a free port the engine suggested, then start it. */
  const switchPort = async (s: Service, port: number) => {
    setPending(true);
    try {
      await core("save", { config: { ...s.config, port } });
      await core("start", { id: s.config.id });
      setNotice(t("已改用端口 {port}", { port: String(port) }));
    } catch (e) {
      setError(shown(e));
    } finally {
      setPending(false);
      await refresh();
    }
  };
  const switchVersion = async (s: Service, v: VersionChoice) => {
    setSwitchTarget(null);
    setPending(true);
    try {
      await core("switch", {
        id: s.config.id,
        version: `${v.version}+${v.variant}`,
        // The dialog showed what copying the data means.
        allowDataCopy: Boolean(v.copiesData),
      });
    } catch (e) {
      setError(shown(e));
    } finally {
      setPending(false);
    }
  };
  const applyUpdate = async (s: Service) => {
    setUpdateDialog(false);
    setPending(true);
    try {
      await core("update", {
        id: s.config.id,
        allowBreaking: s.update?.change === "breaking",
        allowDataCopy: Boolean(s.update?.copiesData),
      });
    } catch (e) {
      setError(shown(e));
    } finally {
      setPending(false);
    }
  };
  const setUpdatePolicy = async (s: Service, policy: string) => {
    try {
      await core("set_update_policy", { id: s.config.id, policy });
    } catch (e) {
      setError(shown(e));
    }
  };
  const launch = async (s: Service) => {
    if (active(s)) await action(s, "stop");
    else await action(s, "start");
  };
  const removeService = async (config: Config) => {
    setModal(null);
    setRemoval(config);
    setRemovalOptions({ environment: false, models: false, data: false });
    setRemovalPreview(null);
    setRemovalError("");
    setPending(true);
    try {
      setRemovalPreview(
        await core<RemovalPreview>("removal_preview", { id: config.id }),
      );
    } catch (e) {
      setRemovalError(shown(e));
    } finally {
      setPending(false);
    }
  };
  const confirmRemoval = async () => {
    if (!removal || !removalPreview) return;
    setPending(true);
    setRemovalError("");
    try {
      await core("remove", { id: removal.id, options: removalOptions });
      const deletedFiles = Object.values(removalOptions).some(Boolean);
      setRemoval(null);
      setSelected("");
      setTab("overview");
      setLogs("");
      await refresh();
      setNotice(
        deletedFiles ? "服务及所选文件已删除" : "服务登记已删除，文件已保留",
      );
    } catch (e) {
      setRemovalError(shown(e));
    } finally {
      setPending(false);
    }
  };
  const copy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(text);
      setTimeout(() => setCopied(""), 1600);
    } catch {
      setError("复制失败，请手动复制地址");
    }
  };
  /**
   * One click from the catalog or the welcome page: add the release as a
   * service, start installing it at once, and show its page (progress and
   * the steps left). An existing service of that release just opens.
   */
  const installPackage = async (p: Package, version: string) => {
    setPending(true);
    try {
      const { id } = await core<{ id: string }>("add_release", {
        recipe: p.id,
        version,
      });
      let added = await core<Service>("get", { id });
      const isNew = !data?.services.some((s) => s.config.id === id);
      if (isNew && !added.config.installed) {
        await core("install", { id });
        added = await core<Service>("get", { id });
        if (!data?.services.length) setFirstInstall(id);
      }
      await refresh();
      setSelected(id);
      setPage("services");
      setTab("overview");
      setMarketPackage(null);
      if (p.defaultPort && added.config.port !== p.defaultPort)
        setNotice(
          t("默认端口 {port} 已被占用，已改用 {actual}", {
            port: p.defaultPort,
            actual: added.config.port,
          }),
        );
    } catch (e) {
      setError(shown(e));
    } finally {
      setPending(false);
    }
  };
  const link = async (s: Service, target: string) => {
    try {
      await invoke("open_service", { id: s.config.id, target });
    } catch (e) {
      setError(shown(e));
    }
  };
  const importManifest = async () => {
    try {
      const path = await open({
        multiple: false,
        filters: [
          { name: "Launcher manifest", extensions: ["yaml", "yml", "json"] },
        ],
      });
      if (typeof path === "string") {
        const config = await core<Config>("read_manifest", { path });
        setModal(config);
        setNotice("清单已读入，请检查命令后保存。尚未执行。");
      }
    } catch (e) {
      setError(shown(e));
    }
  };
  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!modal) return;
    setPending(true);
    try {
      const { id } = await core<{ id: string }>("save", { config: modal });
      setModal(null);
      setSelected(id);
      setPage("services");
      await refresh();
      setNotice("配置已保存");
    } catch (e) {
      setError(shown(e));
    } finally {
      setPending(false);
    }
  };
  const quit = async () => {
    if (
      data?.services.some(active) &&
      !(await ask(
        t("退出 Flint 将停止所有由它启动的服务，并取消进行中的部署。继续？"),
      ))
    )
      return;
    await invoke("quit_app");
  };
  const status = (s: Service) => (
    <span className={`status ${s.status}`}>
      <i />
      {t(labels[s.status] ?? s.status)}
    </span>
  );
  const packageOf = (c: Config) => data?.catalog.find((p) => p.id === c.recipe);
  const packageName = (c: Config) => packageOf(c)?.name ?? c.recipe;
  const badge = (s: Service) => {
    const p = packageOf(s.config);
    return (
      <div
        className={`app-icon ${builtin(s.config) ? "mineru" : ""}`}
        style={builtin(s.config) && p ? tileStyle(p) : undefined}
      >
        {s.config.recipe === "mineru" ? (
          "M"
        ) : p ? (
          <PackageIcon p={p} />
        ) : (
          <Server size={24} />
        )}
      </div>
    );
  };
  const control = (s: Service, small = false) => {
    const working = ["starting", "installing", "stopping", "removing"].includes(
      s.status,
    );
    return (
      <button
        className={`${small ? "icon-button" : "button"} ${active(s) ? "secondary" : "primary"}`}
        disabled={
          pending ||
          s.status === "stopping" ||
          s.status === "interrupted" ||
          (!active(s) && !s.config.installed) ||
          (!active(s) && builtin(s.config) && !s.config.modelsReady)
        }
        role={small ? "switch" : undefined}
        aria-checked={small ? active(s) : undefined}
        aria-label={`${s.config.name} ${active(s) ? t("停止") : t("启动")}`}
        onClick={() => launch(s)}
        title={active(s) ? t("停止") : t("启动")}
      >
        {small ? (
          <span className={`switch-track ${active(s) ? "on" : ""}`}>
            <span />
          </span>
        ) : working ? (
          <LoaderCircle className="spin" size={16} />
        ) : active(s) ? (
          <Square size={15} />
        ) : (
          <Play size={15} />
        )}
        {!small &&
          (active(s)
            ? s.status === "installing"
              ? t("取消部署")
              : t("停止服务")
            : t("启动服务"))}
      </button>
    );
  };
  if (tray)
    return (
      <div className="tray-shell">
        <header className="tray-head">
          <span className="brand">
            <BrandMark size={23} monochrome />
            Flint
          </span>
          <span className="muted">
            {data?.services.filter((s) => s.status === "running").length ?? 0}{" "}
            {t("个运行中")}
          </span>
          {allButtons("all-buttons")}
          <button className="icon-button" title={t("退出")} onClick={quit}>
            <Power size={16} />
          </button>
        </header>
        {error && (
          <div className="tray-error" onClick={() => setError("")}>
            {d(error)}
          </div>
        )}
        <div className="tray-list">
          {data?.services.map((s) => (
            <div className="tray-service" key={s.config.id}>
              <div className="tray-service-top">
                {badge(s)}
                <div className="tray-info">
                  <strong>{s.config.name}</strong>
                  {status(s)}
                  {s.update && (
                    <span className="update-badge">{t("有可用更新")}</span>
                  )}
                </div>
                {s.config.installed || active(s) ? (
                  control(s, true)
                ) : (
                  <button
                    className="icon-button"
                    title={t("打开主窗口安装")}
                    onClick={() => invoke("show_main")}
                  >
                    <Download size={17} />
                  </button>
                )}
              </div>
              <button
                className="tray-address"
                title={t("复制地址")}
                onClick={() => copy(s.endpoint)}
              >
                {s.endpoint}
                {copied === s.endpoint ? (
                  <Check size={13} />
                ) : (
                  <Copy size={13} />
                )}
              </button>
              {s.stage && <p className="tray-stage">{d(s.stage)}</p>}
            </div>
          ))}
        </div>
        {updateButton("tray-update")}
        <footer>
          <button onClick={() => invoke("show_main")}>
            <LayoutGrid size={16} />
            {t("打开控制台")}
            <ArrowUpRight size={16} />
          </button>
        </footer>
      </div>
    );
  const packages = data?.catalog ?? [];
  const categories = [...new Set(packages.flatMap((p) => p.categories))];
  const query = marketQuery.trim().toLowerCase();
  const shownPackages = packages.filter(
    (p) =>
      (marketCategory === "all" || p.categories.includes(marketCategory)) &&
      (!query ||
        [p.id, p.name, p.description, t(p.description)].some((text) =>
          text.toLowerCase().includes(query),
        )),
  );
  const openPackage = packages.find((p) => p.id === marketPackage);
  const sizes = measuredSizes(
    openPackage?.releases.find((r) => r.version === releaseVersion),
  );
  return (
    <div className="shell">
      <div
        className="titlebar"
        onMouseDown={(e) => {
          if (e.buttons === 1 && !(e.target as HTMLElement).closest("button"))
            void getCurrentWindow().startDragging();
        }}
      >
        <button
          className="text-button"
          onClick={() => invoke("toggle_quick_controls")}
        >
          {t("快捷面板")}
          <LayoutGrid size={13} />
        </button>
      </div>
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark">
            <BrandMark size={27} />
          </div>
          <span>Flint</span>
        </div>
        <nav>
          <button
            className={page === "services" ? "chosen" : ""}
            onClick={() => setPage("services")}
          >
            <LayoutGrid size={18} />
            {t("我的服务")}
            <span className="nav-count">{data?.services.length ?? 0}</span>
          </button>
          <button
            className={page === "market" ? "chosen" : ""}
            onClick={() => {
              setPage("market");
              setMarketPackage(null);
            }}
          >
            <Package size={18} />
            {t("应用市场")}
          </button>
        </nav>
        <div className="sidebar-section">
          <span>{t("服务列表")}</span>
          {allButtons("all-buttons")}
          <button
            className="icon-button"
            title={t("添加服务")}
            onClick={() => setModal(fresh())}
          >
            <Plus size={15} />
          </button>
        </div>
        <div className="sidebar-services">
          {data?.services.map((s) => (
            <button
              key={s.config.id}
              className={
                selected === s.config.id && page === "services"
                  ? "selected"
                  : ""
              }
              onClick={() => {
                setSelected(s.config.id);
                setPage("services");
                setTab("overview");
              }}
            >
              <i className={`dot ${s.status}`} />
              {s.config.name}
              {s.update && (
                <b
                  className="update-dot"
                  title={t("有可用更新：{version}", {
                    version: s.update.version,
                  })}
                />
              )}
              <span>:{s.config.port}</span>
            </button>
          ))}
        </div>
        <div className="sidebar-bottom">
          {updateButton("sidebar-update")}
          <button
            className={page === "settings" ? "chosen" : ""}
            onClick={() => setPage("settings")}
          >
            <Settings2 size={18} />
            {t("设置与存储")}
          </button>
        </div>
      </aside>
      <main>
        <div className="topline">
          <span>
            {page === "market"
              ? t("应用市场")
              : page === "settings"
                ? t("设置")
                : t("我的服务")}
          </span>
          <div className="top-actions">
            <button className="button quiet small" onClick={importManifest}>
              <FolderOpen size={15} />
              {t("导入清单")}
            </button>
            <button
              className="button secondary small"
              onClick={() => setModal(fresh())}
            >
              <Plus size={15} />
              {t("添加服务")}
            </button>
          </div>
        </div>
        {host?.attached && (
          <div className="host-note" role="status">
            <Info size={15} />
            <span>
              {t(
                "这些服务由 flint serve 管理（进程 {pid}）。退出 Flint 不会停止它们；flint serve 退出后，Flint 会自动接管。",
                { pid: String(host.pid ?? "") },
              )}
            </span>
          </div>
        )}
        {!data && (
          <div className="empty">
            <LoaderCircle className="spin" />
            <p>{t("正在连接本地管理核心…")}</p>
          </div>
        )}
        {data && page === "market" && !openPackage && (
          <section className="page-body">
            <h1>{t("应用市场")}</h1>
            <div className="market-tools">
              <input
                className="market-search"
                type="search"
                placeholder={t("搜索应用")}
                aria-label={t("搜索应用")}
                value={marketQuery}
                onChange={(e) => setMarketQuery(e.target.value)}
              />
              {categories.length >= 2 && (
                <div className="market-filters" role="tablist">
                  {["all", ...categories].map((c) => (
                    <button
                      key={c}
                      role="tab"
                      aria-selected={marketCategory === c}
                      className={marketCategory === c ? "chosen" : ""}
                      onClick={() => setMarketCategory(c)}
                    >
                      {c === "all" ? t("全部") : t(`category.${c}`)}
                    </button>
                  ))}
                </div>
              )}
            </div>
            {shownPackages.length === 0 ? (
              <div className="market-empty">
                <p>{t("没有匹配的应用")}</p>
                <button
                  className="text-button"
                  onClick={() =>
                    void invoke("open_issue", {
                      form: "tool",
                      tool: marketQuery,
                    }).catch((e) => setError(shown(e)))
                  }
                >
                  {marketQuery.trim()
                    ? t("请求添加“{name}”", { name: marketQuery.trim() })
                    : t("请求添加工具")}
                </button>
              </div>
            ) : (
              <div className="market-grid">
                {shownPackages.map((p) => {
                  const latest = newestRunnable(p);
                  const added = p.releases.some((r) => r.services.length > 0);
                  return (
                    <button
                      key={p.id}
                      className="package-card"
                      onClick={() => {
                        setMarketPackage(p.id);
                        setReleaseVersion(latest?.version ?? "");
                      }}
                    >
                      <span className="package-initial" style={tileStyle(p)}>
                        <PackageIcon p={p} />
                      </span>
                      <span className="package-title">
                        <strong>{p.name}</strong>
                        {added && (
                          <span className="tag added">{t("已添加")}</span>
                        )}
                      </span>
                      <span className="package-description">
                        {t(p.description)}
                      </span>
                      <span
                        className={
                          p.availability.available
                            ? "package-fit"
                            : "package-fit unavailable"
                        }
                      >
                        {p.availability.available
                          ? t("可在这台电脑上运行 · {variant}", {
                              variant: variantName(p.availability.variant),
                            })
                          : d(p.availability.reason)}
                        {p.availability.verified === false &&
                          ` · ${t("尚未在真实硬件上验证")}`}
                        {(() => {
                          const least = measuredSizes(latest).map(
                            (x) => x.bytes,
                          );
                          return p.availability.available && least.length
                            ? ` · ${t("约 {size}", {
                                size: formatBytes(Math.min(...least)),
                              })}`
                            : "";
                        })()}
                      </span>
                      <span className="package-meta">
                        <span className="tag">{protocolLabel(p.protocol)}</span>
                        {p.categories.map((c) => (
                          <span key={c} className="tag">
                            {t(`category.${c}`)}
                          </span>
                        ))}
                        {latest && (
                          <span className="package-version">
                            v{latest.version}
                          </span>
                        )}
                      </span>
                    </button>
                  );
                })}
              </div>
            )}
            {shownPackages.length > 0 && (
              <p className="market-request">
                {t("没有找到想要的工具？")}
                <button
                  className="text-button"
                  onClick={() =>
                    void invoke("open_issue", {
                      form: "tool",
                      tool: marketQuery,
                    }).catch((e) => setError(shown(e)))
                  }
                >
                  {t("请求添加工具")}
                </button>
              </p>
            )}
          </section>
        )}
        {data && page === "market" && openPackage && (
          <section className="page-body">
            <button
              className="text-button back-button"
              onClick={() => setMarketPackage(null)}
            >
              <ArrowLeft size={14} />
              {t("应用市场")}
            </button>
            <div className="market-card">
              <div
                className="market-cover"
                style={{ background: tileStyle(openPackage).background }}
              >
                <span
                  className="giant-m"
                  style={{ color: tileStyle(openPackage).color }}
                >
                  <PackageIcon p={openPackage} />
                </span>
                <span className="version-chip">v{releaseVersion}</span>
              </div>
              <div className="market-content">
                <div>
                  <h2>{openPackage.name}</h2>
                  <span className="tag">
                    {protocolLabel(openPackage.protocol)}
                  </span>
                  {openPackage.categories.map((c) => (
                    <span key={c} className="tag">
                      {t(`category.${c}`)}
                    </span>
                  ))}
                  <span className={`tag tier-${openPackage.tier}`}>
                    {openPackage.tier === "verified" ? t("已验证") : t("社区")}
                  </span>
                </div>
                <p>{t(openPackage.description)}</p>
                <dl className="package-facts">
                  <dt>{t("来源")}</dt>
                  <dd>
                    {openPackage.tier === "verified"
                      ? t(
                          "已验证：在它列出的每个平台上每周自动测试或近期人工验证",
                        )
                      : t("社区：由贡献者维护")}
                    <small>
                      {openPackage.source === "online"
                        ? t("来自在线目录（{date} 发布）", {
                            date: new Date(
                              (openPackage.indexSerial ?? 0) * 1000,
                            ).toLocaleDateString(),
                          })
                        : t("来自 Flint 内置目录")}
                    </small>
                    {openPackage.tierNote && (
                      <small>{d(openPackage.tierNote)}</small>
                    )}
                  </dd>
                  {(() => {
                    const newest = newestRunnable(openPackage)?.version ?? "";
                    const check = openPackage.checked?.releases[newest];
                    return check?.message ? (
                      <>
                        <dt>{t("检查方式")}</dt>
                        <dd>
                          {d(check.message)}
                          <small>
                            {t("{version}，{platform}", {
                              version: newest,
                              platform: openPackage.checked?.platform ?? "",
                            })}
                          </small>
                        </dd>
                      </>
                    ) : null;
                  })()}
                  <dt>{t("这台电脑")}</dt>
                  <dd
                    className={
                      openPackage.availability.available ? "" : "unavailable"
                    }
                  >
                    {openPackage.availability.available
                      ? t("可以运行 · {variant}", {
                          variant: variantName(
                            openPackage.availability.variant,
                          ),
                        })
                      : d(openPackage.availability.reason)}
                    {openPackage.availability.verified === false && (
                      <small className="unverified">
                        {t(
                          "{note}。如遇问题，可改用 CPU 版本，并在设置中查看硬件信息后反馈。",
                          {
                            note: openPackage.availability.note
                              ? d(openPackage.availability.note)
                              : t("此版本尚未在真实硬件上测试"),
                          },
                        )}
                      </small>
                    )}
                    {openPackage.availability.fallback && (
                      <small className="unverified">
                        {d(openPackage.availability.fallback)}
                      </small>
                    )}
                  </dd>
                  {openPackage.exposes && openPackage.exposes.length > 0 && (
                    <>
                      <dt>{t("提供")}</dt>
                      <dd>
                        {openPackage.exposes
                          .map((e) => t(exposesLabel[e] ?? e))
                          .join(", ")}
                      </dd>
                    </>
                  )}
                  {!!openPackage.uses?.length && (
                    <>
                      <dt>{t("可连接")}</dt>
                      <dd>
                        {openPackage.uses
                          .map((what) =>
                            t("{thing}（{names}）", {
                              thing: t(capabilityLabel[what] ?? what),
                              names: data.catalog
                                .filter((p) => p.provides?.includes(what))
                                .map((p) => p.name)
                                .join(", "),
                            }),
                          )
                          .join("; ")}
                      </dd>
                    </>
                  )}
                  {sizes.length > 0 && (
                    <>
                      <dt>{t("占用空间")}</dt>
                      <dd>
                        {sizes
                          .map(({ tier, bytes }) =>
                            tier
                              ? t("约 {size}（{tier} 模式）", {
                                  size: formatBytes(bytes),
                                  tier: t(`tier.${tier}`),
                                })
                              : t("约 {size}", { size: formatBytes(bytes) }),
                          )
                          .join(", ")}
                      </dd>
                    </>
                  )}
                  {openPackage.license && (
                    <>
                      <dt>{t("许可证")}</dt>
                      <dd>
                        {openPackage.license}
                        {openPackage.licenseNote && (
                          <small className="license-note">
                            {t(openPackage.licenseNote)}
                          </small>
                        )}
                      </dd>
                    </>
                  )}
                </dl>
                {openPackage.releases.length > 1 && (
                  <label>
                    {t("选择 Release")}
                    <select
                      value={releaseVersion}
                      onChange={(e) => setReleaseVersion(e.target.value)}
                    >
                      {openPackage.releases.map((r) => (
                        <option
                          key={r.version}
                          value={r.version}
                          disabled={!!r.unavailable}
                        >
                          {t(r.label)}
                          {r.unavailable ? ` · ${d(r.unavailable)}` : ""}
                          {data.services.some(
                            (s) =>
                              s.config.recipe === openPackage.id &&
                              s.config.version === r.version &&
                              s.config.modelsReady &&
                              s.config.installed,
                          )
                            ? t(" · 已部署")
                            : ""}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                <p className="form-hint">
                  {t(
                    openPackage.releases.find(
                      (r) => r.version === releaseVersion,
                    )?.notes ?? "",
                  )}{" "}
                  {data.services.some((s) => s.config.recipe === openPackage.id)
                    ? t(
                        "要更换已有服务的版本，请在服务页使用“版本”切换。在这里添加会另建一个服务，与原服务并行运行。",
                      )
                    : t("添加后可随时在服务页切换版本。")}
                </p>
                <div className="market-footer">
                  <button
                    className="text-button"
                    onClick={async () => {
                      try {
                        await invoke("open_package", { id: openPackage.id });
                      } catch (e) {
                        setError(shown(e));
                      }
                    }}
                  >
                    {upstreamLabel(openPackage.upstream)}
                    <ArrowUpRight size={14} />
                  </button>
                  <button
                    className="button primary"
                    disabled={
                      pending ||
                      !releaseVersion ||
                      !openPackage.availability.available
                    }
                    onClick={() =>
                      void installPackage(openPackage, releaseVersion)
                    }
                  >
                    {data.services.some(
                      (s) =>
                        s.config.recipe === openPackage.id &&
                        s.config.version === releaseVersion,
                    )
                      ? t("打开服务")
                      : data.services.some(
                            (s) => s.config.recipe === openPackage.id,
                          )
                        ? t("安装为另一个服务")
                        : t("安装")}
                    {data.services.some(
                      (s) =>
                        s.config.recipe === openPackage.id &&
                        s.config.version === releaseVersion,
                    ) ? (
                      <ChevronRight size={15} />
                    ) : (
                      <Download size={15} />
                    )}
                  </button>
                </div>
              </div>
            </div>
          </section>
        )}
        {data && page === "settings" && (
          <section className="page-body">
            <h1>{t("设置与存储")}</h1>
            <div className="settings-card">
              <h3>{t("语言")}</h3>
              <label className="language-setting">
                {t("界面语言")}
                <select
                  value={preferences.language}
                  disabled={languagePending}
                  onChange={(event) =>
                    void changeLanguage(
                      event.target.value as LanguagePreference,
                    )
                  }
                >
                  <option value="system">{t("跟随系统")}</option>
                  <option value="zh-CN">简体中文</option>
                  <option value="en">English</option>
                </select>
              </label>
              <p>{t("立即应用到主窗口和菜单栏，下次启动时保留。")}</p>
              {languagePending && <p role="status">{t("正在保存语言设置…")}</p>}
            </div>
            <div className="settings-card">
              <h3>{t("外观")}</h3>
              <label className="language-setting">
                {t("颜色")}
                <select
                  value={theme}
                  onChange={(event) =>
                    void changeTheme(event.target.value as ThemePreference)
                  }
                >
                  <option value="system">{t("跟随系统")}</option>
                  <option value="light">{t("浅色")}</option>
                  <option value="dark">{t("深色")}</option>
                </select>
              </label>
              <p>{t("主窗口和快捷面板都会使用这个设置。")}</p>
            </div>
            <div className="settings-card update-card">
              <h3>{t("更新")}</h3>
              <p>
                {t("当前版本 {version}", { version })}
                {" · "}
                {update?.state === "checking"
                  ? t("正在检查更新…")
                  : update?.state === "upToDate"
                    ? t("已是最新版本")
                    : update?.state === "available"
                      ? t("发现新版本 {version}", {
                          version: update.version ?? "",
                        })
                      : update?.state === "unconfigured"
                        ? t("此版本未配置更新签名，无法自动更新。")
                        : updating
                          ? updateProgress()
                          : ""}
              </p>
              {update?.state === "failed" && update.error && (
                <p className="update-error" role="alert">
                  {d(update.error)}
                </p>
              )}
              {update?.managedBy === "apt" &&
                update.state === "available" &&
                update.updateCommand && (
                  <div className="apt-update" role="status">
                    <p>{t("在终端运行以下命令安装新版本：")}</p>
                    <div className="apt-command">
                      <code>{update.updateCommand}</code>
                      <button
                        className="icon-button"
                        title={t("复制")}
                        onClick={() => void copy(update.updateCommand ?? "")}
                      >
                        {copied === update.updateCommand ? (
                          <Check size={16} />
                        ) : (
                          <Copy size={16} />
                        )}
                      </button>
                    </div>
                  </div>
                )}
              <div className="update-actions">
                {updateButton("button primary small")}
                <button
                  className="button secondary small"
                  disabled={
                    update?.state === "checking" ||
                    updating ||
                    update?.state === "unconfigured"
                  }
                  onClick={() => void checkForUpdates()}
                >
                  <RefreshCw size={14} />
                  {t("检查更新")}
                </button>
                {update?.releaseUrl && (
                  <button
                    className="button quiet small"
                    onClick={() =>
                      invoke("open_release_notes").catch((e) =>
                        setError(shown(e)),
                      )
                    }
                  >
                    {t("查看发布说明")}
                    <ArrowUpRight size={14} />
                  </button>
                )}
              </div>
              {update?.managedBy === "apt" ? (
                <p>
                  {t(
                    "这个 Flint 通过 apt 安装，更新会随系统的其他更新一起通过 apt 送达。",
                  )}
                </p>
              ) : (
                <>
                  <label className="update-toggle">
                    <input
                      type="checkbox"
                      checked={preferences.checkUpdates ?? true}
                      onChange={(event) =>
                        void toggleUpdateChecks(event.target.checked)
                      }
                    />
                    {t("自动检查更新")}
                  </label>
                  <p>{t("更新从 GitHub 发布页下载，安装前会校验签名。")}</p>
                </>
              )}
            </div>
            <div className="settings-card catalog-card">
              <h3>{t("应用目录")}</h3>
              <p>
                {catalogStatus?.serial
                  ? t("正在使用在线目录（{date} 发布）", {
                      date: new Date(
                        catalogStatus.serial * 1000,
                      ).toLocaleDateString(),
                    })
                  : t("正在使用 Flint 内置目录")}
                {catalogStatus?.checkedAt
                  ? ` · ${t("上次检查：{time}", {
                      time: new Date(
                        catalogStatus.checkedAt * 1000,
                      ).toLocaleString(),
                    })}`
                  : ""}
              </p>
              {catalogStatus?.error && (
                <p className="update-error" role="alert">
                  {d(catalogStatus.error)}
                </p>
              )}
              <div className="update-actions">
                <button
                  className="button secondary small"
                  disabled={catalogChecking}
                  onClick={() => void checkCatalog()}
                >
                  <RefreshCw size={14} />
                  {catalogChecking ? t("正在检查目录…") : t("立即检查目录")}
                </button>
              </div>
              <label className="update-toggle">
                <input
                  type="checkbox"
                  checked={catalogStatus?.online ?? true}
                  onChange={(event) =>
                    void toggleOnlineCatalog(event.target.checked)
                  }
                />
                {t("每天检查在线目录")}
              </label>
              <p>
                {t(
                  "新的应用和版本无需更新 Flint 即可出现。目录从项目网站下载，使用前会校验签名；离线或校验失败时继续使用当前目录。命令行：flint catalog --refresh",
                )}
              </p>
            </div>
            {hardware && (
              <div className="settings-card">
                <h3>{t("硬件")}</h3>
                <dl className="hardware">
                  <dt>{t("系统")}</dt>
                  <dd>
                    {hardware.os} {hardware.arch}
                    {hardware.glibc ? ` · glibc ${hardware.glibc}` : ""}
                    {hardware.memoryBytes
                      ? ` · ${formatBytes(hardware.memoryBytes)}`
                      : ""}
                  </dd>
                  <dt>{t("显卡")}</dt>
                  <dd>
                    {hardware.gpus.length === 0
                      ? t("未检测到显卡")
                      : hardware.gpus
                          .map((g) =>
                            g.vramBytes
                              ? `${g.name} (${formatBytes(g.vramBytes)})`
                              : g.name,
                          )
                          .join(", ")}
                  </dd>
                  <dt>{t("可用运行时")}</dt>
                  <dd>{hardware.variants.join(", ")}</dd>
                </dl>
                <p className="form-hint">
                  {t(
                    "内置应用按这台电脑的硬件选择运行时。命令行：flint doctor",
                  )}
                </p>
              </div>
            )}
            {hardware && (
              <div className="settings-card">
                <h3>{t("命令行")}</h3>
                <p>
                  {hardware.cli?.onPath
                    ? t("新的终端窗口可以直接运行 flint：{path}", {
                        path: hardware.cli.onPath,
                      })
                    : t(
                        "安装后，可以在终端中运行 flint，脚本和编程助手也可以用它管理服务。不需要管理员权限。",
                      )}
                </p>
                {cliNote && <p className="form-hint">{cliNote}</p>}
                <button
                  className="button secondary small"
                  disabled={pending}
                  onClick={() => void installCli()}
                >
                  {hardware.cli?.onPath
                    ? t("重新安装命令行工具")
                    : t("安装命令行工具")}
                </button>
              </div>
            )}
            <div className="settings-card">
              <h3>{t("报告问题")}</h3>
              <p>
                {t(
                  "诊断信息包含版本、硬件检查、各服务的状态和最近的日志，密钥和个人目录已隐藏。提交 GitHub 问题时请附上它，发送前请先看一遍。",
                )}
              </p>
              <div className="button-row">
                <button
                  className="button secondary small"
                  onClick={async () => {
                    try {
                      const { text } = await core<{ text: string }>(
                        "diagnostics",
                        { host: "desktop" },
                      );
                      await navigator.clipboard.writeText(text);
                      setNotice(t("诊断信息已复制"));
                    } catch (e) {
                      setError(shown(e));
                    }
                  }}
                >
                  <Copy size={14} />
                  {t("复制诊断信息")}
                </button>
                <button
                  className="button secondary small"
                  onClick={async () => {
                    try {
                      const path = await invoke<string>("save_diagnostics");
                      setNotice(t("已保存到 {path}", { path }));
                    } catch (e) {
                      setError(shown(e));
                    }
                  }}
                >
                  {t("保存为文件")}
                </button>
                <button
                  className="text-button"
                  onClick={() => void invoke("open_issue")}
                >
                  {t("在 GitHub 上报告问题")}
                </button>
              </div>
            </div>
            <div className="settings-card">
              <h3>{t("数据目录")}</h3>
              <code className="path">{data.dataRoot}</code>
              <button
                className="button secondary small"
                onClick={() => copy(data.dataRoot)}
              >
                <Copy size={14} />
                {t("复制路径")}
              </button>
              <div className="storage-grid">
                <div>
                  <strong>runtimes/</strong>
                  <span>{t("应用独立环境")}</span>
                </div>
                <div>
                  <strong>models/</strong>
                  <span>{t("持久模型文件")}</span>
                </div>
                <div>
                  <strong>instances/</strong>
                  <span>{t("服务配置与日志")}</span>
                </div>
                <div>
                  <strong>cache/</strong>
                  <span>{t("可重新获取的缓存")}</span>
                </div>
              </div>
            </div>
            <div className="settings-card runtimes-card">
              <h3>{t("运行时")}</h3>
              <p>
                {t(
                  "内置应用的各个版本安装在这里，可被多个服务共用。切换版本不会删除旧版本；不再使用的版本可以在这里删除以释放空间。",
                )}
              </p>
              {runtimes === null ? (
                <p>{t("正在统计占用空间…")}</p>
              ) : runtimes.length === 0 ? (
                <p>{t("还没有安装任何运行时。")}</p>
              ) : (
                <table className="runtime-table">
                  <thead>
                    <tr>
                      <th>{t("应用与版本")}</th>
                      <th>{t("占用空间")}</th>
                      <th>{t("使用者")}</th>
                      <th>{t("最近使用")}</th>
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {runtimes.map((r) => {
                      const users = r.services.map(
                        (id) =>
                          data.services.find((s) => s.config.id === id)?.config
                            .name ?? id,
                      );
                      const working = runtimeOp === r.id || r.busy;
                      return (
                        <tr key={r.id}>
                          <td>
                            <strong>
                              {r.name} {r.version}
                            </strong>
                            <small>
                              {r.variant.toUpperCase()}
                              {!r.installed && ` · ${t("未完成安装")}`}
                              {r.upToDate === false && ` · ${t("有可用更新")}`}
                            </small>
                          </td>
                          <td>
                            {formatBytes(r.totalBytes)}
                            {r.models && <small>{t("含模型")}</small>}
                          </td>
                          <td>
                            {users.length
                              ? t("{count} 个服务", {
                                  count: String(users.length),
                                })
                              : r.state === "switchBack"
                                ? t("保留用于切换回去")
                                : t("未使用")}
                            {users.length > 0 && (
                              <small>{users.join(", ")}</small>
                            )}
                          </td>
                          <td>
                            {r.lastUsed
                              ? new Date(r.lastUsed * 1000).toLocaleDateString(
                                  preferences.locale,
                                )
                              : t("从未")}
                          </td>
                          <td className="runtime-actions">
                            {working ? (
                              <LoaderCircle className="spin" size={15} />
                            ) : (
                              <>
                                {r.upToDate === false && (
                                  <button
                                    className="text-button"
                                    disabled={!!runtimeOp}
                                    onClick={() =>
                                      void runtimeAction(
                                        r.id,
                                        "runtime_update",
                                        { runtime: r.id },
                                        () => setNotice(t("已更新")),
                                      )
                                    }
                                  >
                                    {t("更新运行时")}
                                  </button>
                                )}
                                <button
                                  className="text-button"
                                  disabled={!!runtimeOp}
                                  title={t("删除后按依赖锁重新安装")}
                                  onClick={() =>
                                    void runtimeAction(
                                      r.id,
                                      "runtime_repair",
                                      { runtime: r.id },
                                      () => setNotice(t("已修复")),
                                    )
                                  }
                                >
                                  {t("修复")}
                                </button>
                                <button
                                  className="text-button danger"
                                  disabled={!!runtimeOp || users.length > 0}
                                  title={
                                    users.length
                                      ? t(
                                          "正在被服务使用，先切换或删除这些服务",
                                        )
                                      : t("删除此运行时")
                                  }
                                  onClick={() =>
                                    void removeVersion(
                                      r,
                                      r.state === "switchBack",
                                    )
                                  }
                                >
                                  {t("删除")}
                                </button>
                              </>
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              )}
              {(() => {
                const unused = (runtimes ?? []).filter(
                  (r) => r.services.length === 0,
                );
                const bytes = unused.reduce((sum, r) => sum + r.totalBytes, 0);
                return unused.length > 0 ? (
                  <button
                    className="button secondary small"
                    disabled={!!runtimeOp}
                    onClick={async () =>
                      (await ask(
                        t(
                          "删除 {count} 个未使用的运行时及其专用模型，约释放 {size}？服务数据会保留。",
                          {
                            count: String(unused.length),
                            size: formatBytes(bytes),
                          },
                        ),
                      )) &&
                      void runtimeAction(
                        "unused",
                        "runtime_remove",
                        { unused: true },
                        (result) =>
                          setNotice(
                            t("已释放 {size}", {
                              size: formatBytes(
                                (result as { freedBytes: number }).freedBytes,
                              ),
                            }),
                          ),
                      )
                    }
                  >
                    <Trash2 size={14} />
                    {t("删除未使用的运行时（{size}）", {
                      size: formatBytes(bytes),
                    })}
                  </button>
                ) : null;
              })()}
              <p className="form-hint">
                {t("命令行：flint runtime ls | get | update | repair | rm")}
              </p>
            </div>
            <div className="settings-card">
              <h3>{t("窗口与后台")}</h3>
              <label className="update-toggle">
                <input
                  type="checkbox"
                  checked={loginLaunch ?? false}
                  disabled={loginLaunch === null}
                  onChange={(event) =>
                    void toggleLoginLaunch(event.target.checked)
                  }
                />
                {t("登录系统时在后台启动 Flint")}
              </label>
              <p>
                {t(
                  "开机登录后 Flint 只在菜单栏或托盘中运行，不打开窗口，并启动设为“随 Flint 启动”的服务。",
                )}
              </p>
              <p>
                {t(
                  "macOS 关闭主窗口后只保留菜单栏图标，服务继续运行。打开主窗口时恢复 Dock 图标。",
                )}
              </p>
              <p>
                {t(
                  "明确退出会停止受管服务。进程意外中断时保留诊断记录，不接管其他应用。",
                )}
              </p>
              <button className="button secondary" onClick={quit}>
                <Power size={15} />
                {t("停止服务并退出")}
              </button>
            </div>
            <p className="footnote">
              Flint {version} {t("· 预览版 · macOS、Windows、Linux")}
            </p>
          </section>
        )}
        {data && page === "services" && !current && (
          <section className="page-body welcome">
            <h1>{t("欢迎使用 Flint")}</h1>
            <p className="lead">
              {t(
                "Flint 在这台电脑上安装本地 AI 工具，并把它们作为服务运行，给你的应用和 Agent 一个可以直接调用的地址。",
              )}
            </p>
            <h3 className="section-label">{t("适合这台电脑")}</h3>
            {hardware && (
              <p className="welcome-machine">
                {[
                  { macos: "macOS", windows: "Windows", linux: "Linux" }[
                    hardware.os
                  ] ?? hardware.os,
                  hardware.variants
                    .filter((v) => v !== "cpu")
                    .map(variantName)
                    .join(", ") || "CPU",
                  hardware.memoryBytes
                    ? t("{size} 内存", {
                        size: formatBytes(hardware.memoryBytes),
                      })
                    : "",
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </p>
            )}
            <div className="welcome-grid">
              {suggestFor(packages, hardware).map((p) => {
                const latest = newestRunnable(p);
                const size = measuredSizes(latest).map((x) => x.bytes);
                return (
                  <div key={p.id} className="welcome-card">
                    <span className="package-initial" style={tileStyle(p)}>
                      <PackageIcon p={p} />
                    </span>
                    <strong>{p.name}</strong>
                    <span className="package-description">
                      {t(p.description)}
                    </span>
                    <span className="package-fit">
                      {size.length
                        ? t("约 {size}", {
                            size: formatBytes(Math.min(...size)),
                          })
                        : variantName(p.availability.variant)}
                    </span>
                    <button
                      className="button primary small"
                      disabled={pending || !latest}
                      onClick={() =>
                        latest && void installPackage(p, latest.version)
                      }
                    >
                      <Download size={14} />
                      {t("安装")}
                    </button>
                  </div>
                );
              })}
            </div>
            <div className="actions">
              <button
                className="button secondary"
                onClick={() => setPage("market")}
              >
                <Package size={16} />
                {t("浏览应用市场")}
              </button>
              <button
                className="button quiet"
                onClick={() => setModal(fresh())}
              >
                <Plus size={16} />
                {t("添加我自己的应用")}
              </button>
            </div>
          </section>
        )}
        {data && page === "services" && current && (
          <section className="page-body service-detail">
            <div className="service-heading">
              {badge(current)}
              <div className="service-title">
                <h1>{current.config.name}</h1>
                {builtin(current.config) && (
                  <span className="version-chip inline">
                    {current.config.version}
                  </span>
                )}
              </div>
              <div className="heading-status">{status(current)}</div>
            </div>
            <div className="tabs">
              <button
                className={tab === "overview" ? "active" : ""}
                onClick={() => setTab("overview")}
              >
                {t("概览")}
              </button>
              <button
                className={tab === "logs" ? "active" : ""}
                onClick={() => setTab("logs")}
              >
                {t("运行日志")}
              </button>
            </div>
            {tab === "logs" ? (
              <div className="logs-panel">
                <div>
                  <span>
                    <Terminal size={15} />
                    {t("服务输出")}
                  </span>
                  <button
                    className="text-button"
                    onClick={() => link(current, "logs")}
                  >
                    <FolderOpen size={14} />
                    {t("打开日志文件")}
                  </button>
                </div>
                <pre>
                  {logs || t("尚无日志。安装或启动后，输出会显示在这里。")}
                </pre>
              </div>
            ) : (
              <>
                <div className="endpoint-card">
                  <div className="endpoint-label">
                    <span className="section-label">{t("服务端点")}</span>
                    <span className="tag">
                      {current.config.protocol === "mcp-http"
                        ? "MCP · HTTP"
                        : "HTTP API"}{" "}
                      · localhost
                    </span>
                  </div>
                  <div className="endpoint-row">
                    <code>{current.endpoint}</code>
                    <button
                      className="icon-button"
                      title={t("复制服务地址")}
                      onClick={() => copy(current.endpoint)}
                    >
                      {copied === current.endpoint ? (
                        <Check size={19} />
                      ) : (
                        <Copy size={19} />
                      )}
                    </button>
                  </div>
                  <div className="endpoint-footer">
                    <span>
                      {current.status === "running"
                        ? current.config.protocol === "mcp-http"
                          ? t("初始化通过 · 持续检查端口存活")
                          : t("API 检查通过")
                        : current.config.installed
                          ? t("启动后即可使用此地址")
                          : t("完成部署后，服务会在这里启动")}
                    </span>
                    <span className="open-links">
                      {current.status === "running" &&
                        current.usage?.open.map((o, i) => (
                          <button
                            key={o.url}
                            className="text-button"
                            title={o.url}
                            onClick={() => link(current, `open:${i}`)}
                          >
                            {t("打开{label}", { label: t(o.label) })}
                            <ArrowUpRight size={14} />
                          </button>
                        ))}
                    </span>
                  </div>
                </div>
                {!!current.usage?.examples.length &&
                  current.config.installed && (
                    <div
                      className={
                        firstInstall === current.config.id
                          ? "use-it first"
                          : "use-it"
                      }
                    >
                      {firstInstall === current.config.id && (
                        <div className="first-hint" role="status">
                          <Check size={15} />
                          <span>
                            {current.status === "running"
                              ? t("它已在运行。复制下面的示例即可开始使用。")
                              : t(
                                  "安装完成。点击“启动服务”，然后复制下面的示例即可开始使用。",
                                )}
                          </span>
                          <button
                            className="icon-button"
                            title={t("知道了")}
                            onClick={() => setFirstInstall(null)}
                          >
                            <X size={14} />
                          </button>
                        </div>
                      )}
                      <span className="section-label">{t("如何使用")}</span>
                      {current.status !== "running" && (
                        <p>{t("启动服务后，可以这样使用它：")}</p>
                      )}
                      {current.usage.examples.map((x) => (
                        <div className="example" key={x.title}>
                          <div className="example-head">
                            <span>{t(x.title)}</span>
                            <button
                              className="icon-button"
                              title={t("复制")}
                              onClick={() => copy(x.text)}
                            >
                              {copied === x.text ? (
                                <Check size={16} />
                              ) : (
                                <Copy size={16} />
                              )}
                            </button>
                          </div>
                          <pre>{x.text}</pre>
                          {x.title === "MCP client config" && (
                            <small>
                              {t(
                                "粘贴到支持 Streamable HTTP 的 MCP 客户端配置中（如 Claude、Cursor、VS Code）。",
                              )}
                            </small>
                          )}
                        </div>
                      ))}
                      <div className="agent-link">
                        <button
                          className="text-button"
                          onClick={() =>
                            void invoke("open_agent_guide").catch((e) =>
                              setError(shown(e)),
                            )
                          }
                        >
                          {t("让智能体使用它")}
                          <ArrowUpRight size={13} />
                        </button>
                        <small>
                          {t(
                            "给编程智能体的说明：用 flint 命令查找、启动和调用这里的服务。也可以让智能体运行 flint agent-guide。",
                          )}
                        </small>
                      </div>
                    </div>
                  )}
                {packageOf(current.config)?.uses?.map((what) => {
                  const link = current.config.connections?.[what];
                  const other = data?.services.find(
                    (s) => s.config.id === link?.service,
                  );
                  const offers = (data?.services ?? []).filter(
                    (s) =>
                      s.config.id !== current.config.id &&
                      packageOf(s.config)?.provides?.includes(what),
                  );
                  const makers = (data?.catalog ?? []).filter((p) =>
                    p.provides?.includes(what),
                  );
                  const moved =
                    other &&
                    link?.url !== `http://127.0.0.1:${other.config.port}`;
                  return (
                    <div className="connect-box" key={what}>
                      <span className="section-label">
                        {t("使用 {thing}", {
                          thing: t(capabilityLabel[what] ?? what),
                        })}
                      </span>
                      {other ? (
                        <>
                          <div className="connect-row">
                            <Link2 size={15} />
                            <span>
                              {t("已连接到 {name}", {
                                name: other.config.name,
                              })}
                              <small>{link?.url}</small>
                            </span>
                            <button
                              className="text-button"
                              onClick={() => void connect(current, what, null)}
                            >
                              {t("断开")}
                            </button>
                          </div>
                          {moved && (
                            <p className="connect-note">
                              {t(
                                "{name} 已改用端口 {port}，{self} 下次启动时会使用新地址。",
                                {
                                  name: other.config.name,
                                  port: String(other.config.port),
                                  self: current.config.name,
                                },
                              )}
                            </p>
                          )}
                          {other.status !== "running" &&
                            other.status !== "starting" && (
                              <p className="connect-note">
                                {t("{name} 没有运行。", {
                                  name: other.config.name,
                                })}
                                {other.config.installed && (
                                  <button
                                    className="text-button"
                                    disabled={pending}
                                    onClick={() => void action(other, "start")}
                                  >
                                    {t("启动 {name}", {
                                      name: other.config.name,
                                    })}
                                  </button>
                                )}
                              </p>
                            )}
                        </>
                      ) : offers.length ? (
                        <div className="connect-row">
                          {offers.map((o) => (
                            <button
                              key={o.config.id}
                              className="button secondary small"
                              onClick={() =>
                                void connect(current, what, o.config.id)
                              }
                            >
                              <Link2 size={14} />
                              {t("连接到 {name}", { name: o.config.name })}
                            </button>
                          ))}
                        </div>
                      ) : (
                        <p className="connect-note">
                          {t(
                            "还没有提供它的服务。可以从应用市场添加：{names}",
                            {
                              names: makers.map((p) => p.name).join(", "),
                            },
                          )}
                          <button
                            className="text-button"
                            onClick={() => setPage("market")}
                          >
                            {t("浏览应用市场")}
                          </button>
                        </p>
                      )}
                    </div>
                  );
                })}
                {current.stage && (
                  <div className="progress">
                    <LoaderCircle className="spin" size={17} />
                    <span>{d(current.stage)}</span>
                    <button
                      className="text-button"
                      onClick={() => setTab("logs")}
                    >
                      {t("查看日志")}
                      <ChevronRight size={14} />
                    </button>
                  </div>
                )}
                {current.status === "installing" &&
                  (packageOf(current.config)?.installSteps?.length ?? 0) > 1 &&
                  (() => {
                    // Step 0 installs the runtime; recipe steps report
                    // "step N of M" after it.
                    const n = Number(current.stage?.params?.step ?? 0) || 0;
                    return (
                      <ol className="install-steps">
                        {packageOf(current.config)?.installSteps?.map(
                          (step, i) => (
                            <li
                              key={i}
                              className={
                                i < n ? "done" : i === n ? "current" : ""
                              }
                            >
                              {i < n ? (
                                <Check size={13} />
                              ) : i === n ? (
                                <LoaderCircle className="spin" size={13} />
                              ) : (
                                <span className="pending-dot" />
                              )}
                              <code>{step}</code>
                            </li>
                          ),
                        )}
                      </ol>
                    );
                  })()}
                {current.error && (
                  <div className="service-error">
                    <AlertCircle size={18} />
                    <div>
                      {d(current.error)}
                      {(() => {
                        // A GPU build that fails to start: offer the CPU one.
                        const cpu = !active(current) && cpuChoice(current);
                        return cpu ? (
                          <button
                            className="text-button"
                            disabled={pending}
                            onClick={() => setSwitchTarget(cpu)}
                          >
                            {t("改用 CPU 版本")}
                          </button>
                        ) : null;
                      })()}
                      {current.status === "interrupted" && (
                        <button
                          className="text-button"
                          onClick={() => action(current, "acknowledge")}
                        >
                          {t("已确认旧进程结束，清除记录")}
                        </button>
                      )}
                      {typeof current.error.params?.suggestedPort ===
                        "string" &&
                        !active(current) && (
                          <button
                            className="text-button"
                            disabled={pending}
                            onClick={() =>
                              switchPort(
                                current,
                                Number(current.error?.params.suggestedPort),
                              )
                            }
                          >
                            {t("改用端口 {port} 并启动", {
                              port: String(current.error.params.suggestedPort),
                            })}
                          </button>
                        )}
                      {current.error.params?.retry === "resume" &&
                        !active(current) && (
                          <>
                            {current.error.code === "fail_disk_full" && (
                              <button
                                className="text-button"
                                onClick={() => {
                                  setPage("settings");
                                  void loadRuntimes();
                                }}
                              >
                                {t("查看运行时占用")}
                              </button>
                            )}
                            <button
                              className="text-button"
                              disabled={pending}
                              onClick={() =>
                                action(
                                  current,
                                  current.config.installed
                                    ? "start"
                                    : "install",
                                )
                              }
                            >
                              {t("重试")}
                            </button>
                          </>
                        )}
                      {builtin(current.config) &&
                        !current.config.installed &&
                        !active(current) && (
                          <button
                            className="text-button"
                            onClick={async () => {
                              try {
                                const { text } = await core<{ text: string }>(
                                  "diagnostics",
                                  { host: "desktop" },
                                );
                                await navigator.clipboard.writeText(text);
                                await invoke("open_issue", {
                                  form: "install",
                                  tool: `${packageOf(current.config)?.name ?? current.config.name} ${current.config.version}`,
                                });
                                setNotice(
                                  t("诊断信息已复制，请粘贴到 GitHub 表单中"),
                                );
                              } catch (e) {
                                setError(shown(e));
                              }
                            }}
                          >
                            {t("报告安装失败")}
                          </button>
                        )}
                    </div>
                  </div>
                )}
                <div className="detail-grid">
                  <div>
                    <label>{t("监听端口")}</label>
                    <strong>
                      {current.config.port}
                      <button
                        className="text-button"
                        disabled={
                          active(current) || current.status === "interrupted"
                        }
                        onClick={() => setModal({ ...current.config })}
                      >
                        {t("修改")}
                        <Settings2 size={13} />
                      </button>
                    </strong>
                  </div>
                  {builtin(current.config) ? (
                    <div>
                      <label htmlFor="version-select">{t("版本")}</label>
                      <strong>
                        {versions.length > 0 ? (
                          <select
                            id="version-select"
                            className="version-select"
                            value={current.config.runtime ?? ""}
                            disabled={
                              pending ||
                              current.switch?.state === "switching" ||
                              [
                                "installing",
                                "stopping",
                                "removing",
                                "interrupted",
                              ].includes(current.status)
                            }
                            onChange={(e) => {
                              const v = versions.find(
                                (x) => x.runtime === e.target.value,
                              );
                              if (v && !v.current) setSwitchTarget(v);
                            }}
                          >
                            {versions.map((v) => (
                              <option
                                key={v.runtime}
                                value={v.runtime}
                                disabled={!!v.unavailable}
                              >
                                {v.version} · {variantName(v.variant)}
                                {v.unavailable ? ` · ${d(v.unavailable)}` : ""}
                                {v.bytes
                                  ? ` · ${t("约 {size}", { size: formatBytes(v.bytes) })}`
                                  : ""}
                                {v.installed ? t(" · 已安装") : ""}
                                {v.previous ? t(" · 上一个版本") : ""}
                              </option>
                            ))}
                          </select>
                        ) : (
                          current.config.version
                        )}
                      </strong>
                      {versions.some((v) => v.onDisk) && (
                        <button
                          className="text-button"
                          onClick={() => setManageVersions(true)}
                        >
                          {t("管理已安装的版本")}
                        </button>
                      )}
                    </div>
                  ) : (
                    <div>
                      <label>{t("运行环境")}</label>
                      <strong>{t("已有项目环境")}</strong>
                      <small>{t("保留项目原有文件")}</small>
                    </div>
                  )}
                  <div>
                    <label>{t("部署状态")}</label>
                    <strong>
                      {current.status === "installing"
                        ? t("部署中")
                        : !current.config.installed
                          ? t("未安装")
                          : current.config.recipe === "mineru" &&
                              !current.config.modelsReady
                            ? t("模型待准备")
                            : builtin(current.config) &&
                                !current.config.modelsReady
                              ? t("需要选择模型")
                              : t("已准备")}
                    </strong>
                    <small>
                      {current.config.recipe === "mineru"
                        ? {
                            standard: t("标准解析 · 含 VLM"),
                            basic: t("基础解析 · OCR"),
                            flash: t("轻量模式 · 无模型预下载"),
                          }[current.config.tier]
                        : builtin(current.config)
                          ? variantName(runtimeVariant(current.config))
                          : t("由你提供启动命令")}
                    </small>
                    {(() => {
                      // Falling back to the CPU build is always one click.
                      const cpu = cpuChoice(current);
                      return cpu ? (
                        <button
                          className="text-button"
                          disabled={pending}
                          onClick={() => setSwitchTarget(cpu)}
                        >
                          {t("改用 CPU 版本")}
                        </button>
                      ) : null;
                    })()}
                  </div>
                </div>
                {current.update && current.switch?.state !== "switching" && (
                  <div className="switch-note update" role="status">
                    <Download size={16} />
                    <span>
                      {t("有可用更新：{version}", {
                        version: current.update.version,
                      })}
                      {current.update.change === "breaking" &&
                        ` · ${t("接口有变化")}`}
                    </span>
                    <button
                      className="text-button"
                      disabled={pending}
                      onClick={() => setUpdateDialog(true)}
                    >
                      {t("查看并更新")}
                    </button>
                  </div>
                )}
                {current.switch?.state === "switching" && (
                  <div className="switch-note" role="status">
                    <LoaderCircle className="spin" size={16} />
                    <span>
                      {t("正在切换到 {version}…", {
                        version: runtimeVersion(current.switch.to),
                      })}{" "}
                      {current.stage && d(current.stage)}
                    </span>
                  </div>
                )}
                {current.switch?.state === "switched" && (
                  <div className="switch-note done" role="status">
                    <Check size={16} />
                    <span>
                      {current.switch.verified
                        ? t("已切换到 {version}，检查通过。", {
                            version: runtimeVersion(current.switch.to),
                          })
                        : t("已切换到 {version}，下次启动时检查。", {
                            version: runtimeVersion(current.switch.to),
                          })}{" "}
                      {current.switch.freshData &&
                        t("此版本使用单独的数据文件夹，原来的数据已保留。")}
                    </span>
                    {(() => {
                      const back = versions.find(
                        (v) => v.runtime === current.switch?.from,
                      );
                      if (!back) return null;
                      // A removed version is no longer there to switch back
                      // to: offer it as a switch that downloads it again.
                      return (
                        <button
                          className="text-button"
                          disabled={
                            pending ||
                            (active(current) && current.status !== "running")
                          }
                          onClick={() =>
                            back.installed
                              ? void switchVersion(current, back)
                              : setSwitchTarget(back)
                          }
                        >
                          {back.installed
                            ? t("切换回 {version}", {
                                version: runtimeVersion(back.runtime),
                              })
                            : t("切换到 {version}（需重新下载）", {
                                version: runtimeVersion(back.runtime),
                              })}
                        </button>
                      );
                    })()}
                  </div>
                )}
                {(current.switch?.state === "rolled_back" ||
                  current.switch?.state === "failed") &&
                  current.switch.error &&
                  current.error?.code !== current.switch.error.code && (
                    <div className="service-error">
                      <AlertCircle size={18} />
                      <div>{d(current.switch.error)}</div>
                    </div>
                  )}
                {packageOf(current.config)?.options?.map((o) => (
                  <label
                    className="update-toggle auto-start-toggle"
                    key={o.name}
                  >
                    <input
                      type="checkbox"
                      checked={current.config.options?.[o.name] ?? o.default}
                      disabled={current.status === "removing"}
                      onChange={(event) =>
                        void setOption(current, o.name, event.target.checked)
                      }
                    />
                    {t(o.label)}
                    {o.help && <small>{t(o.help)}</small>}
                  </label>
                ))}
                <label className="update-toggle auto-start-toggle">
                  <input
                    type="checkbox"
                    checked={current.config.autoStart ?? false}
                    disabled={current.status === "removing"}
                    onChange={(event) =>
                      void toggleAutoStart(current, event.target.checked)
                    }
                  />
                  {t("随 Flint 启动")}
                  <small>
                    {t("Flint 启动时（包括登录后在后台启动）自动启动此服务")}
                  </small>
                </label>
                <label className="update-toggle auto-start-toggle">
                  <input
                    type="checkbox"
                    checked={
                      current.config.restartOnFailure ??
                      current.config.recipe !== "custom"
                    }
                    disabled={current.status === "removing"}
                    onChange={(event) =>
                      void toggleRestart(current, event.target.checked)
                    }
                  />
                  {t("意外停止时自动重启")}
                  <small>
                    {t(
                      "运行中的服务意外退出时自动重新启动；短时间内反复失败时会停止重试并说明原因",
                    )}
                  </small>
                </label>
                <label className="update-toggle auto-start-toggle">
                  <input
                    type="checkbox"
                    checked={!current.config.skipStartAll}
                    disabled={current.status === "removing"}
                    onChange={(event) =>
                      void toggleStartAll(current, event.target.checked)
                    }
                  />
                  {t("包含在“全部启动”中")}
                  <small>
                    {t(
                      "“全部启动”会启动所有已安装的服务，它所使用的服务会先启动",
                    )}
                  </small>
                </label>
                {builtin(current.config) && (
                  <label className="update-policy">
                    {t("新版本")}
                    <select
                      value={current.config.updatePolicy ?? "notify"}
                      onChange={(e) =>
                        void setUpdatePolicy(current, e.target.value)
                      }
                    >
                      <option value="notify">{t("提醒我")}</option>
                      <option value="auto-patch">
                        {t("自动安装补丁更新")}
                      </option>
                      <option value="off">{t("不提醒")}</option>
                    </select>
                  </label>
                )}
                <div className="actions">
                  {(!current.config.installed ||
                    (current.config.recipe === "mineru" &&
                      !current.config.modelsReady)) &&
                  !active(current) ? (
                    <button
                      className="button primary"
                      disabled={pending || current.status === "interrupted"}
                      onClick={() => action(current, "install")}
                    >
                      <Download size={16} />
                      {current.config.recipe === "mineru"
                        ? current.config.installed
                          ? t("继续部署")
                          : t("安装 MinerU")
                        : builtin(current.config)
                          ? t("安装 {name}", {
                              name: packageName(current.config),
                            })
                          : t("安装项目依赖")}
                    </button>
                  ) : !current.config.modelsReady &&
                    builtin(current.config) &&
                    !active(current) ? (
                    <button
                      className="button primary"
                      disabled={pending || current.status === "interrupted"}
                      onClick={() => setModal({ ...current.config })}
                    >
                      <Settings2 size={16} />
                      {t("选择模型")}
                    </button>
                  ) : (
                    control(current)
                  )}
                  {!active(current) && current.status !== "interrupted" && (
                    <button
                      className="button secondary"
                      onClick={() => setModal({ ...current.config })}
                    >
                      <Settings2 size={16} />
                      {t("配置服务")}
                    </button>
                  )}
                  {builtin(current.config) &&
                    (packageOf(current.config)?.releases.length ?? 0) > 1 && (
                      <button
                        className="button quiet"
                        title={t("另建一个服务运行其他版本，使用自己的端口")}
                        onClick={() => {
                          const p = packageOf(current.config);
                          setPage("market");
                          setMarketPackage(current.config.recipe);
                          setReleaseVersion(
                            p?.releases.find(
                              (r) =>
                                r.version !== current.config.version &&
                                !r.unavailable,
                            )?.version ??
                              (p && newestRunnable(p)?.version) ??
                              "",
                          );
                        }}
                      >
                        <Plus size={16} />
                        {t("并行运行其他版本")}
                      </button>
                    )}
                  <button
                    className="button quiet"
                    onClick={() => setTab("logs")}
                  >
                    <Terminal size={16} />
                    {t("查看日志")}
                  </button>
                  <button
                    className="button quiet danger"
                    disabled={
                      pending ||
                      current.status === "removing" ||
                      current.status === "interrupted"
                    }
                    title={
                      active(current)
                        ? t("删除前会自动停止服务")
                        : current.status === "interrupted"
                          ? t("请先处理上次中断记录")
                          : t("删除服务，可选择卸载环境和模型")
                    }
                    onClick={() => removeService(current.config)}
                  >
                    <Trash2 size={16} />
                    {t("删除服务")}
                  </button>
                </div>
                {!!current.config.installSteps?.length && (
                  <details className="command-details">
                    <summary>{t("安装步骤（在项目工作目录执行）")}</summary>
                    <pre>
                      {JSON.stringify(current.config.installSteps, null, 2)}
                    </pre>
                    <button
                      className="button secondary"
                      disabled={
                        pending ||
                        active(current) ||
                        current.status === "interrupted"
                      }
                      onClick={() => action(current, "install")}
                    >
                      {t("重新执行安装")}
                    </button>
                  </details>
                )}
                {current.config.appId && (
                  <p className="form-hint">
                    {current.config.appId} · {current.config.version}
                  </p>
                )}
                <details className="command-details">
                  <summary>
                    <Terminal size={14} />
                    {t("启动命令")}
                    <ChevronRight size={14} />
                  </summary>
                  <pre>{current.commandPreview}</pre>
                  <p>{t("停止由 Flint 处理，无需提供 stop command。")}</p>
                </details>
                {(builtin(current.config)
                  ? !current.config.installed || !current.config.modelsReady
                  : current.config.command.includes("${port}")) && (
                  <div className="quiet-note">
                    <Server size={16} />
                    <span>
                      {builtin(current.config)
                        ? t("首次部署会下载依赖和模型。")
                        : t(
                            "命令中的 ${port} 会替换为上方端口；仅填写端口不会改变程序本身的行为。",
                          )}
                    </span>
                  </div>
                )}
              </>
            )}
          </section>
        )}
      </main>
      {notice && (
        <div className="toast">
          <Check size={16} />
          {t(notice)}
        </div>
      )}
      {error && (
        <div className="error-toast" role="alert">
          <AlertCircle size={18} />
          <span>{d(error)}</span>
          <button
            className="icon-button"
            onClick={() => setError("")}
            title={t("关闭")}
          >
            <X size={16} />
          </button>
        </div>
      )}
      {updateDialog && current?.update && (
        <div className="modal-backdrop">
          <section
            className="modal removal-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="update-title"
            onKeyDown={(event) => {
              if (event.key === "Escape") setUpdateDialog(false);
            }}
          >
            <header>
              <h2 id="update-title">
                {t("将 {name} 更新到 {version}？", {
                  name: current.config.name,
                  version: current.update.version,
                })}
              </h2>
            </header>
            {current.update.copiesData && (
              <p className="removal-error" role="alert">
                {t(
                  "{version} 会单向升级数据：Flint 先复制一份当前数据给它用，{current} 保留原数据。切换后所做的更改不会带回 {current}。",
                  {
                    version: current.update.version,
                    current: current.config.version,
                  },
                )}
              </p>
            )}
            {current.update.change === "breaking" && (
              <p className="removal-error" role="alert">
                {t(
                  "此更新会改变接口。调用此服务的程序（例如插件或脚本）可能需要更新后才能继续使用。",
                )}
              </p>
            )}
            <ul className="switch-facts">
              {current.update.releases.map((r) => (
                <li key={r.version}>
                  <strong>{r.version}</strong> · {t(`change.${r.change}`)}
                  {r.notes && <> · {t(r.notes)}</>}
                </li>
              ))}
            </ul>
            <p>
              {t(
                "更新就是切换版本：端口、设置和地址保持不变；如果新版本未通过检查，Flint 会自动切换回 {version}。",
                { version: current.config.version },
              )}
            </p>
            <footer>
              <button
                className="button secondary"
                autoFocus
                onClick={() => setUpdateDialog(false)}
              >
                {t("稍后")}
              </button>
              <button
                className="button primary"
                disabled={pending}
                onClick={() => void applyUpdate(current)}
              >
                {current.update.change === "breaking"
                  ? t("仍然更新")
                  : t("立即更新")}
              </button>
            </footer>
          </section>
        </div>
      )}
      {manageVersions && current && (
        <div className="modal-backdrop">
          <section
            className="modal removal-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="versions-title"
            onKeyDown={(event) => {
              if (event.key === "Escape") setManageVersions(false);
            }}
          >
            <header>
              <h2 id="versions-title">
                {t("{name} 已安装的版本", {
                  name: packageOf(current.config)?.name ?? current.config.name,
                })}
              </h2>
            </header>
            <ul className="version-manage">
              {versions
                .filter((v) => v.onDisk)
                .map((v) => {
                  const r = v.onDisk!;
                  const names = (ids: string[]) =>
                    ids
                      .map(
                        (id) =>
                          data?.services.find((s) => s.config.id === id)?.config
                            .name ?? id,
                      )
                      .join(", ");
                  const others = r.services.filter(
                    (id) => id !== current.config.id,
                  );
                  const note = v.current
                    ? t(
                        "此服务正在使用。要删除它，请先切换到其他版本，或删除此服务。",
                      )
                    : others.length
                      ? t("由服务“{services}”使用。", {
                          services: names(others),
                        })
                      : r.state === "switchBack"
                        ? t("保留用于切换回去（{services}）。", {
                            services: names(r.previousFor),
                          })
                        : t("未被任何服务使用。");
                  const removable = r.services.length === 0 && !r.running;
                  // An old version that is its own service: one step.
                  const withServices =
                    !v.current && others.length === r.services.length
                      ? others
                      : [];
                  const runningOthers = (data?.services ?? []).filter(
                    (s) => withServices.includes(s.config.id) && active(s),
                  );
                  return (
                    <li key={v.runtime}>
                      <div>
                        <strong>
                          {v.version} · {variantName(v.variant)}
                        </strong>
                        <small>
                          {formatBytes(r.totalBytes)}
                          {r.models ? ` · ${t("含模型")}` : ""}
                          {r.parked.length
                            ? ` · ${t("另有保存的数据 {size}", {
                                size: formatBytes(
                                  r.parked.reduce((n, p) => n + p.bytes, 0),
                                ),
                              })}`
                            : ""}
                        </small>
                        <small>{note}</small>
                      </div>
                      {withServices.length > 0 &&
                        (runningOthers.length > 0 ? (
                          <button
                            className="button secondary small"
                            onClick={() =>
                              runningOthers.forEach(
                                (s) =>
                                  void core("stop", { id: s.config.id }).catch(
                                    (e) => setError(shown(e)),
                                  ),
                              )
                            }
                          >
                            {t("先停止 {services}", {
                              services: names(
                                runningOthers.map((s) => s.config.id),
                              ),
                            })}
                          </button>
                        ) : runtimeOp === r.id ? (
                          <LoaderCircle className="spin" size={15} />
                        ) : (
                          <button
                            className="button secondary small danger"
                            disabled={!!runtimeOp}
                            onClick={() =>
                              void removeVersion(r, false, withServices)
                            }
                          >
                            <Trash2 size={14} />
                            {t("删除版本和服务")}
                          </button>
                        ))}
                      {removable &&
                        (runtimeOp === r.id || r.busy ? (
                          <LoaderCircle className="spin" size={15} />
                        ) : (
                          <button
                            className="button secondary small danger"
                            disabled={!!runtimeOp}
                            onClick={() =>
                              void removeVersion(r, r.state === "switchBack")
                            }
                          >
                            <Trash2 size={14} />
                            {t("删除")}
                          </button>
                        ))}
                    </li>
                  );
                })}
            </ul>
            <p className="form-hint">
              {t("所有应用的版本都在“设置与存储 → 运行时”中。")}
            </p>
            <footer>
              <button
                className="button secondary"
                autoFocus
                onClick={() => setManageVersions(false)}
              >
                {t("完成")}
              </button>
            </footer>
          </section>
        </div>
      )}
      {switchTarget && current && (
        <div className="modal-backdrop">
          <section
            className="modal removal-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="switch-title"
            onKeyDown={(event) => {
              if (event.key === "Escape") setSwitchTarget(null);
            }}
          >
            <header>
              <h2 id="switch-title">
                {t("将 {name} 切换到 {version}？", {
                  name: current.config.name,
                  version: switchTarget.version,
                })}
              </h2>
            </header>
            <ul className="switch-facts">
              <li>{t("端口、设置和服务地址保持不变。")}</li>
              {active(current) && (
                <li>{t("服务会先停止，切换后自动重新启动。")}</li>
              )}
              <li>
                {switchTarget.installed
                  ? t("此版本已安装，无需下载。")
                  : t("此版本尚未安装，切换时会先下载并安装。")}
              </li>
              {switchTarget.copiesData ? (
                <li className="warning">
                  {t(
                    "{version} 会单向升级数据：Flint 先复制一份当前数据给它用，{current} 保留原数据。切换后所做的更改不会带回 {current}。",
                    {
                      version: switchTarget.version,
                      current: current.config.version,
                    },
                  )}
                </li>
              ) : switchTarget.olderData ? (
                <li className="warning">
                  {t(
                    "{version} 会回到升级前的数据；在 {current} 中所做的更改留在 {current}，切换回去时还在。",
                    {
                      version: switchTarget.version,
                      current: current.config.version,
                    },
                  )}
                </li>
              ) : (
                <li>
                  {switchTarget.sameData
                    ? t("继续使用当前的数据。")
                    : t(
                        "此版本使用单独的数据文件夹。当前数据会保留，切换回来时恢复。",
                      )}
                </li>
              )}
              {(() => {
                const releases = packageOf(current.config)?.releases ?? [];
                const from = releases.find(
                  (r) => r.version === current.config.version,
                )?.api;
                const to = releases.find(
                  (r) => r.version === switchTarget.version,
                )?.api;
                return from && to && from !== to ? (
                  <li className="warning">
                    {t(
                      "接口不同：{from} → {to}。调用此服务的程序可能需要更新。",
                      { from: t(from), to: t(to) },
                    )}
                  </li>
                ) : null;
              })()}
              <li>
                {t("如果新版本未通过检查，Flint 会自动切换回 {version}。", {
                  version: current.config.version,
                })}
              </li>
            </ul>
            <footer>
              <button
                className="button secondary"
                autoFocus
                onClick={() => setSwitchTarget(null)}
              >
                {t("取消")}
              </button>
              <button
                className="button primary"
                disabled={pending}
                onClick={() => void switchVersion(current, switchTarget)}
              >
                {t("切换版本")}
              </button>
            </footer>
          </section>
        </div>
      )}
      {removal && (
        <div className="modal-backdrop">
          <section
            className="modal removal-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="removal-title"
            onKeyDown={(event) => {
              if (event.key === "Escape" && !pending) setRemoval(null);
            }}
          >
            <header>
              <h2 id="removal-title">
                {t("删除 {name}", { name: removal.name })}
              </h2>
            </header>
            <p>
              {t(
                "服务会先自动停止，再从列表中删除。选择是否同时清理以下内容；不勾选则仅删除登记。",
              )}
            </p>
            {!removalPreview && !removalError && (
              <p>{t("正在统计占用空间…")}</p>
            )}
            {removalPreview && (
              <>
                {(
                  [
                    ...(removalPreview.managed
                      ? ["environment", "models"]
                      : []),
                    "data",
                  ] as (keyof RemovalOptions)[]
                ).map((key) => (
                  <label className="removal-option" key={key}>
                    <input
                      type="checkbox"
                      checked={removalOptions[key]}
                      disabled={
                        pending || (key !== "data" && removalPreview.shared)
                      }
                      onChange={(event) =>
                        setRemovalOptions({
                          ...removalOptions,
                          [key]: event.target.checked,
                        })
                      }
                    />
                    <span>
                      <strong>
                        {
                          {
                            environment: t("卸载独立运行环境"),
                            models: t("删除此版本的模型"),
                            data: t("删除服务数据、日志和专用缓存"),
                          }[key]
                        }
                      </strong>
                      <small>
                        {formatBytes(
                          removalPreview.items
                            .filter((item) => item.key === key)
                            .reduce((sum, item) => sum + item.bytes, 0),
                        )}
                      </small>
                    </span>
                  </label>
                ))}
                {removalPreview.shared && (
                  <p>{t("其他服务仍共用此版本，环境与模型会保留。")}</p>
                )}
                <p className="removal-summary">
                  {t(
                    "所选内容约 {size}。实际释放空间可能因共享文件与磁盘快照而减少。",
                    { size: formatBytes(removalBytes) },
                  )}
                </p>
                <p>
                  {removalPreview.managed
                    ? t("共享 Python 和下载缓存保留，其他版本不受影响。")
                    : t("外部项目目录和环境保留。")}{" "}
                  {t("勾选的文件会直接删除，重新使用时可能需要下载。")}
                </p>
                <details>
                  <summary>{t("查看清理位置")}</summary>
                  {removalPreview.items
                    .filter((item) => removalOptions[item.key])
                    .map((item) => (
                      <code className="removal-path" key={item.path}>
                        {item.path}
                      </code>
                    ))}
                </details>
              </>
            )}
            {removalError && (
              <p className="removal-error" role="alert">
                {d(removalError)}
              </p>
            )}
            <footer>
              <button
                className="button secondary"
                disabled={pending}
                autoFocus
                onClick={() => setRemoval(null)}
              >
                {t("取消")}
              </button>
              <button
                className="button primary"
                disabled={pending || !removalPreview}
                onClick={confirmRemoval}
              >
                {pending
                  ? t("正在处理…")
                  : Object.values(removalOptions).some(Boolean)
                    ? t("删除服务和所选文件")
                    : t("仅删除登记")}
              </button>
            </footer>
          </section>
        </div>
      )}
      {modal && (
        <div className="modal-backdrop">
          <form className="modal" onSubmit={save}>
            <header>
              <div>
                <h2>{modal.id ? t("配置服务") : t("添加本地服务")}</h2>
              </div>
              <button
                type="button"
                className="icon-button"
                title={t("关闭")}
                onClick={() => setModal(null)}
              >
                <X size={20} />
              </button>
            </header>
            <label>
              {t("服务名称")}
              <input
                autoFocus
                required
                value={modal.name}
                onChange={(e) => setModal({ ...modal, name: e.target.value })}
              />
            </label>
            <div className="form-row">
              <label>
                {t("端口")}
                <input
                  type="number"
                  required
                  min={1024}
                  max={65535}
                  value={modal.port}
                  onChange={(e) =>
                    setModal({ ...modal, port: Number(e.target.value) })
                  }
                />
              </label>
              <label>
                {t("服务类型")}
                <select
                  disabled={builtin(modal)}
                  value={modal.protocol}
                  onChange={(e) =>
                    setModal({
                      ...modal,
                      protocol: e.target.value,
                      healthPath:
                        e.target.value === "mcp-http" ? "/mcp" : "/healthz",
                    })
                  }
                >
                  <option value="http-api">HTTP API</option>
                  <option value="mcp-http">MCP · Streamable HTTP</option>
                </select>
              </label>
            </div>
            {modal.recipe === "mineru" ? (
              <>
                <p className="form-hint">
                  Release {modal.version} {t("· 在服务页的“版本”中切换版本。")}
                </p>
                <div className="form-row">
                  <label>
                    {t("解析配置")}
                    <select
                      value={modal.tier}
                      onChange={(e) =>
                        setModal({ ...modal, tier: e.target.value })
                      }
                    >
                      <option value="standard">{t("标准 · OCR + VLM")}</option>
                      <option value="basic">{t("基础 · OCR")}</option>
                      <option value="flash">
                        {t("轻量 · 原生文档 / 文本提取")}
                      </option>
                    </select>
                  </label>
                  <label>
                    {t("模型下载源")}
                    <select
                      value={modal.modelSource}
                      onChange={(e) =>
                        setModal({ ...modal, modelSource: e.target.value })
                      }
                    >
                      <option value="huggingface">Hugging Face</option>
                      <option value="modelscope">ModelScope</option>
                    </select>
                  </label>
                </div>
                <p className="form-hint">
                  {t(
                    "改变解析配置后需重新准备对应模型。独立环境与已有下载会被复用。",
                  )}
                </p>
              </>
            ) : builtin(modal) ? (
              <>
                <p className="form-hint">
                  Release {modal.version} {t("· 在服务页的“版本”中切换版本。")}
                </p>
                {packageOf(modal)?.model && (
                  <label>
                    {t("模型")}
                    <div className="input-with-button">
                      <input
                        required={packageOf(modal)?.model?.required}
                        value={modal.model ?? ""}
                        onChange={(e) =>
                          setModal({
                            ...modal,
                            model: e.target.value.trim() || null,
                          })
                        }
                        placeholder={
                          packageOf(modal)?.model?.huggingface
                            ? "ggml-org/gemma-3-1b-it-GGUF"
                            : "/path/to/model.gguf"
                        }
                      />
                      <button
                        type="button"
                        title={t("选择模型文件")}
                        onClick={async () => {
                          const extensions = (
                            packageOf(modal)?.model?.extensions ?? []
                          ).map((e) => e.replace(/^\./, ""));
                          const file = await open({
                            multiple: false,
                            filters: extensions.length
                              ? [{ name: t("模型"), extensions }]
                              : [],
                          });
                          if (typeof file === "string")
                            setModal({ ...modal, model: file });
                        }}
                      >
                        <FolderOpen size={15} />
                      </button>
                    </div>
                    <small className="form-hint">
                      {packageOf(modal)?.model?.huggingface
                        ? t(
                            "本地模型文件的完整路径，或 Hugging Face 仓库 ID（首次启动时下载）。",
                          )
                        : t("本地模型文件的完整路径。")}
                    </small>
                  </label>
                )}
              </>
            ) : (
              <>
                <label>
                  {t("工作目录")}
                  <div className="input-with-button">
                    <input
                      required
                      value={modal.cwd}
                      onChange={(e) =>
                        setModal({ ...modal, cwd: e.target.value })
                      }
                      placeholder="/path/to/project"
                    />
                    <button
                      type="button"
                      title={t("选择目录")}
                      onClick={async () => {
                        const p = await open({
                          directory: true,
                          multiple: false,
                        });
                        if (typeof p === "string")
                          setModal({ ...modal, cwd: p });
                      }}
                    >
                      <FolderOpen size={18} />
                    </button>
                  </div>
                </label>
                {modal.appId && (
                  <p className="form-hint">
                    {t("应用 {id} · {version}", {
                      id: modal.appId,
                      version: modal.version,
                    })}
                  </p>
                )}
                {!!modal.installSteps?.length && (
                  <div>
                    <p className="form-hint">
                      {t(
                        "保存不会执行命令。之后点击「安装项目依赖」，将按顺序在工作目录执行：",
                      )}
                    </p>
                    <pre
                      style={{
                        whiteSpace: "pre-wrap",
                        overflowWrap: "anywhere",
                      }}
                    >
                      {JSON.stringify(modal.installSteps, null, 2)}
                    </pre>
                  </div>
                )}
                <label>
                  {modal.run ? t("结构化启动配置") : t("启动命令")}
                  <textarea
                    readOnly={!!modal.run}
                    required={!modal.run}
                    rows={3}
                    value={
                      modal.run
                        ? JSON.stringify(modal.run, null, 2)
                        : modal.command
                    }
                    onChange={(e) =>
                      setModal({ ...modal, command: e.target.value })
                    }
                    placeholder={
                      "uv run myserver --host 127.0.0.1 --port ${port}"
                    }
                  />
                </label>
                <p className="form-hint">
                  {modal.run ? (
                    t(
                      "参数按原样传递，不解释 shell 语法。修改命令或安装步骤请编辑清单后重新导入；每次导入创建新实例。",
                    )
                  ) : (
                    <>
                      {t(
                        "使用前台常驻命令。支持 ${port} 占位符；现有服务的依赖需已准备好。",
                      )}
                    </>
                  )}
                </p>
                <label>
                  {modal.protocol === "mcp-http"
                    ? t("MCP 端点路径")
                    : t("HTTP 健康检查路径")}
                  <input
                    value={modal.healthPath}
                    onChange={(e) =>
                      setModal({ ...modal, healthPath: e.target.value })
                    }
                    placeholder={
                      modal.protocol === "mcp-http"
                        ? "/mcp"
                        : t("/（留空检查首页）")
                    }
                  />
                </label>
              </>
            )}
            <footer>
              {modal.id && (
                <button
                  type="button"
                  className="text-button danger"
                  disabled={pending}
                  onClick={() => removeService(modal)}
                >
                  {t("删除服务")}
                </button>
              )}
              <button
                type="button"
                className="button secondary"
                onClick={() => setModal(null)}
              >
                {t("取消")}
              </button>
              <button
                className="button primary"
                disabled={pending}
                type="submit"
              >
                {t("保存配置")}
                <Check size={15} />
              </button>
            </footer>
          </form>
        </div>
      )}
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
