import { lazy, Suspense, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { sendNotification } from "@tauri-apps/plugin-notification";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  AlertTriangle,
  Captions,
  Check,
  ChevronDown,
  CircleCheck,
  CircleX,
  Clapperboard,
  Copy,
  Crop,
  Cpu,
  Download,
  Film,
  FolderClock,
  FolderOpen,
  Gauge,
  Layers,
  Maximize2,
  Minus,
  Pause,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  ScanLine,
  Scissors,
  ScrollText,
  Search,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Square,
  Timer,
  Trash2,
  Upload,
  Wand2,
  X,
  Zap,
  type LucideIcon,
} from "lucide-react";
import { Badge, Button, Card, Field, Input, Progress, SectionTitle, Select, Sparkline, Toggle, cn } from "./components/ui";
import appLogo from "./assets/logo.png";
import { getLang, setLang, t, type Lang } from "./i18n";
import "./App.css";

const LazyAbout = lazy(() => import("./components/AboutPanel"));

type GpuInfo = {
  name: string;
  temperature_c: number | null;
  utilization_gpu: number | null;
  memory_used_mb: number | null;
  memory_total_mb: number | null;
  encoder: string;
};

type ComponentStatus = { name: string; available: boolean; detail: string };
type SystemInfo = { os: string; cpu: string; ram_gb: string; gpu: string; driver: string; vulkan: string };
type QualityMetrics = { ssim: string; psnr: string; vmaf: number | null };
type CodecInfo = { name: string; available: boolean; hardware: boolean; note: string };
type ToolPaths = { ffmpeg: string; ffprobe: string; rife: string; models: string; engine: string };
type TargetBitrate = { videoKbps: number; audioKbps: number; overheadKbps: number; totalKbps: number };
type ColorInfo = { primaries: string; transfer: string; space: string; range: string; pixFmt: string };
type ModelInfo = { name: string; kind: string; path: string; size_mb: number; size_bytes: number };
type DiagnosticEntry = { name: string; available: boolean; detail: string };
type ExtendedDiagnostics = { components: DiagnosticEntry[]; filters: DiagnosticEntry[]; models: ModelInfo[] };
type CatalogFile = { name: string; target: string; url: string | null; sizeBytes: number; sha256: string };
type ModelCatalogEntry = {
  id: string;
  name: string;
  kind: string;
  description: string;
  sizeBytes: number;
  sha256: string;
  url: string | null;
  assetFormat: string;
  target: string;
  files: CatalogFile[];
  extraction: string;
  notes: string;
};
type ModelDownloadEvent = {
  id: string;
  file: string;
  downloaded: number;
  total: number;
  speedBps: number;
  percent: number;
};
type TargetEncodeResult = {
  finalSizeBytes: number;
  targetSizeBytes: number;
  attempts: number;
  finalBitrateKbps: number;
};
type UpscaleArgs = { input: string; output: string; model: string; scale: number; tile: number; format: string };
type RifeArgs = { input: string; output: string; model: string; factor: number; format: string };
type SubtitleArgs = {
  input: string;
  output: string;
  model: string;
  language: string;
  mode: string;
  audioCodec: string;
  audioBitrateKbps: number;
  channels: string;
  loudnorm: boolean;
  denoise: string;
  title: string;
  fontSize: number;
  fontColor: string;
};
type CropInfo = { width: number; height: number; x: number; y: number; samples: number };
type EditArgs = {
  input: string;
  output: string;
  trimIn: number;
  trimOut: number;
  streamCopy: boolean;
  crop: CropInfo | null;
  rotate: string;
  resolution: string;
  mode: string;
  fps: number;
  audio: boolean;
};

type QueueItem = {
  id: string;
  path: string;
  name: string;
  duration: number;
  width: number;
  height: number;
  fps: number;
  vfr: boolean;
  codec: string;
  bitrateKbps: number;
  sizeMb: number;
  trimIn: number;
  trimOut: number | null;
  probe: unknown;
};

type LogEntry = { time: string; level: "INFO" | "WARN" | "ERROR"; text: string };

type Preset = {
  id: string;
  title: string;
  subtitle: string;
  icon: LucideIcon;
  apply: Partial<Settings>;
};

type Settings = {
  codec: string;
  fps: string;
  profile: string;
  enhance: boolean;
  crf: number;
  audio: string;
  scale: string;
  afterComplete: string;
  outputDir: string | null;
  targetSizeMb: number | null;
  hdrToSdr: boolean;
};

const DEFAULT_SETTINGS: Settings = {
  codec: "auto",
  fps: "original",
  profile: "balanced",
  enhance: false,
  crf: 25,
  audio: "copy",
  scale: "original",
  afterComplete: "none",
  outputDir: null,
  targetSizeMb: null,
  hdrToSdr: false,
};

const PRESETS: Preset[] = [
  {
    id: "telegram",
    title: "Telegram / Discord",
    subtitle: "H.264 Compact · AAC · 25 МБ",
    icon: Zap,
    apply: { codec: "h264", profile: "compact", audio: "aac", targetSizeMb: 25 },
  },
  {
    id: "archive",
    title: "Мастер-архив",
    subtitle: "AV1 / HEVC 10-bit, без видимой потери",
    icon: Layers,
    apply: { codec: "av1", profile: "quality", crf: 24 },
  },
  {
    id: "rife",
    title: "Кино и Аниме 60/120",
    subtitle: "RIFE AI + NVENC/AMF",
    icon: Sparkles,
    apply: { fps: "60", codec: "hevc", profile: "quality" },
  },
  {
    id: "enhance",
    title: "Реставрация + Резкость",
    subtitle: "bwdif · hqdn3d · CAS",
    icon: Wand2,
    apply: { enhance: true, profile: "quality", codec: "hevc" },
  },
];

const TABS: { label: string; icon: LucideIcon }[] = [
  { label: "Очередь", icon: Film },
  { label: "Сравнение", icon: Clapperboard },
  { label: "Диагностика", icon: Activity },
  { label: "Пресеты", icon: FolderClock },
  { label: "AI Апскейл", icon: Wand2 },
  { label: "Субтитры", icon: Captions },
  { label: "Таймлайн", icon: Scissors },
  { label: "Журнал", icon: ScrollText },
  { label: "О программе", icon: ShieldCheck },
];

function rate(value?: string): number {
  if (!value) return 0;
  if (value.includes("/")) {
    const [a, b] = value.split("/").map(Number);
    return b ? a / b : 0;
  }
  return Number(value) || 0;
}

function parseProbe(data: any, path: string): QueueItem {
  const video = data?.streams?.find((s: any) => s.codec_type === "video") ?? {};
  const r = rate(video.r_frame_rate);
  const avg = rate(video.avg_frame_rate);
  const duration = Number(data?.format?.duration ?? video.duration ?? 0) || 0;
  const bitrate = Number(data?.format?.bit_rate ?? video.bit_rate ?? 0) / 1000 || 0;
  return {
    id: crypto.randomUUID(),
    path,
    name: path.split(/[\\/]/).pop() || path,
    duration,
    width: Number(video.width) || 0,
    height: Number(video.height) || 0,
    fps: avg || r,
    vfr: !!r && !!avg && Math.abs(r - avg) > 0.01,
    codec: String(video.codec_name ?? "N/A"),
    bitrateKbps: Math.round(bitrate),
    sizeMb: Number(data?.format?.size ?? 0) / 1024 / 1024 || 0,
    trimIn: 0,
    trimOut: null,
    probe: data,
  };
}

function fmtTime(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return "--:--:--";
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = Math.floor(sec % 60);
  return [h, m, s].map((v) => String(v).padStart(2, "0")).join(":");
}

function parseLogLine(line: string): LogEntry {
  const time = new Date().toLocaleTimeString("ru-RU", { hour12: false });
  if (/error|failed|exception|ошибка|не найден/i.test(line)) return { time, level: "ERROR", text: line };
  if (/warn|warning|предупре/i.test(line)) return { time, level: "WARN", text: line };
  return { time, level: "INFO", text: line };
}

export default function App() {
  const [lang, setLangState] = useState<Lang>(getLang());
  const [tab, setTab] = useState(0);
  const [gpu, setGpu] = useState<GpuInfo | null>(null);
  const [gpuHistory, setGpuHistory] = useState<number[]>([]);
  const [vramHistory, setVramHistory] = useState<number[]>([]);
  const [tempHistory, setTempHistory] = useState<number[]>([]);
  const [queue, setQueue] = useState<QueueItem[]>([]);
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [activePreset, setActivePreset] = useState<string>("telegram");
  const [proOpen, setProOpen] = useState(false);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [progress, setProgress] = useState(0);
  const [stage, setStage] = useState("Ожидание");
  const [speed, setSpeed] = useState<string>("N/A");
  const [eta, setEta] = useState<string>("N/A");
  const [running, setRunning] = useState(false);
  const [encoders, setEncoders] = useState<string>("");
  const [components, setComponents] = useState<ComponentStatus[]>([]);
  const [system, setSystem] = useState<SystemInfo | null>(null);
  const [metrics, setMetrics] = useState<QualityMetrics | null>(null);
  const [search, setSearch] = useState("");
  const [logFilter, setLogFilter] = useState<"ALL" | "INFO" | "WARN" | "ERROR">("ALL");
  const [customPresets, setCustomPresets] = useState<Record<string, Settings>>(() => {
    try {
      return JSON.parse(localStorage.getItem("rtx-presets") || "{}");
    } catch {
      return {};
    }
  });
  const [presetName, setPresetName] = useState("");
  const [watchDir, setWatchDir] = useState<string | null>(null);
  const [watchEvents, setWatchEvents] = useState<string[]>([]);
  const [videoA, setVideoA] = useState<string | null>(null);
  const [videoB, setVideoB] = useState<string | null>(null);
  const [divider, setDivider] = useState(50);
  const [zoom, setZoom] = useState(1);
  const [playbackSpeed, setPlaybackSpeed] = useState(1);
  const [syncPlay, setSyncPlay] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [codecMatrix, setCodecMatrix] = useState<CodecInfo[]>([]);
  const [toolPaths, setToolPaths] = useState<ToolPaths | null>(null);
  const [comparePathA, setComparePathA] = useState<string | null>(null);
  const [comparePathB, setComparePathB] = useState<string | null>(null);
  const [compareFpsA, setCompareFpsA] = useState(0);
  const [compareFpsB, setCompareFpsB] = useState(0);
  const [targetBitrate, setTargetBitrate] = useState<TargetBitrate | null>(null);
  const [colorInfo, setColorInfo] = useState<ColorInfo | null>(null);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [toolStatus, setToolStatus] = useState<ComponentStatus[]>([]);
  const [aiMode, setAiMode] = useState<"esrgan" | "rife">("esrgan");
  const [aiInput, setAiInput] = useState<string | null>(null);
  const [aiModel, setAiModel] = useState("");
  const [aiScale, setAiScale] = useState(2);
  const [aiFactor, setAiFactor] = useState(2);
  const [aiTile, setAiTile] = useState(0);
  const [aiFormat, setAiFormat] = useState("png");
  const [subInput, setSubInput] = useState<string | null>(null);
  const [subModel, setSubModel] = useState("");
  const [subLanguage, setSubLanguage] = useState("auto");
  const [subMode, setSubMode] = useState<"srt" | "soft" | "hard">("srt");
  const [subAudioCodec, setSubAudioCodec] = useState("copy");
  const [subAudioBitrate, setSubAudioBitrate] = useState(192);
  const [subChannels, setSubChannels] = useState("original");
  const [subLoudnorm, setSubLoudnorm] = useState(false);
  const [subDenoise, setSubDenoise] = useState("none");
  const [subTitle, setSubTitle] = useState("");
  const [subFontSize, setSubFontSize] = useState(24);
  const [subFontColor, setSubFontColor] = useState("&H00FFFFFF");
  const [editInput, setEditInput] = useState<string | null>(null);
  const [editTrimIn, setEditTrimIn] = useState(0);
  const [editTrimOut, setEditTrimOut] = useState(0);
  const [editStreamCopy, setEditStreamCopy] = useState(true);
  const [editCrop, setEditCrop] = useState<CropInfo | null>(null);
  const [editRotate, setEditRotate] = useState("none");
  const [editResolution, setEditResolution] = useState("original");
  const [editMode, setEditMode] = useState("video");
  const [editFps, setEditFps] = useState(15);
  const [editAudio, setEditAudio] = useState(true);
  const [extended, setExtended] = useState<ExtendedDiagnostics | null>(null);
  const [appVersion, setAppVersion] = useState("4.2.0");
  const [licenseText, setLicenseText] = useState("");
  const [noticeText, setNoticeText] = useState("");
  const [targetResult, setTargetResult] = useState<TargetEncodeResult | null>(null);
  const [modelCatalog, setModelCatalog] = useState<ModelCatalogEntry[]>([]);
  const [installedIds, setInstalledIds] = useState<string[]>([]);
  const [downloading, setDownloading] = useState<string | null>(null);
  const [downloadProgress, setDownloadProgress] = useState<ModelDownloadEvent | null>(null);
  const videoARef = useRef<HTMLVideoElement>(null);
  const videoBRef = useRef<HTMLVideoElement>(null);
  const encodeStartRef = useRef<number>(0);
  const videoDurationRef = useRef<number>(0);
  const runningRef = useRef(false);
  const cancelRequestedRef = useRef(false);
  const activeItemRef = useRef<QueueItem | null>(null);
  const queueRef = useRef<QueueItem[]>([]);
  const settingsRef = useRef<Settings>(DEFAULT_SETTINGS);
  const startItemRef = useRef<(item: QueueItem, testSeconds?: number) => Promise<void>>(async () => {});
  const addWatchFileRef = useRef<(path: string) => void>(() => {});
  const navRef = useRef<HTMLElement>(null);
  const win = useMemo(() => getCurrentWindow(), []);

  const toggleLang = () => {
    const next: Lang = lang === "ru" ? "en" : "ru";
    setLang(next);
    setLangState(next);
  };

  useEffect(() => {
    navRef.current?.querySelector(`[data-tab="${tab}"]`)?.scrollIntoView({ inline: "nearest", block: "nearest" });
  }, [tab]);

  const set = <K extends keyof Settings>(key: K, value: Settings[K]) =>
    setSettings((prev) => ({ ...prev, [key]: value }));

  useEffect(() => {
    queueRef.current = queue;
  }, [queue]);
  useEffect(() => {
    settingsRef.current = settings;
  }, [settings]);

  useEffect(() => {
    const loadGpu = async () => {
      try {
        const info = await invoke<GpuInfo>("get_gpu_info");
        setGpu(info);
        setGpuHistory((prev) => [...prev.slice(-39), info.utilization_gpu ?? 0]);
        setVramHistory((prev) => [...prev.slice(-39), info.memory_used_mb ?? 0]);
        setTempHistory((prev) => [...prev.slice(-39), info.temperature_c ?? 0]);
      } catch {
        setGpu(null);
      }
    };
    loadGpu();
    const id = window.setInterval(loadGpu, 3000);
    return () => window.clearInterval(id);
  }, []);

  useEffect(() => {
    let alive = true;
    invoke<ComponentStatus[]>("check_components").then((v) => alive && setComponents(v)).catch(() => {});
    invoke<SystemInfo>("system_info").then((v) => alive && setSystem(v)).catch(() => {});
    invoke<CodecInfo[]>("ffmpeg_codec_matrix").then((v) => alive && setCodecMatrix(v)).catch(() => {});
    invoke<ToolPaths>("tool_paths").then((v) => alive && setToolPaths(v)).catch(() => {});
    invoke<ExtendedDiagnostics>("extended_diagnostics").then((v) => alive && setExtended(v)).catch(() => {});
    invoke<string>("app_version").then((v) => alive && setAppVersion(v)).catch(() => {});
    invoke<string>("license_text").then((v) => alive && setLicenseText(v)).catch(() => {});
    invoke<string>("notice_text").then((v) => alive && setNoticeText(v)).catch(() => {});
    invoke<ModelInfo[]>("list_models")
      .then((v) => {
        if (!alive) return;
        setModels(v);
        setAiModel((prev) => prev || v.find((m) => m.kind === "Real-ESRGAN")?.name || "");
      })
      .catch(() => {});
    invoke<ComponentStatus[]>("upscale_status").then((v) => alive && setToolStatus(v)).catch(() => {});
    const refreshCatalog = () => {
      invoke<ModelCatalogEntry[]>("list_downloadable_models")
        .then((v) => alive && setModelCatalog(v))
        .catch(() => {});
      invoke<string[]>("installed_model_ids")
        .then((v) => alive && setInstalledIds(v))
        .catch(() => {});
    };
    refreshCatalog();
    return () => {
      alive = false;
      invoke("cleanup_compare_proxies").catch(() => {});
    };
  }, []);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    listen<ModelDownloadEvent>("model-download", (event) => {
      if (!alive) return;
      setDownloadProgress(event.payload);
      if (event.payload.percent >= 100) {
        setDownloading(null);
        invoke<string[]>("installed_model_ids").then((v) => alive && setInstalledIds(v)).catch(() => {});
        invoke<ModelInfo[]>("list_models").then((v) => alive && setModels(v)).catch(() => {});
      }
    })
      .then((fn) => {
        if (alive) unlisten = fn;
        else fn();
      })
      .catch(() => {});
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const item = queue[0];
    const mb = settings.targetSizeMb;
    if (!item || !mb || mb <= 0 || item.duration <= 0) {
      setTargetBitrate(null);
      setColorInfo(null);
      return;
    }
    let alive = true;
    const audioKbps = settings.audio === "copy" || settings.audio === "flac" ? 0 : settings.audio === "opus" ? 128 : 192;
    invoke<TargetBitrate>("calculate_target_video_bitrate", {
      durationSec: item.duration,
      audioBitrateKbps: audioKbps,
      targetSizeMb: mb,
    })
      .then((v) => alive && setTargetBitrate(v))
      .catch(() => alive && setTargetBitrate(null));
    invoke<ColorInfo>("probe_color", { path: item.path })
      .then((v) => alive && setColorInfo(v))
      .catch(() => alive && setColorInfo(null));
    return () => {
      alive = false;
    };
  }, [queue, settings.targetSizeMb, settings.audio]);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "drop") {
          event.payload.paths
            .filter((p) => /\.(mp4|mkv|mov|webm|avi|m4v)$/i.test(p))
            .forEach((p) => addWatchFileRef.current(p));
        }
      })
      .then((fn) => {
        if (alive) unlisten = fn;
        else fn();
      })
      .catch(() => {});
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const unlisteners: Array<Promise<() => void>> = [];
    unlisteners.push(
      listen<string>("engine-log", (e) => {
        const line = String(e.payload);
        const entry = parseLogLine(line);
        setLogs((prev) => [...prev.slice(-499), entry]);
        // rtx_engine prints progress as percentage lines: " 98.0%" or "100.0%"
        const pctMatch = line.match(/^\s*(\d+\.?\d*)\s*%/);
        if (pctMatch) {
          const pct = Math.min(100, parseFloat(pctMatch[1]));
          setProgress(pct);
          win.setProgressBar({ progress: pct / 100 }).catch(() => {});
          const elapsed = (Date.now() - encodeStartRef.current) / 1000;
          if (elapsed > 0.5 && pct > 0) {
            const remainPct = 100 - pct;
            const rate = pct / elapsed;
            const etaSec = remainPct / rate;
            setEta(fmtTime(etaSec));
            const vidDur = videoDurationRef.current;
            if (vidDur > 0) {
              const processedSec = vidDur * (pct / 100);
              const speedVal = processedSec / elapsed;
              setSpeed(`${speedVal.toFixed(2)}x`);
            }
          }
          setStage("Кодирование");
        }
        if (/downscale|downscal/i.test(line)) setStage("Downscale");
        if (/scene|scdet|сцен/i.test(line)) setStage("Сцены");
        if (/rife|interpol/i.test(line)) setStage("RIFE AI");
        if (/verif|ffprobe|проверк/i.test(line)) setStage("Проверка");
        if (/error|ошибка/i.test(line)) setStage("Ошибка");
      }),
    );
    unlisteners.push(
      listen<number>("engine-done", (e) => {
        const code = Number(e.payload);
        const cancelled = cancelRequestedRef.current;
        const finished = activeItemRef.current;
        cancelRequestedRef.current = false;
        activeItemRef.current = null;
        runningRef.current = false;
        setRunning(false);
        win.setProgressBar({ progress: 0 }).catch(() => {});

        if (cancelled) {
          setProgress(0);
          setSpeed("N/A");
          setEta("N/A");
          setStage("Отменено");
          return;
        }

        if (code === 0) {
          setProgress(100);
          setStage("Готово");
          const current = queueRef.current;
          const nextQueue = finished ? current.filter((i) => i.id !== finished.id) : current;
          if (finished) {
            queueRef.current = nextQueue;
            setQueue(nextQueue);
          }
          const after = settingsRef.current.afterComplete;
          if (after === "folder") {
            const dir =
              settingsRef.current.outputDir ||
              (finished ? finished.path.replace(/[\\/][^\\/]+$/, "") : ".");
            openPath(dir).catch(() => {});
          }
          if (after === "sound") {
            try {
              const ctx = new AudioContext();
              const osc = ctx.createOscillator();
              const gain = ctx.createGain();
              osc.connect(gain).connect(ctx.destination);
              osc.frequency.value = 880;
              gain.gain.value = 0.08;
              osc.start();
              osc.stop(ctx.currentTime + 0.2);
            } catch {
              /* звук недоступен */
            }
          }
          const next = nextQueue[0];
          if (next) {
            setStage("Следующий файл");
            window.setTimeout(() => startItemRef.current(next), 250);
          } else if (after === "sleep" || after === "shutdown") {
            invoke("system_action", { action: after }).catch(() => {});
          }
          try {
            sendNotification({
              title: t("RTX Media Master — готово"),
              body: next ? `${t("Готово: ")}${finished?.name ?? t("файл")}` : t("Очередь обработана"),
            });
          } catch {
            /* уведомления могут быть отключены системой */
          }
        } else {
          setStage("Ошибка");
          setError(`${t("Задача завершилась с кодом ")}${code}`);
          try {
            sendNotification({
              title: t("RTX Media Master — ошибка"),
              body: `${t("Код завершения: ")}${code}`,
            });
          } catch {
            /* уведомления могут быть отключены системой */
          }
        }
      }),
    );
    unlisteners.push(
      listen<{ kind?: string; paths?: string[] }>("watch-event", (e) => {
        const payload = e.payload || {};
        const paths = payload.paths || [];
        if (!paths.length) return;
        setWatchEvents((prev) => [`${payload.kind ?? "event"}: ${paths.join(", ")}`, ...prev].slice(0, 50));
        paths
          .filter((p) => /\.(mp4|mkv|mov|webm|avi|m4v)$/i.test(p))
          .forEach((p) => addWatchFileRef.current(p));
      }),
    );
    return () => unlisteners.forEach((u) => u.then((f) => f()));
  }, [win]);

  useEffect(() => {
    localStorage.setItem("rtx-presets", JSON.stringify(customPresets));
  }, [customPresets]);

  const addFiles = async () => {
    const files = await open({ multiple: true, filters: [{ name: "Video", extensions: ["mp4", "mkv", "mov", "webm", "avi", "m4v"] }] });
    if (!files) return;
    setError(null);
    const list = Array.isArray(files) ? files : [files];
    for (const path of list) {
      try {
        const data = await invoke("probe_media", { path });
        setQueue((prev) => [...prev, parseProbe(data, path)]);
      } catch (e) {
        setError(`${path}: ${String(e)}`);
      }
    }
  };

  const addWatchFile = async (path: string) => {
    if (queueRef.current.some((i) => i.path === path)) return;
    try {
      const data = await invoke("probe_media", { path });
      const item = parseProbe(data, path);
      setQueue((prev) => {
        if (prev.some((i) => i.path === path)) return prev;
        const next = [...prev, item];
        queueRef.current = next;
        return next;
      });
      setWatchEvents((prev) => [`+ ${item.name}`, ...prev].slice(0, 50));
    } catch (e) {
      setWatchEvents((prev) => [`! ${path}: ${String(e)}`, ...prev].slice(0, 50));
    }
  };
  addWatchFileRef.current = addWatchFile;

  const removeItem = (id: string) =>
    setQueue((prev) => {
      const next = prev.filter((i) => i.id !== id);
      queueRef.current = next;
      return next;
    });
  const moveItem = (from: number, to: number) => {
    setQueue((prev) => {
      const next = [...prev];
      if (to < 0 || to >= next.length) return prev;
      const [item] = next.splice(from, 1);
      next.splice(to, 0, item);
      queueRef.current = next;
      return next;
    });
  };

  const buildArgs = (item: QueueItem, testSeconds?: number, forCli = false) => {
    const fps = settings.fps === "original" ? String(Math.max(1, Math.round(item.fps))) : settings.fps;
    const args = ["--input", item.path, "--fps", fps, "--codec", settings.codec, "--preset", settings.profile];
    if (settings.crf) args.push("--crf", String(settings.crf));
    if (settings.enhance) args.push("--enhance");
    if (settings.audio !== "copy") args.push("--audio-codec", settings.audio, "--audio-bitrate", settings.audio === "opus" ? "128k" : "192k");
    if (settings.scale !== "original") args.push("--scale", settings.scale);
    // Движок не понимает --ss/--to — обрезку делает Rust-обёртка.
    // В CLI-строке их не показываем, иначе команда не запустится напрямую.
    if (!forCli) {
      if (testSeconds) {
        args.push("--ss", String(item.trimIn), "--to", String(item.trimIn + testSeconds));
      } else {
        if (item.trimIn > 0) args.push("--ss", String(item.trimIn));
        if (item.trimOut !== null && item.trimOut > item.trimIn) args.push("--to", String(item.trimOut));
      }
    }
    if (settings.outputDir) {
      const inDir = item.path.replace(/[\\/][^\\/]+$/, "");
      const sameDir = settings.outputDir.replace(/[\\/]+$/, "") === inDir;
      const base = item.path.split(/[\\/]/).pop() || "out.mp4";
      // Не перезаписываем исходник, если выходная папка совпадает с исходной.
      const outName = sameDir ? base.replace(/(\.[^.]+)$/, "_master$1") : base;
      args.push("--output", `${settings.outputDir}\\${outName}`);
    }
    return args;
  };

  const startItem = async (item: QueueItem, testSeconds?: number) => {
    setError(null);
    setProgress(0);
    setSpeed("N/A");
    setEta("N/A");
    setStage("Анализ");
    cancelRequestedRef.current = false;
    activeItemRef.current = item;
    encodeStartRef.current = Date.now();
    videoDurationRef.current = item.duration;
    runningRef.current = true;
    setRunning(true);
    try {
      if (settings.targetSizeMb && settings.targetSizeMb > 0) {
        const inDir = item.path.replace(/[\\/][^\\/]+$/, "");
        const outDir = settings.outputDir ?? inDir;
        const sameDir = outDir.replace(/[\\/]+$/, "") === inDir;
        const base = item.path.split(/[\\/]/).pop() || "out.mp4";
        const outName = sameDir ? base.replace(/(\.[^.]+)$/, "_target$1") : base;
        const trimIn = testSeconds ? item.trimIn : item.trimIn > 0 ? item.trimIn : 0;
        const trimOut = testSeconds
          ? item.trimIn + testSeconds
          : item.trimOut !== null && item.trimOut > item.trimIn
            ? item.trimOut
            : null;
        const clipDuration = testSeconds ?? (trimOut !== null ? trimOut - trimIn : item.duration - trimIn);
        const scaleParts = settings.scale !== "original" ? settings.scale.split("x") : [];
        const result = await invoke<TargetEncodeResult>("encode_target_size", {
          args: {
            input: item.path,
            output: `${outDir}\\${outName}`,
            codec: settings.codec,
            targetMb: settings.targetSizeMb,
            audio: settings.audio,
            audioBitrateKbps: settings.audio === "opus" ? 128 : 192,
            durationSec: Math.max(0.1, clipDuration),
            fps: settings.fps === "original" ? Math.max(1, Math.round(item.fps)) : Number(settings.fps),
            width: scaleParts[0] ? Number(scaleParts[0]) : null,
            height: scaleParts[1] ? Number(scaleParts[1]) : null,
            hdrToSdr: settings.hdrToSdr,
            colorPrimaries: colorInfo?.primaries && colorInfo.primaries !== "N/A" ? colorInfo.primaries : null,
            colorTrc: colorInfo?.transfer && colorInfo.transfer !== "N/A" ? colorInfo.transfer : null,
            colorSpace: colorInfo?.space && colorInfo.space !== "N/A" ? colorInfo.space : null,
            trimIn: trimIn > 0 ? trimIn : null,
            trimOut,
          },
        });
        setTargetResult(result);
      } else {
        setTargetResult(null);
        await invoke("run_engine", { args: buildArgs(item, testSeconds) });
      }
    } catch (e) {
      runningRef.current = false;
      setRunning(false);
      setStage("Ошибка");
      setError(String(e));
    }
  };
  startItemRef.current = startItem;

  const startRender = async (testSeconds?: number) => {
    if (runningRef.current) return;
    const item = queueRef.current[0] ?? queue[0];
    if (!item) return;
    setLogs([]);
    await startItem(item, testSeconds);
  };

  const cancelRender = async () => {
    cancelRequestedRef.current = true;
    try {
      await invoke("cancel_engine");
      runningRef.current = false;
      setRunning(false);
      setProgress(0);
      setSpeed("N/A");
      setEta("N/A");
      setStage("Отменено");
      win.setProgressBar({ progress: 0 }).catch(() => {});
    } catch (e) {
      cancelRequestedRef.current = false;
      setError(String(e));
    }
  };

  const reloadAi = async () => {
    try {
      const [list, status] = await Promise.all([
        invoke<ModelInfo[]>("list_models"),
        invoke<ComponentStatus[]>("upscale_status"),
      ]);
      setModels(list);
      setToolStatus(status);
      const kind = aiMode === "esrgan" ? "Real-ESRGAN" : "RIFE";
      setAiModel((prev) =>
        prev && list.some((m) => m.name === prev && m.kind === kind)
          ? prev
          : list.find((m) => m.kind === kind)?.name || "",
      );
      setSubModel((prev) =>
        prev && list.some((m) => m.name === prev && m.kind === "Whisper")
          ? prev
          : list.find((m) => m.kind === "Whisper")?.name || "",
      );
    } catch (e) {
      setError(String(e));
    }
  };

  const reloadCatalog = async () => {
    try {
      const [catalog, installed] = await Promise.all([
        invoke<ModelCatalogEntry[]>("list_downloadable_models"),
        invoke<string[]>("installed_model_ids"),
      ]);
      setModelCatalog(catalog);
      setInstalledIds(installed);
    } catch (e) {
      setError(String(e));
    }
  };

  const downloadCatalogModel = async (entry: ModelCatalogEntry) => {
    if (downloading) return;
    setError(null);
    setDownloading(entry.id);
    setDownloadProgress(null);
    try {
      await invoke("download_model", { id: entry.id });
      await Promise.all([reloadCatalog(), reloadAi()]);
    } catch (e) {
      setError(String(e));
    } finally {
      setDownloading(null);
    }
  };

  const deleteCatalogModel = async (entry: ModelCatalogEntry) => {
    try {
      await invoke("delete_model", { id: entry.id });
      await Promise.all([reloadCatalog(), reloadAi()]);
    } catch (e) {
      setError(String(e));
    }
  };

  const pickAiInput = async () => {
    const file = await open({
      multiple: false,
      filters: [{ name: "Video", extensions: ["mp4", "mkv", "mov", "webm", "avi", "m4v"] }],
    });
    if (!file) return;
    setAiInput(file);
    setError(null);
  };

  const aiOutputPath = () => {
    if (!aiInput) return null;
    const inDir = aiInput.replace(/[\\/][^\\/]+$/, "");
    const outDir = settingsRef.current.outputDir || inDir;
    const base = aiInput.split(/[\\/]/).pop() || "out.mp4";
    const stem = base.replace(/\.[^.]+$/, "");
    const suffix = aiMode === "esrgan" ? `_esrgan_${aiScale}x` : `_rife_${aiFactor}x`;
    return `${outDir}\\${stem}${suffix}.mp4`;
  };

  const startAi = async () => {
    if (runningRef.current) return;
    const output = aiOutputPath();
    if (!aiInput || !output) {
      setError(t("Сначала выберите видео"));
      return;
    }
    if (!aiModel) {
      setError(t("Нет доступной модели для выбранного режима"));
      return;
    }
    setError(null);
    setLogs([]);
    setProgress(0);
    setSpeed("N/A");
    setEta("N/A");
    setStage(aiMode === "esrgan" ? "Real-ESRGAN" : "RIFE");
    cancelRequestedRef.current = false;
    encodeStartRef.current = Date.now();
    const matched = queueRef.current.find((i) => i.path === aiInput);
    videoDurationRef.current = matched?.duration ?? 0;
    activeItemRef.current = matched ?? null;
    runningRef.current = true;
    setRunning(true);
    try {
      if (aiMode === "esrgan") {
        const args: UpscaleArgs = { input: aiInput, output, model: aiModel, scale: aiScale, tile: aiTile, format: aiFormat };
        await invoke("upscale_video", { args });
      } else {
        const args: RifeArgs = { input: aiInput, output, model: aiModel, factor: aiFactor, format: aiFormat };
        await invoke("rife_interpolate", { args });
      }
    } catch (e) {
      runningRef.current = false;
      setRunning(false);
      setStage("Ошибка");
      setError(String(e));
    }
  };

  const pickSubInput = async () => {
    const file = await open({
      multiple: false,
      filters: [{ name: "Video", extensions: ["mp4", "mkv", "mov", "webm", "avi", "m4v"] }],
    });
    if (!file) return;
    setSubInput(file);
    setError(null);
  };

  const useQueueForSub = () => {
    const item = queueRef.current[0] ?? queue[0];
    if (!item) {
      setError(t("Очередь пуста"));
      return;
    }
    setSubInput(item.path);
    setError(null);
  };

  const subOutputPath = () => {
    if (!subInput) return null;
    const inDir = subInput.replace(/[\\/][^\\/]+$/, "");
    const outDir = settingsRef.current.outputDir || inDir;
    const base = subInput.split(/[\\/]/).pop() || "out.mp4";
    const stem = base.replace(/\.[^.]+$/, "");
    return subMode === "srt" ? `${outDir}\\${stem}.srt` : `${outDir}\\${stem}_subbed.mp4`;
  };

  const startSubtitle = async () => {
    if (runningRef.current) return;
    const output = subOutputPath();
    if (!subInput || !output) {
      setError(t("Сначала выберите видео"));
      return;
    }
    if (!subModel) {
      setError(t("Нет доступной модели Whisper"));
      return;
    }
    setError(null);
    setLogs([]);
    setProgress(0);
    setSpeed("N/A");
    setEta("N/A");
    setStage(subMode === "srt" ? "Whisper · SRT" : subMode === "soft" ? "Whisper · Softsub" : "Whisper · Hardsub");
    cancelRequestedRef.current = false;
    encodeStartRef.current = Date.now();
    const matched = queueRef.current.find((i) => i.path === subInput);
    videoDurationRef.current = matched?.duration ?? 0;
    activeItemRef.current = matched ?? null;
    runningRef.current = true;
    setRunning(true);
    try {
      const args: SubtitleArgs = {
        input: subInput,
        output,
        model: subModel,
        language: subLanguage,
        mode: subMode,
        audioCodec: subAudioCodec,
        audioBitrateKbps: subAudioBitrate,
        channels: subChannels,
        loudnorm: subLoudnorm,
        denoise: subDenoise,
        title: subTitle,
        fontSize: subFontSize,
        fontColor: subFontColor,
      };
      await invoke("subtitle_video", { args });
    } catch (e) {
      runningRef.current = false;
      setRunning(false);
      setStage("Ошибка");
      setError(String(e));
    }
  };

  const pickEditInput = async () => {
    const file = await open({ multiple: false, filters: [{ name: "Video", extensions: ["mp4", "mkv", "mov", "webm", "avi", "m4v"] }] });
    if (!file) return;
    setEditInput(file);
    setEditTrimOut(0);
    setEditCrop(null);
  };

  const useQueueForEdit = () => {
    const first = queueRef.current[0] ?? queue[0];
    if (!first) return;
    setEditInput(first.path);
    setEditTrimOut(first.duration);
  };

  const detectEditCrop = async () => {
    if (!editInput) return;
    try {
      const info = await invoke<CropInfo>("detect_crop", { path: editInput });
      setEditCrop(info);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  const editOutputPath = () => {
    if (!editInput) return "";
    const name = editInput.split(/[\\/]/).pop() ?? "video";
    const dot = name.lastIndexOf(".");
    const stem = dot > 0 ? name.slice(0, dot) : name;
    const ext = editMode === "gif" ? "gif" : editMode === "webp" ? "webp" : "mp4";
    const inDir = editInput.slice(0, Math.max(0, editInput.lastIndexOf("\\")));
    const outDir = settingsRef.current.outputDir || inDir;
    return `${outDir}\\${stem}_edit.${ext}`;
  };

  const startEdit = async () => {
    if (runningRef.current) return;
    const output = editOutputPath();
    if (!editInput || !output) {
      setError(t("Сначала выберите видео"));
      return;
    }
    setError(null);
    setLogs([]);
    setProgress(0);
    setSpeed("N/A");
    setEta("N/A");
    setStage(editMode === "gif" ? "GIF" : editMode === "webp" ? "WebP" : "Таймлайн");
    cancelRequestedRef.current = false;
    encodeStartRef.current = Date.now();
    const matched = queueRef.current.find((i) => i.path === editInput);
    videoDurationRef.current = Math.max(0, editTrimOut > editTrimIn ? editTrimOut - editTrimIn : (matched?.duration ?? 0) - editTrimIn);
    activeItemRef.current = matched ?? null;
    runningRef.current = true;
    setRunning(true);
    try {
      const args: EditArgs = {
        input: editInput,
        output,
        trimIn: editTrimIn,
        trimOut: editTrimOut,
        streamCopy: editStreamCopy,
        crop: editCrop,
        rotate: editRotate,
        resolution: editResolution,
        mode: editMode,
        fps: editFps,
        audio: editAudio,
      };
      await invoke("process_edit", { args });
    } catch (e) {
      runningRef.current = false;
      setRunning(false);
      setStage("Ошибка");
      setError(String(e));
    }
  };

  const checkEncoders = async () => {
    try {
      const [out, matrix] = await Promise.all([
        invoke<string>("ffmpeg_encoders"),
        invoke<CodecInfo[]>("ffmpeg_codec_matrix"),
      ]);
      setEncoders(out);
      setCodecMatrix(matrix);
    } catch (e) {
      setEncoders(String(e));
    }
  };

  const startWatch = async () => {
    const dir = await open({ directory: true });
    if (!dir) return;
    try {
      await invoke("watch_folder", { path: dir });
      setWatchDir(dir);
    } catch (e) {
      setError(String(e));
    }
  };

  const pickCompare = async (slot: "a" | "b") => {
    const file = await open({ multiple: false, filters: [{ name: "Video", extensions: ["mp4", "mkv", "mov", "webm", "avi", "m4v"] }] });
    if (!file) return;
    try {
      const proxy = await invoke<string>("prepare_compare_proxy", { path: file });
      const [url, data] = await Promise.all([
        invoke<string>("start_video_server", { path: proxy }),
        invoke("probe_media", { path: file }),
      ]);
      const item = parseProbe(data, file);
      if (slot === "a") {
        setVideoA(url);
        setComparePathA(file);
        setCompareFpsA(item.fps);
      } else {
        setVideoB(url);
        setComparePathB(file);
        setCompareFpsB(item.fps);
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const stepFrame = (delta: number) => {
    const fpsA = compareFpsA > 0 ? compareFpsA : 24;
    const fpsB = compareFpsB > 0 ? compareFpsB : 24;
    [videoARef.current, videoBRef.current].forEach((v, i) => {
      if (!v) return;
      const step = delta / (i === 0 ? fpsA : fpsB);
      const limit = Number.isFinite(v.duration) ? v.duration : Number.MAX_SAFE_INTEGER;
      v.currentTime = Math.max(0, Math.min(limit, v.currentTime + step));
    });
  };

  const runMetrics = async () => {
    if (!comparePathA || !comparePathB) return;
    try {
      const result = await invoke<QualityMetrics>("quality_metrics", {
        original: comparePathA,
        rendered: comparePathB,
      });
      setMetrics(result);
    } catch (e) {
      setError(String(e));
    }
  };

  const openOutput = async () => {
    try {
      await openPath(settings.outputDir || watchDir || ".");
    } catch (e) {
      setError(String(e));
    }
  };

  const savePreset = () => {
    const name = presetName.trim();
    if (!name) return;
    setCustomPresets((prev) => ({ ...prev, [name]: settings }));
    setPresetName("");
  };

  const exportPresets = async () => {
    const path = await save({ defaultPath: "rtx-presets.json", filters: [{ name: "JSON", extensions: ["json"] }] });
    if (path) await invoke("write_text_file", { path, contents: JSON.stringify(customPresets, null, 2) });
  };

  const importPresets = async () => {
    const path = await open({ multiple: false, filters: [{ name: "JSON", extensions: ["json"] }] });
    if (!path) return;
    try {
      const text = await invoke<string>("read_text_file", { path });
      setCustomPresets(JSON.parse(text));
    } catch (e) {
      setError(String(e));
    }
  };

  const cliCommand = useMemo(() => {
    const item = queue[0];
    if (!item) return "—";
    if (settings.targetSizeMb && settings.targetSizeMb > 0 && toolPaths) {
      const inDir = item.path.replace(/[\\/][^\\/]+$/, "");
      const outDir = settings.outputDir ?? inDir;
      const sameDir = outDir.replace(/[\\/]+$/, "") === inDir;
      const base = item.path.split(/[\\/]/).pop() || "out.mp4";
      const outName = sameDir ? base.replace(/(\.[^.]+)$/, "_master$1") : base;
      const v = targetBitrate?.videoKbps ?? 0;
      const a = targetBitrate?.audioKbps ?? (settings.audio === "opus" ? 128 : 192);
      const af = settings.hdrToSdr ? ",tonemap=hable" : "";
      return [
        `"${toolPaths.ffmpeg}"`, "-y", `-i "${item.path}"`,
        `-vf "fps=${Math.max(1, Math.round(item.fps))}${af}"`,
        `-b:v ${v}k -maxrate ${v}k -bufsize ${v * 2}k`,
        `-c:a ${settings.audio === "copy" ? "copy" : settings.audio} -b:a ${a}k`,
        `"${outDir}\\${outName}"`,
      ].join(" ");
    }
    const args = buildArgs(item, undefined, true);
    args.push("--no-color-metadata");
    if (!toolPaths) return `rtx_engine ${args.join(" ")}`;
    return [
      `"${toolPaths.engine}"`,
      "--ffmpeg", `"${toolPaths.ffmpeg}"`,
      "--ffprobe", `"${toolPaths.ffprobe}"`,
      "--rife", `"${toolPaths.rife}"`,
      "--models-dir", `"${toolPaths.models}"`,
      ...args,
    ].join(" ");
  }, [queue, settings, toolPaths, targetBitrate]);

  const filteredLogs = logs.filter(
    (l) => (logFilter === "ALL" || l.level === logFilter) && l.text.toLowerCase().includes(search.toLowerCase()),
  );

  return (
    <div className="relative h-screen overflow-hidden bg-[#09090B] text-zinc-200">
      <div className="pointer-events-none absolute inset-0 bg-[radial-gradient(900px_500px_at_15%_-10%,rgba(16,185,129,0.10),transparent),radial-gradient(700px_500px_at_90%_0%,rgba(6,182,212,0.08),transparent)]" />

      <header className="relative z-20 flex h-16 items-center gap-4 border-b border-white/[0.06] bg-[#09090B]/80 px-5 backdrop-blur-xl" data-tauri-drag-region>
        <div className="flex shrink-0 items-center gap-3">
          <img src={appLogo} alt="RTX Media Master" className="h-9 w-9 shrink-0 rounded-lg object-cover" />
          <div className="leading-tight">
            <div className="text-[13px] font-semibold tracking-tight text-white">RTX Media Master</div>
            <div className="text-[10px] uppercase tracking-[0.18em] text-emerald-400">Novator Edition · v{appVersion}</div>
          </div>
        </div>

        <nav
          ref={navRef}
          className="hide-scrollbar flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto rounded-2xl border border-white/[0.06] bg-white/[0.03] p-1"
          onWheel={(e) => {
            if (navRef.current) navRef.current.scrollLeft += e.deltaY;
          }}
          data-tauri-drag-region
        >
          {TABS.map(({ label, icon: Icon }, i) => (
            <button
              key={label}
              data-tab={i}
              title={t(label)}
              onClick={() => setTab(i)}
              className={cn(
                "relative flex shrink-0 items-center gap-1 whitespace-nowrap rounded-xl px-2 py-2 text-[11px] font-medium transition-colors",
                tab === i ? "text-white" : "text-zinc-500 hover:text-zinc-200",
              )}
            >
              {tab === i && (
                <motion.span
                  layoutId="active-tab"
                  className="absolute inset-0 rounded-xl border border-emerald-400/20 bg-gradient-to-r from-emerald-500/15 to-cyan-500/15"
                  transition={{ type: "spring", stiffness: 400, damping: 30 }}
                />
              )}
              <Icon size={14} className="relative z-10" />
              <span className="relative z-10 whitespace-nowrap">{t(label)}</span>
            </button>
          ))}
        </nav>

        <div className="flex shrink-0 items-center gap-3">
          <button
            type="button"
            onClick={toggleLang}
            className="flex h-8 shrink-0 items-center rounded-lg border border-white/[0.08] bg-white/[0.03] px-2 text-[11px] font-semibold tracking-wide text-zinc-300 transition-colors hover:bg-white/10 hover:text-white"
            title="RU / EN"
          >
            {lang === "ru" ? "RU" : "EN"}
          </button>
          <div
            title={gpu ? `${gpu.name} · ${gpu.temperature_c ?? "N/A"}°C · ${gpu.utilization_gpu ?? "N/A"}% · ${gpu.memory_used_mb ?? "N/A"}/${gpu.memory_total_mb ?? "N/A"} MB` : t("GPU недоступен")}
            className="hidden min-w-0 max-w-[190px] items-center gap-1.5 truncate rounded-xl border border-white/[0.06] bg-white/[0.03] px-2 py-1.5 xl:flex"
          >
            <Gauge size={13} className="shrink-0 text-emerald-400" />
            <span className="min-w-0 truncate text-[11px] text-zinc-300">
              {gpu?.name ? gpu.name.replace(/^NVIDIA\s+GeForce\s+/i, "") : "N/A"}
            </span>
            <span className="h-3 w-px shrink-0 bg-white/10" />
            <span className="tabular shrink-0 font-mono text-[11px] text-zinc-400">{gpu?.temperature_c ?? "N/A"}°C</span>
            <span className="tabular shrink-0 font-mono text-[11px] text-zinc-400">{gpu?.utilization_gpu ?? "N/A"}%</span>
            <span className="tabular shrink-0 font-mono text-[11px] text-zinc-400">{gpu?.memory_used_mb ?? "N/A"}M</span>
          </div>
          <Button variant="ghost" size="icon" title={t("Открыть выходную папку")} onClick={openOutput}>
            <FolderOpen size={16} />
          </Button>
          <div className="flex shrink-0 items-center gap-0.5">
            <button type="button" aria-label={t("Свернуть")} onClick={() => void win.minimize()} className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg text-zinc-400 hover:bg-white/10 hover:text-white"><Minus size={14} /></button>
            <button type="button" aria-label={t("Развернуть")} onClick={() => void win.toggleMaximize()} className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg text-zinc-400 hover:bg-white/10 hover:text-white"><Maximize2 size={13} /></button>
            <button type="button" aria-label={t("Закрыть")} onClick={() => void win.close()} className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg text-zinc-400 hover:bg-red-500/20 hover:text-red-300"><X size={15} /></button>
          </div>
        </div>
      </header>

      {error && (
        <div className="relative z-10 mx-5 mt-3 flex items-center gap-2 rounded-xl border border-red-500/25 bg-red-500/10 px-4 py-2 text-xs text-red-300">
          <AlertTriangle size={14} /> {error}
          <button className="ml-auto" onClick={() => setError(null)}><X size={14} /></button>
        </div>
      )}

      <main className="relative z-10 h-[calc(100vh-4rem)] overflow-y-auto px-5 pb-28 pt-5">
        <AnimatePresence mode="wait">
          <motion.div
            key={tab}
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -8 }}
            transition={{ duration: 0.22 }}
          >
            {tab === 0 && (
              <div className="space-y-5">
                <div className="grid grid-cols-4 gap-3">
                  {PRESETS.map(({ id, title, subtitle, icon: Icon, apply }) => (
                    <Card
                      key={id}
                      onClick={() => { setSettings((prev) => ({ ...prev, ...apply })); setActivePreset(id); }}
                      className={cn(
                        "group relative cursor-pointer overflow-hidden p-4 transition-all hover:-translate-y-0.5 hover:border-emerald-400/40",
                        activePreset === id && "border-emerald-400/40 bg-gradient-to-br from-emerald-500/10 to-cyan-500/5",
                      )}
                    >
                      <div className="mb-3 flex h-9 w-9 items-center justify-center rounded-xl bg-white/[0.06] text-emerald-300 group-hover:bg-emerald-500/15">
                        <Icon size={18} />
                      </div>
                      <div className="text-sm font-medium text-zinc-100">{t(title)}</div>
                      <div className="mt-1 text-[11px] text-zinc-500">{t(subtitle)}</div>
                      {activePreset === id && <Check size={14} className="absolute right-3 top-3 text-emerald-400" />}
                    </Card>
                  ))}
                </div>

                <Card className="p-4">
                  <div className="flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium text-zinc-100">{t("Очередь")}</div>
                      <div className="text-[11px] text-zinc-500">{queue.length} {t("файлов")} · {t("данные из ffprobe")}</div>
                    </div>
                    <div className="flex gap-2">
                      <Button variant="outline" size="sm" onClick={async () => { const d = await open({ directory: true }); if (d) set("outputDir", d); }}><FolderOpen size={13} />{t("Выходная папка")}</Button>
                      <Button variant="primary" size="sm" onClick={addFiles}><Plus size={14} />{t("Добавить видео")}</Button>
                    </div>
                  </div>

                  {queue.length === 0 ? (
                    <button onClick={addFiles} className="mt-4 flex w-full flex-col items-center gap-2 rounded-xl border border-dashed border-white/10 py-12 text-zinc-500 transition-colors hover:border-emerald-400/40 hover:bg-emerald-500/5">
                      <Film size={28} />
                      <span className="text-sm text-zinc-300">{t("Перетащите файлы или нажмите для выбора")}</span>
                      <span className="text-[11px]">{t("реальные метаданные извлекаются через ffprobe")}</span>
                    </button>
                  ) : (
                    <div className="mt-4 space-y-2">
                      {queue.map((item, i) => (
                        <Card key={item.id} className="flex items-center gap-4 p-3">
                          <div className="flex flex-col gap-0.5">
                            <button disabled={i === 0} onClick={() => moveItem(i, i - 1)} className="text-zinc-600 hover:text-emerald-400 disabled:opacity-20">▲</button>
                            <button disabled={i === queue.length - 1} onClick={() => moveItem(i, i + 1)} className="text-zinc-600 hover:text-emerald-400 disabled:opacity-20">▼</button>
                          </div>
                          <div className="flex h-12 w-20 items-center justify-center rounded-lg bg-black/50 text-zinc-600"><Film size={18} /></div>
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2">
                              <span className="truncate text-sm text-zinc-100">{item.name}</span>
                              {item.vfr && <Badge tone="amber">VFR</Badge>}
                            </div>
                            <div className="mt-1 flex flex-wrap gap-3 font-mono text-[10px] text-zinc-500">
                              <span>{fmtTime(item.duration)}</span>
                              <span>{item.width}×{item.height}</span>
                              <span>{item.fps.toFixed(3)} FPS</span>
                              <span>{item.codec}</span>
                              <span>{item.bitrateKbps} kbps</span>
                              <span>{item.sizeMb.toFixed(1)} MB</span>
                            </div>
                          </div>
                          <div className="flex items-center gap-2">
                            <Input type="number" value={item.trimIn} onChange={(e) => setQueue((p) => p.map((q) => q.id === item.id ? { ...q, trimIn: Number(e.target.value) } : q))} className="w-16" title={t("Trim In, сек")} />
                            <Input type="number" value={item.trimOut ?? ""} onChange={(e) => setQueue((p) => p.map((q) => q.id === item.id ? { ...q, trimOut: e.target.value === "" ? null : Number(e.target.value) } : q))} className="w-16" title={t("Trim Out, сек")} />
                            <Button variant="ghost" size="icon" title={t("Тест 5 сек")} onClick={() => startRender(5)}><Timer size={14} /></Button>
                            <Button variant="ghost" size="icon" title={t("Удалить")} onClick={() => removeItem(item.id)}><Trash2 size={14} /></Button>
                          </div>
                        </Card>
                      ))}
                    </div>
                  )}
                </Card>

                <Card className="p-4">
                  <SectionTitle title={t("Прогресс")} subtitle={t("Только реальные данные из вывода процесса")} right={<Badge tone={running ? "emerald" : "default"}>{t(stage)}</Badge>} />
                  <Progress value={progress} />
                  <div className="mt-3 grid grid-cols-4 gap-3 font-mono text-[11px] text-zinc-500">
                    <div>{t("Скорость:")}<span className="text-zinc-200">{speed}</span></div>
                    <div>ETA: <span className="text-zinc-200">{eta}</span></div>
                    <div>{t("Стадия:")}<span className="text-zinc-200">{t(stage)}</span></div>
                    <div>{t("Кодек:")}<span className="text-zinc-200">{settings.codec}</span></div>
                  </div>
                </Card>
              </div>
            )}

            {tab === 1 && (
              <div className="space-y-4">
                <SectionTitle title={t("Студия сравнения До / После")} subtitle={t("Локальный HTTP-поток с поддержкой Range · WebView2 надёжно играет MP4/H.264; MKV/HEVC — по системным кодектам")} />
                <div className="flex flex-wrap gap-2">
                  <Button variant="outline" size="sm" onClick={() => pickCompare("a")}><Upload size={13} />{t("Оригинал")}</Button>
                  <Button variant="outline" size="sm" onClick={() => pickCompare("b")}><Upload size={13} />{t("Результат")}</Button>
                  <Button variant="ghost" size="sm" onClick={() => stepFrame(-1)}>{t("-1 кадр")}</Button>
                  <Button variant="ghost" size="sm" onClick={() => stepFrame(1)}>{t("+1 кадр")}</Button>
                  <Select value={playbackSpeed} onChange={(e) => { const v = Number(e.target.value); setPlaybackSpeed(v); [videoARef.current, videoBRef.current].forEach((x) => x && (x.playbackRate = v)); }}>
                    <option value={0.25}>0.25x</option><option value={0.5}>0.5x</option><option value={1}>1x</option>
                  </Select>
                  <Select value={zoom} onChange={(e) => setZoom(Number(e.target.value))}>
                    <option value={1}>100%</option><option value={2}>200%</option><option value={3}>300%</option><option value={4}>400%</option>
                  </Select>
                  <Button variant="secondary" size="sm" onClick={() => {
                    const players = [videoARef.current, videoBRef.current];
                    if (syncPlay) players.forEach((v) => v?.pause());
                    else players.forEach((v) => v?.play().catch(() => {}));
                    setSyncPlay(!syncPlay);
                  }}>{syncPlay ? <Pause size={13} /> : <Play size={13} />} {syncPlay ? t("Пауза") : t("Синхронно")}</Button>
                  <Button variant="primary" size="sm" onClick={runMetrics}><ScanLine size={13} /> SSIM / PSNR</Button>
                </div>
                <div className="relative overflow-hidden rounded-2xl border border-white/[0.08] bg-black">
                  <div style={{ transform: `scale(${zoom})`, transformOrigin: "left center" }}>
                    <video ref={videoARef} src={videoA ?? undefined} controls className="h-[420px] w-full bg-black object-contain" />
                    <Badge className="absolute left-3 top-3">{t("Оригинал")}</Badge>
                  </div>
                  <div
                    className="absolute inset-0"
                    style={{ clipPath: `inset(0 ${100 - divider}% 0 0)`, transform: `scale(${zoom})`, transformOrigin: "left center" }}
                  >
                    <video ref={videoBRef} src={videoB ?? undefined} muted className="pointer-events-none h-[420px] w-full bg-black object-contain" />
                    <Badge tone="emerald" className="absolute left-3 bottom-3">{t("После")}</Badge>
                  </div>
                  <div className="pointer-events-none absolute inset-y-0 w-px bg-emerald-400/70" style={{ left: `${divider}%` }} />
                  <input type="range" min={0} max={100} value={divider} onChange={(e) => setDivider(Number(e.target.value))} className="absolute inset-x-4 bottom-3 z-10 opacity-30 hover:opacity-100" />
                </div>
                <Card className="p-4">
                  <div className="text-sm font-medium">{t("Объективные метрики")}</div>
                  <div className="mt-2 font-mono text-xs text-zinc-400">
                    {metrics ? <div className="flex flex-wrap gap-6"><span>SSIM: <span className="text-emerald-300">{metrics.ssim}</span></span><span>PSNR: <span className="text-cyan-300">{metrics.psnr}</span></span><span>VMAF: <span className="text-amber-300">{metrics.vmaf === null ? t("нет libvmaf") : metrics.vmaf.toFixed(3)}</span></span></div> : t("Нажмите «SSIM / PSNR» для реального расчета через ffmpeg")}
                  </div>
                  {queue.length > 0 && <div className="mt-2 font-mono text-[11px] text-zinc-500">{t("Вес original: ")}{queue[0].sizeMb.toFixed(1)} MB · {t("битрейт: ")}{queue[0].bitrateKbps} kbps</div>}
                </Card>
              </div>
            )}

            {tab === 2 && (
              <div className="grid grid-cols-2 gap-4">
                <Card className="p-5">
                  <SectionTitle title={t("GPU Core / Энкодер / VRAM / Температура")} subtitle={t("Реальный опрос nvidia-smi")} right={<Badge tone={gpu ? "emerald" : "red"}>{gpu ? t("онлайн") : "N/A"}</Badge>} />
                  <div className="space-y-3">
                    <div><div className="mb-1 flex justify-between text-[11px] text-zinc-500"><span>{t("GPU загрузка")}</span><span className="tabular font-mono text-zinc-200">{gpu?.utilization_gpu ?? "N/A"}%</span></div><Sparkline values={gpuHistory} /></div>
                    <div><div className="mb-1 flex justify-between text-[11px] text-zinc-500"><span>VRAM</span><span className="tabular font-mono text-zinc-200">{gpu?.memory_used_mb ?? "N/A"} MB</span></div><Sparkline values={vramHistory} color="#06b6d4" /></div>
                    <div><div className="mb-1 flex justify-between text-[11px] text-zinc-500"><span>{t("Температура")}</span><span className="tabular font-mono text-zinc-200">{gpu?.temperature_c ?? "N/A"}°C</span></div><Sparkline values={tempHistory} color="#f59e0b" /></div>
                  </div>
                </Card>

                <Card className="p-5">
                  <SectionTitle title={t("Матрица кодеков")} subtitle={t("Реальные null-тесты энкодеров ffmpeg")} right={<Button size="sm" variant="ghost" onClick={checkEncoders}><RotateCcw size={13} />{t("Проверить")}</Button>} />
                  <div className="grid grid-cols-2 gap-2">
                    {codecMatrix.map((c) => (
                      <div key={c.name} className="flex items-center justify-between gap-2 rounded-xl border border-white/[0.06] bg-white/[0.02] px-3 py-2">
                        <div className="min-w-0">
                          <div className="truncate text-xs text-zinc-200">{c.name}</div>
                          <div className="truncate text-[10px] text-zinc-500">{c.note}</div>
                        </div>
                        {c.available ? <CircleCheck size={15} className="shrink-0 text-emerald-400" /> : <CircleX size={15} className="shrink-0 text-zinc-600" />}
                      </div>
                    ))}
                    {!codecMatrix.length && <div className="col-span-2 text-xs text-zinc-600">{t("Проверка энкодеров…")}</div>}
                  </div>
                  {encoders && <pre className="mt-3 max-h-32 overflow-auto rounded-lg bg-black/40 p-2 font-mono text-[9px] text-zinc-600">{encoders.slice(0, 3000)}</pre>}
                </Card>

                <Card className="p-5">
                  <SectionTitle title={t("Компоненты конвейера")} subtitle={t("Проверка реальных путей")} />
                  <div className="space-y-2">
                    {components.map((c) => (
                      <div key={c.name} className="flex items-center gap-3 rounded-xl border border-white/[0.06] bg-white/[0.02] px-3 py-2">
                        {c.available ? <ShieldCheck size={15} className="text-emerald-400" /> : <AlertTriangle size={15} className="text-amber-400" />}
                        <span className="text-xs text-zinc-200">{c.name}</span>
                        <span className="ml-auto truncate font-mono text-[10px] text-zinc-600">{c.detail}</span>
                      </div>
                    ))}
                    {!components.length && <div className="text-xs text-zinc-600">{t("Проверка…")}</div>}
                  </div>
                </Card>

                <Card className="p-5">
                  <SectionTitle title={t("Паспорт системы")} subtitle="sysinfo · nvidia-smi · vulkaninfo" right={<Cpu size={16} className="text-emerald-400" />} />
                  <div className="space-y-2 text-xs">
                    {[
                      [t("ОС"), system?.os], ["CPU", system?.cpu], ["RAM", system?.ram_gb || undefined],
                      [t("Видеокарта"), system?.gpu], [t("Драйвер"), system?.driver], ["Vulkan", system?.vulkan],
                    ].map(([k, v]) => (
                      <div key={String(k)} className="flex justify-between gap-4 border-b border-white/[0.04] pb-1.5">
                        <span className="text-zinc-500">{k}</span><span className="truncate text-right font-mono text-zinc-300">{v ?? "N/A"}</span>
                      </div>
                    ))}
                  </div>
                </Card>

                <Card className="p-5">
                  <SectionTitle title={t("Инструменты и фильтры")} subtitle={t("Реальные вызовы CLI и ffmpeg -filters")} />
                  <div className="space-y-2">
                    {[...(extended?.components ?? []), ...(extended?.filters ?? [])].map((c) => (
                      <div key={c.name} className="flex items-start gap-3 rounded-xl border border-white/[0.06] bg-white/[0.02] px-3 py-2">
                        {c.available ? <CircleCheck size={15} className="mt-0.5 shrink-0 text-emerald-400" /> : <CircleX size={15} className="mt-0.5 shrink-0 text-zinc-600" />}
                        <div className="min-w-0">
                          <div className="truncate text-xs text-zinc-200">{c.name}</div>
                          <div className="truncate font-mono text-[10px] text-zinc-600">{c.detail}</div>
                        </div>
                      </div>
                    ))}
                    {!extended && <div className="text-xs text-zinc-600">{t("Проверка…")}</div>}
                  </div>
                </Card>

                <Card className="p-5">
                  <SectionTitle title={t("Сканер моделей")} subtitle={t("Реальный размер файлов на диске")} />
                  <div className="max-h-64 space-y-2 overflow-auto pr-1">
                    {(extended?.models ?? []).map((m) => (
                      <div key={`${m.kind}:${m.name}`} className="flex items-center gap-3 rounded-xl border border-white/[0.06] bg-white/[0.02] px-3 py-2">
                        <Badge tone={m.kind === "RIFE" ? "cyan" : m.kind === "Whisper" ? "violet" : "emerald"}>{m.kind}</Badge>
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-xs text-zinc-200">{m.name}</div>
                          <div className="truncate font-mono text-[10px] text-zinc-600">{m.path}</div>
                        </div>
                        <span className="tabular shrink-0 font-mono text-[10px] text-zinc-400">{(m.size_bytes / (1024 * 1024)).toFixed(1)} MB</span>
                      </div>
                    ))}
                    {!extended?.models.length && <div className="text-xs text-zinc-600">{t("Проверка…")}</div>}
                  </div>
                </Card>

                <Card className="p-5">
                  <SectionTitle
                    title={t("Менеджер моделей")}
                    subtitle={t("Точные размеры и SHA-256 из реальных файлов")}
                    right={<Button size="sm" variant="outline" onClick={reloadCatalog}><RefreshCw size={13} />{t("Обновить")}</Button>}
                  />
                  <div className="max-h-72 space-y-2 overflow-auto pr-1">
                    {modelCatalog.map((entry) => {
                      const installed = installedIds.includes(entry.id);
                      const active = downloading === entry.id;
                      return (
                        <div key={entry.id} className="rounded-xl border border-white/[0.06] bg-white/[0.02] p-3">
                          <div className="flex items-center gap-3">
                            <Badge tone={entry.kind === "RIFE" ? "cyan" : entry.kind === "Whisper" ? "violet" : "emerald"}>{entry.kind}</Badge>
                            <div className="min-w-0 flex-1">
                              <div className="truncate text-xs text-zinc-100">{entry.name}</div>
                              <div className="truncate text-[10px] text-zinc-500">{entry.description}</div>
                            </div>
                            <span className="tabular shrink-0 font-mono text-[10px] text-zinc-400">{(entry.sizeBytes / 1048576).toFixed(1)} MB</span>
                            {installed ? (
                              <Button size="sm" variant="ghost" onClick={() => deleteCatalogModel(entry)}><Trash2 size={13} />{t("Удалить")}</Button>
                            ) : entry.files.every((f) => f.url) ? (
                              <Button size="sm" variant="primary" disabled={!!downloading} onClick={() => downloadCatalogModel(entry)}><Download size={13} />{active ? t("Скачивание…") : t("Скачать")}</Button>
                            ) : (
                              <Badge tone="amber">{t("Нет официального URL")}</Badge>
                            )}
                          </div>
                          {active && downloadProgress && (
                            <div className="mt-2">
                              <Progress value={downloadProgress.percent} />
                              <div className="mt-1 flex justify-between font-mono text-[10px] text-zinc-500">
                                <span>{downloadProgress.file}</span>
                                <span>{(downloadProgress.speedBps / 1048576).toFixed(2)} MB/s · {downloadProgress.percent.toFixed(0)}%</span>
                              </div>
                            </div>
                          )}
                        </div>
                      );
                    })}
                    {!modelCatalog.length && <div className="text-xs text-zinc-600">{t("Проверка каталога…")}</div>}
                  </div>
                </Card>
              </div>
            )}

            {tab === 3 && (
              <div className="space-y-5">
                <SectionTitle title={t("Пресеты и Автоматизация")} subtitle={t("Сохранение в localStorage · экспорт/импорт JSON · наблюдение за папкой")} />
                <Card className="p-5">
                  <div className="flex flex-wrap items-center gap-2">
                    <Input placeholder={t("Имя пресета")} value={presetName} onChange={(e) => setPresetName(e.target.value)} className="w-56" />
                    <Button variant="primary" size="sm" onClick={savePreset} disabled={!presetName.trim()}><Plus size={13} />{t("Сохранить текущий")}</Button>
                    <Button variant="outline" size="sm" onClick={exportPresets}><Download size={13} />{t("Экспорт JSON")}</Button>
                    <Button variant="outline" size="sm" onClick={importPresets}><Upload size={13} />{t("Импорт JSON")}</Button>
                  </div>
                  <div className="mt-4 grid grid-cols-3 gap-3">
                    {Object.entries(customPresets).map(([name, cfg]) => (
                      <Card key={name} className="flex items-center gap-3 p-3">
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-sm text-zinc-100">{name}</div>
                          <div className="font-mono text-[10px] text-zinc-500">{cfg.codec} · {cfg.profile} · CRF {cfg.crf}</div>
                        </div>
                        <Button size="icon" variant="ghost" onClick={() => setSettings(cfg)}><Play size={13} /></Button>
                        <Button size="icon" variant="ghost" onClick={() => setCustomPresets((p) => { const n = { ...p }; delete n[name]; return n; })}><Trash2 size={13} /></Button>
                      </Card>
                    ))}
                    {!Object.keys(customPresets).length && <div className="col-span-3 text-xs text-zinc-600">{t("Сохраненных пресетов нет")}</div>}
                  </div>
                </Card>

                <Card className="p-5">
                  <SectionTitle title={t("Папка наблюдения")} subtitle={t("Новые видеофайлы автоматически добавляются в очередь")} right={<Button size="sm" variant="primary" onClick={startWatch}><FolderClock size={13} />{t("Выбрать папку")}</Button>} />
                  <div className="font-mono text-xs text-zinc-500">{watchDir ?? t("папка не выбрана")}</div>
                  <div className="mt-3 max-h-48 space-y-1 overflow-auto rounded-xl bg-black/30 p-3 font-mono text-[10px] text-zinc-500">
                    {watchEvents.length ? watchEvents.map((e, i) => <div key={i}>{e}</div>) : <div>{t("событий нет")}</div>}
                  </div>
                </Card>
              </div>
            )}

            {tab === 5 && (
              <div className="space-y-4">
                <SectionTitle
                  title={t("Whisper: субтитры и аудио")}
                  subtitle={t("whisper-cli + GGML · WAV 16 кГц моно · реальный прогресс")}
                  right={<Button size="sm" variant="outline" onClick={reloadAi}>{t("Обновить")}</Button>}
                />
                <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
                  <Card className="p-4">
                    <SectionTitle title={t("Источник")} subtitle={t("Файл с диска или первый файл очереди")} />
                    <div className="flex flex-wrap gap-2">
                      <Button size="sm" onClick={pickSubInput}><Plus size={13} />{t("Выбрать видео")}</Button>
                      <Button size="sm" variant="outline" onClick={useQueueForSub}>{t("Из очереди")}</Button>
                    </div>
                    <div className="mt-3 break-all rounded-xl bg-black/40 p-3 font-mono text-[11px] text-zinc-400">{subInput || t("файл не выбран")}</div>
                    <div className="mt-3 space-y-1.5">
                      {toolStatus.filter((c) => /whisper/i.test(c.name)).length ? toolStatus.filter((c) => /whisper/i.test(c.name)).map((c, i) => (
                        <div key={i} className="flex items-center justify-between gap-2 text-xs">
                          <span className="truncate text-zinc-400">{c.name}</span>
                          <Badge tone={c.available ? "emerald" : "red"}>{c.available ? c.detail || "OK" : c.detail || t("не найден")}</Badge>
                        </div>
                      )) : <div className="text-xs text-zinc-600">{t("Проверка инструментов…")}</div>}
                    </div>
                  </Card>

                  <Card className="p-4">
                    <SectionTitle title={t("Обработка")} subtitle={t("SRT рядом с файлом · softsub без перекодирования видео · hardsub через фильтр subtitles")} />
                    <div className="grid grid-cols-2 gap-3">
                      <div className="col-span-2">
                        <Field label={t("Модель Whisper")}>
                          <Select value={subModel} onChange={(e) => setSubModel(e.target.value)} className="w-full">
                            {models.filter((m) => m.kind === "Whisper").map((m) => (
                              <option key={m.path} value={m.name}>{m.name} · {m.size_mb.toFixed(1)} {t("МБ")}</option>
                            ))}
                          </Select>
                        </Field>
                      </div>
                      <Field label={t("Язык")}>
                        <Select value={subLanguage} onChange={(e) => setSubLanguage(e.target.value)}>
                          <option value="auto">auto</option>
                          <option value="ru">ru</option>
                          <option value="en">en</option>
                          <option value="ja">ja</option>
                          <option value="de">de</option>
                          <option value="fr">fr</option>
                          <option value="es">es</option>
                          <option value="zh">zh</option>
                          <option value="ko">ko</option>
                        </Select>
                      </Field>
                      <Field label={t("Режим")}>
                        <Select value={subMode} onChange={(e) => setSubMode(e.target.value as "srt" | "soft" | "hard")}>
                          <option value="srt">{t("SRT рядом")}</option>
                          <option value="soft">Softsub (mux)</option>
                          <option value="hard">{t("Hardsub (в видео)")}</option>
                        </Select>
                      </Field>
                      <Field label={t("Аудиокодек")}>
                        <Select value={subAudioCodec} onChange={(e) => setSubAudioCodec(e.target.value)}>
                          <option value="copy">Copy</option>
                          <option value="aac">AAC</option>
                          <option value="opus">Opus</option>
                          <option value="flac">FLAC</option>
                        </Select>
                      </Field>
                      <Field label={t("Битрейт, kbps")}>
                        <Input type="number" min={32} max={512} value={subAudioBitrate} onChange={(e) => setSubAudioBitrate(Number(e.target.value))} />
                      </Field>
                      <Field label={t("Каналы")}>
                        <Select value={subChannels} onChange={(e) => setSubChannels(e.target.value)}>
                          <option value="original">{t("Исходные")}</option>
                          <option value="stereo">Stereo 2.0</option>
                          <option value="mono">Mono</option>
                        </Select>
                      </Field>
                      <Field label={t("Шумоподавление")}>
                        <Select value={subDenoise} onChange={(e) => setSubDenoise(e.target.value)}>
                          <option value="none">{t("Выкл")}</option>
                          <option value="afftdn">afftdn</option>
                          <option value="arnndn">{t("arnndn (нужна модель)")}</option>
                        </Select>
                      </Field>
                      <Toggle checked={subLoudnorm} onChange={setSubLoudnorm} label="Loudnorm −14 LUFS" />
                      <Field label={t("Заголовок (опционально)")}>
                        <Input value={subTitle} onChange={(e) => setSubTitle(e.target.value)} placeholder={t("Имя файла без тегов")} />
                      </Field>
                      {subMode === "hard" && (
                        <>
                          <Field label={t("Размер шрифта")}>
                            <Input type="number" min={8} max={96} value={subFontSize} onChange={(e) => setSubFontSize(Number(e.target.value))} />
                          </Field>
                          <Field label={t("Цвет (ASS)")}>
                            <Input value={subFontColor} onChange={(e) => setSubFontColor(e.target.value)} />
                          </Field>
                        </>
                      )}
                    </div>
                    <div className="mt-3 break-all rounded-xl bg-black/40 p-3 font-mono text-[11px] text-zinc-500">{t("Выход:")} {subOutputPath() || "—"}</div>
                    <div className="mt-3 flex gap-2">
                      <Button size="sm" variant="primary" disabled={running} onClick={startSubtitle}><Captions size={13} />{t("Запустить")}</Button>
                      <Button size="sm" variant="danger" disabled={!running} onClick={cancelRender}><Square size={13} />{t("Стоп")}</Button>
                    </div>
                  </Card>
                </div>
              </div>
            )}

            {tab === 6 && (
              <div className="space-y-4">
                <SectionTitle
                  title={t("Таймлайн: резка и монтаж")}
                  subtitle={t("Только реальные данные ffprobe и FFmpeg — stream copy отключается при любом фильтре")}
                  right={<Button variant="secondary" size="sm" onClick={() => void cancelRender()} disabled={!running}><Square size={13} />{t("Стоп")}</Button>}
                />
                <div className="grid gap-4 xl:grid-cols-2">
                  <Card className="p-4">
                    <div className="mb-3 text-sm font-medium text-zinc-200">{t("Источник")}</div>
                    <div className="flex flex-wrap gap-2">
                      <Button variant="secondary" size="sm" onClick={() => void pickEditInput()}><Film size={13} />{t("Выбрать видео")}</Button>
                      <Button variant="ghost" size="sm" onClick={useQueueForEdit}>{t("Из очереди")}</Button>
                    </div>
                    <p className="mt-3 break-all font-mono text-[11px] text-zinc-500">{editInput ?? t("Файл не выбран")}</p>
                    <div className="mt-4 grid grid-cols-2 gap-3">
                      <Field label={t("In, сек")}>
                        <Input type="number" min={0} step={0.1} value={editTrimIn} onChange={(v) => setEditTrimIn(Number(v))} />
                      </Field>
                      <Field label={t("Out, сек")}>
                        <Input type="number" min={0} step={0.1} value={editTrimOut} onChange={(v) => setEditTrimOut(Number(v))} />
                      </Field>
                    </div>
                    <div className="mt-3">
                      <Toggle checked={editStreamCopy} onChange={setEditStreamCopy} label={t("Stream copy (без перекодирования)")} />
                    </div>
                    <div className="mt-4 flex items-center gap-2">
                      <Button variant="outline" size="sm" onClick={() => void detectEditCrop()} disabled={!editInput || running}><Crop size={13} /> Auto-Crop</Button>
                      <span className="text-[11px] text-zinc-500">
                        {editCrop ? `${editCrop.width}×${editCrop.height}+${editCrop.x}+${editCrop.y} · ${editCrop.samples} ${t("проб")}` : t("не обнаружено")}
                      </span>
                    </div>
                  </Card>

                  <Card className="p-4">
                    <div className="mb-3 text-sm font-medium text-zinc-200">{t("Обработка")}</div>
                    <div className="grid grid-cols-2 gap-3">
                      <Field label={t("Поворот / отражение")}>
                        <Select value={editRotate} onChange={(e) => setEditRotate(e.target.value)}>
                          <option value="none">{t("Без изменений")}</option>
                          <option value="90cw">{t("90° по часовой")}</option>
                          <option value="90ccw">{t("90° против часовой")}</option>
                          <option value="180">180°</option>
                          <option value="fliph">{t("Отразить по горизонтали")}</option>
                          <option value="flipv">{t("Отразить по вертикали")}</option>
                        </Select>
                      </Field>
                      <Field label={t("Разрешение")}>
                        <Select value={editResolution} onChange={(e) => setEditResolution(e.target.value)}>
                          <option value="original">{t("Исходное")}</option>
                          <option value="720p">720p</option>
                          <option value="1080p">1080p</option>
                          <option value="1440p">1440p</option>
                          <option value="4k">4K (2160p)</option>
                        </Select>
                      </Field>
                      <Field label={t("Результат")}>
                        <Select value={editMode} onChange={(e) => setEditMode(e.target.value)}>
                          <option value="video">{t("Видео MP4")}</option>
                          <option value="gif">{t("GIF (палитра)")}</option>
                          <option value="webp">{t("Анимированный WebP")}</option>
                        </Select>
                      </Field>
                      <Field label="FPS (GIF/WebP)">
                        <Input type="number" min={1} max={60} value={editFps} onChange={(v) => setEditFps(Number(v))} />
                      </Field>
                    </div>
                    <div className="mt-3">
                      <Toggle checked={editAudio} onChange={setEditAudio} label={t("Сохранить аудио")} />
                    </div>
                    <p className="mt-4 break-all font-mono text-[11px] text-zinc-500">{editOutputPath()}</p>
                    <Button className="mt-3 w-full" onClick={() => void startEdit()} disabled={!editInput || running}>
                      {running ? <Pause size={14} /> : <Play size={14} />} {t("Запустить")}
                    </Button>
                    <p className="mt-2 text-[11px] text-zinc-600">{t("GIF строится через palettegen/paletteuse, WebP — через libwebp_anim. Stream copy применяется только если нет активных фильтров.")}</p>
                  </Card>
                </div>
              </div>
            )}

            {tab === 7 && (
              <div className="space-y-4">
                <SectionTitle title={t("Журнал и CLI")} subtitle={t("Поток вывода rtx_engine · реальная проверка ffprobe")} />
                <Card className="p-4">
                  <div className="flex flex-wrap items-center gap-2">
                    <div className="relative flex-1 min-w-[200px]">
                      <Search size={14} className="absolute left-3 top-2.5 text-zinc-600" />
                      <Input value={search} onChange={(e) => setSearch(e.target.value)} placeholder={t("Поиск по журналу")} className="pl-9" />
                    </div>
                    {(["ALL", "INFO", "WARN", "ERROR"] as const).map((f) => (
                      <Button key={f} size="sm" variant={logFilter === f ? "primary" : "ghost"} onClick={() => setLogFilter(f)}>{f}</Button>
                    ))}
                    <Button size="sm" variant="outline" onClick={() => { const text = filteredLogs.map((l) => `[${l.time}] ${l.level} ${l.text}`).join("\n"); const blob = new Blob([text], { type: "text/plain" }); const a = document.createElement("a"); a.href = URL.createObjectURL(blob); a.download = "rtx-media-master.log"; a.click(); }}><Download size={13} />{t("Экспорт")}</Button>
                    <Button size="sm" variant="outline" onClick={() => navigator.clipboard.writeText(cliCommand)}><Copy size={13} />{t("Скопировать CLI")}</Button>
                  </div>
                  <div className="mt-3 max-h-[420px] overflow-auto rounded-xl bg-black/40 p-3 font-mono text-[11px] leading-relaxed">
                    {filteredLogs.map((l, i) => (
                      <div key={i} className={cn("flex gap-3", l.level === "ERROR" && "text-red-400", l.level === "WARN" && "text-amber-400", l.level === "INFO" && "text-zinc-400")}>
                        <span className="text-zinc-700">{l.time}</span><span className="w-10 shrink-0">{l.level}</span><span className="break-all">{l.text}</span>
                      </div>
                    ))}
                    {!filteredLogs.length && <div className="text-zinc-700">{t("журнал пуст")}</div>}
                  </div>
                </Card>
                <Card className="p-4">
                  <SectionTitle title={t("CLI-команда")} subtitle={t("Формируется из реальных параметров очереди · системные пути (ffmpeg, ffprobe, rife, модели) подставляются автоматически")} />
                  <pre className="overflow-auto rounded-xl bg-black/40 p-3 font-mono text-[11px] text-emerald-300">{cliCommand}</pre>
                </Card>
                <Card className="p-4">
                  <SectionTitle title={t("Верификация ffprobe")} subtitle={t("Проверка выбранного файла")} right={<Button size="sm" variant="outline" onClick={addFiles}>{t("Выбрать файл")}</Button>} />
                  {queue.length ? <pre className="max-h-64 overflow-auto rounded-xl bg-black/40 p-3 font-mono text-[10px] text-zinc-500">{JSON.stringify(queue[0].probe, null, 2)}</pre> : <div className="text-xs text-zinc-600">{t("файл не выбран")}</div>}
                </Card>
              </div>
            )}

            {tab === 4 && (
              <div className="space-y-5">
                <SectionTitle
                  title={t("AI-апскейл и интерполяция")}
                  subtitle={t("Real-ESRGAN / RIFE через ncnn-vulkan · реальные модели, реальный прогресс")}
                  right={<Button size="sm" variant="outline" onClick={reloadAi}>{t("Обновить")}</Button>}
                />
                <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
                  <Card className="p-4">
                    <SectionTitle title={t("Источник")} subtitle={t("Файл с диска или первый файл очереди")} />
                    <div className="flex flex-wrap gap-2">
                      <Button size="sm" onClick={pickAiInput}><Plus size={13} />{t("Выбрать видео")}</Button>
                      <Button size="sm" variant="outline" onClick={() => { const item = queueRef.current[0]; if (item) { setAiInput(item.path); setError(null); } }}>{t("Из очереди")}</Button>
                    </div>
                    <div className="mt-3 break-all rounded-xl bg-black/40 p-3 font-mono text-[11px] text-zinc-400">{aiInput || t("файл не выбран")}</div>
                    <div className="mt-3 space-y-1.5">
                      {toolStatus.length ? toolStatus.map((c, i) => (
                        <div key={i} className="flex items-center justify-between gap-2 text-xs">
                          <span className="truncate text-zinc-400">{c.name}</span>
                          <Badge tone={c.available ? "emerald" : "red"}>{c.available ? c.detail || "OK" : c.detail || t("не найден")}</Badge>
                        </div>
                      )) : <div className="text-xs text-zinc-600">{t("Проверка инструментов…")}</div>}
                    </div>
                  </Card>

                  <Card className="p-4">
                    <SectionTitle title={t("Обработка")} subtitle={t("Кадры извлекаются FFmpeg и собираются обратно с аудио, субтитрами и главами")} />
                    <div className="grid grid-cols-2 gap-3">
                      <div className="col-span-2 flex gap-2">
                        <Button size="sm" variant={aiMode === "esrgan" ? "primary" : "outline"} onClick={() => { setAiMode("esrgan"); setAiModel(models.find((m) => m.kind === "Real-ESRGAN")?.name || ""); }}>Real-ESRGAN</Button>
                        <Button size="sm" variant={aiMode === "rife" ? "primary" : "outline"} onClick={() => { setAiMode("rife"); setAiModel(models.find((m) => m.kind === "RIFE")?.name || ""); }}>RIFE</Button>
                      </div>
                      <div className="col-span-2">
                        <Field label={t("Модель")}>
                          <Select value={aiModel} onChange={(e) => setAiModel(e.target.value)} className="w-full">
                            {models.filter((m) => m.kind === (aiMode === "esrgan" ? "Real-ESRGAN" : "RIFE")).map((m) => (
                              <option key={`${m.kind}/${m.name}`} value={m.name}>{m.name} · {m.size_mb.toFixed(1)} {t("МБ")}</option>
                            ))}
                          </Select>
                        </Field>
                      </div>
                      {aiMode === "esrgan" ? (
                        <>
                          <Field label={t("Масштаб")}>
                            <Select value={String(aiScale)} onChange={(e) => setAiScale(Number(e.target.value))}>
                              <option value="2">2x</option><option value="3">3x</option><option value="4">4x</option>
                            </Select>
                          </Field>
                          <Field label={t("Tile (0 = авто)")}>
                            <Input type="number" min={0} value={aiTile} onChange={(e) => setAiTile(Number(e.target.value))} />
                          </Field>
                        </>
                      ) : (
                        <Field label={t("Фактор")}>
                          <Select value={String(aiFactor)} onChange={(e) => setAiFactor(Number(e.target.value))}>
                            <option value="2">2x</option><option value="3">3x</option><option value="4">4x</option>
                          </Select>
                        </Field>
                      )}
                      <Field label={t("Кадры")}>
                        <Select value={aiFormat} onChange={(e) => setAiFormat(e.target.value)}>
                          <option value="png">PNG</option><option value="jpg">JPG</option><option value="webp">WebP</option>
                        </Select>
                      </Field>
                    </div>
                    <div className="mt-3 break-all rounded-xl bg-black/40 p-3 font-mono text-[10px] text-emerald-300">{aiOutputPath() || t("выходной путь появится после выбора файла")}</div>
                    <div className="mt-3 flex gap-2">
                      <Button onClick={startAi} disabled={running || !aiInput || !aiModel}><Wand2 size={14} />{t("Запустить")}</Button>
                      <Button variant="outline" onClick={cancelRender} disabled={!running}><Square size={13} />{t("Стоп")}</Button>
                    </div>
                  </Card>
                </div>

                <Card className="p-4">
                  <SectionTitle title={t("Обнаруженные модели")} subtitle={`${t("Реальное сканирование models/ · ")}${models.length} ${t("моделей")}`} />
                  <div className="grid grid-cols-1 gap-2 md:grid-cols-2 xl:grid-cols-3">
                    {models.map((m) => (
                      <div key={`${m.kind}/${m.name}`} className="rounded-xl border border-white/[0.06] bg-white/[0.02] p-3 text-xs">
                        <div className="flex items-center justify-between gap-2">
                          <span className="truncate font-medium text-zinc-200">{m.name}</span>
                          <Badge tone={m.kind === "Real-ESRGAN" ? "cyan" : "emerald"}>{m.kind}</Badge>
                        </div>
                        <div className="mt-1 break-all text-zinc-500">{m.size_mb.toFixed(1)} {t("МБ")} · {m.path}</div>
                      </div>
                    ))}
                    {!models.length && <div className="text-xs text-zinc-600">{t("модели не найдены")}</div>}
                  </div>
                </Card>
              </div>
            )}

            {tab === 8 && (
              <Suspense fallback={<div className="text-sm text-zinc-500">{t("Загрузка…")}</div>}>
                <LazyAbout appVersion={appVersion} licenseText={licenseText} noticeText={noticeText} />
              </Suspense>
            )}
          </motion.div>
        </AnimatePresence>
      </main>

      {tab === 0 && (
        <div className="fixed bottom-5 left-1/2 z-30 w-[min(1180px,calc(100%-2.5rem))] -translate-x-1/2">
          <motion.div layout className="rounded-2xl border border-white/[0.08] bg-zinc-900/85 p-3 shadow-[0_24px_80px_rgba(0,0,0,0.6)] backdrop-blur-2xl">
            <div className="flex flex-wrap items-center gap-2">
              <Select value={settings.codec} onChange={(e) => set("codec", e.target.value)} className="w-auto min-w-[130px] pl-3 pr-8 whitespace-nowrap"><option value="auto">AV1/HEVC Auto</option><option value="av1">AV1</option><option value="hevc">HEVC</option><option value="h264">H.264</option><option value="vvc">VVC</option></Select>
              <Select value={settings.fps} onChange={(e) => set("fps", e.target.value)} className="w-auto min-w-[130px] pl-3 pr-8 whitespace-nowrap"><option value="original">{t("Исходный")}</option><option value="60">60</option><option value="120">120</option><option value="2x">2x</option><option value="3x">3x</option></Select>
              <Select value={settings.profile} onChange={(e) => set("profile", e.target.value)} className="w-auto min-w-[130px] pl-3 pr-8 whitespace-nowrap"><option value="compact">Compact</option><option value="balanced">Balanced</option><option value="quality">Quality</option></Select>
              <Select value={settings.targetSizeMb === null ? "crf" : String(settings.targetSizeMb)} onChange={(e) => set("targetSizeMb", e.target.value === "crf" ? null : Number(e.target.value))} className="w-auto min-w-[140px] pl-3 pr-8 whitespace-nowrap"><option value="crf">CRF / CQ</option><option value="8">{t("8 МБ")}</option><option value="10">{t("10 МБ")}</option><option value="25">{t("25 МБ")}</option><option value="50">{t("50 МБ")}</option><option value="100">{t("100 МБ")}</option></Select>
              <div className="rounded-xl border border-white/[0.06] bg-white/[0.03] px-3 py-1.5"><Toggle checked={settings.enhance} onChange={(v) => set("enhance", v)} label="Enhance" /></div>
              <Button variant="ghost" size="sm" onClick={() => setProOpen(!proOpen)} className="ml-auto"><SlidersHorizontal size={14} /> Pro Studio <ChevronDown size={13} className={cn("transition-transform", proOpen && "rotate-180")} /></Button>
              <Button variant="primary" size="lg" disabled={!queue.length || running} onClick={() => startRender()}><Play size={16} />{t("Запустить")}</Button>
              <Button variant="secondary" size="icon" disabled={!running} onClick={cancelRender} title={t("Отмена")}><Square size={14} /></Button>
            </div>
            <AnimatePresence>
              {proOpen && (
                <motion.div initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} className="overflow-hidden">
                  <div className="mt-3 grid grid-cols-8 gap-3 border-t border-white/[0.06] pt-3">
                    <Field label="CRF / CQ"><Input type="number" value={settings.crf} onChange={(e) => set("crf", Number(e.target.value))} /></Field>
                    <Field label={t("Размер, МБ")}><Input type="number" min={1} value={settings.targetSizeMb ?? ""} placeholder={t("вручную")} onChange={(e) => set("targetSizeMb", e.target.value ? Number(e.target.value) : null)} /></Field>
                    <Field label={t("Аудио")}><Select value={settings.audio} onChange={(e) => set("audio", e.target.value)} className="w-full"><option value="copy">{t("Копировать")}</option><option value="aac">AAC 192k</option><option value="opus">Opus 128k</option></Select></Field>
                    <Field label={t("Масштаб")}><Select value={settings.scale} onChange={(e) => set("scale", e.target.value)} className="w-full"><option value="original">{t("Оригинал")}</option><option value="3840x2160">4K</option><option value="2560x1440">2K</option><option value="1920x1080">1080p</option><option value="1280x720">720p</option></Select></Field>
                    <Field label={t("После завершения")}><Select value={settings.afterComplete} onChange={(e) => set("afterComplete", e.target.value)} className="w-full"><option value="none">{t("Ничего")}</option><option value="folder">{t("Открыть папку")}</option><option value="sound">{t("Звуковой сигнал")}</option><option value="sleep">{t("Сон")}</option><option value="shutdown">{t("Выключение")}</option></Select></Field>
                    <div className="col-span-2 flex flex-col gap-2">
                      <div className="rounded-xl border border-white/[0.06] bg-white/[0.03] px-3 py-1.5"><Toggle checked={settings.hdrToSdr} onChange={(v) => set("hdrToSdr", v)} label="HDR → SDR" /></div>
                      <div className="text-[10px] text-zinc-500">{colorInfo ? `${colorInfo.space} · ${colorInfo.transfer} · ${colorInfo.pixFmt}` : t("цвет ffprobe недоступен")}</div>
                    </div>
                    <div className="col-span-2 flex items-end gap-2">
                      <Input placeholder={t("Имя пресета")} value={presetName} onChange={(e) => setPresetName(e.target.value)} />
                      <Button variant="outline" size="md" onClick={savePreset} disabled={!presetName.trim()} className="shrink-0"><Plus size={14} />{t("Сохранить")}</Button>
                    </div>
                    {targetBitrate && (
                      <div className="col-span-8 rounded-xl border border-emerald-400/20 bg-emerald-500/[0.06] px-3 py-2 text-[11px] text-emerald-200">
                        {t("Расчёт: видео ")}{targetBitrate.videoKbps} kbit/s · {t("аудио")} {targetBitrate.audioKbps} kbit/s · {t("служебные")} {targetBitrate.overheadKbps} kbit/s · {t("всего")} {targetBitrate.totalKbps} kbit/s
                      </div>
                    )}
                    {targetResult && (
                      <div className="col-span-8 rounded-xl border border-cyan-400/20 bg-cyan-500/[0.06] px-3 py-2 text-[11px] text-cyan-200">
                        {t("Финальный размер")}: {(targetResult.finalSizeBytes / 1048576).toFixed(2)} MB / {(targetResult.targetSizeBytes / 1048576).toFixed(2)} MB · {t("Попыток")}: {targetResult.attempts} · {targetResult.finalBitrateKbps} kbps
                      </div>
                    )}
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </motion.div>
        </div>
      )}
    </div>
  );
}
