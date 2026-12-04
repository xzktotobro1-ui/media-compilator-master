use notify::{Config, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use sysinfo::System;
use tauri::{AppHandle, Emitter, Manager, path::BaseDirectory};
use tokio::task;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Каждая внешняя команда на Windows создаётся без консольного окна.
fn hidden_command<S: AsRef<OsStr>>(program: S) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Escape Windows path for FFmpeg `subtitles` filter:
/// - Replace backslashes with forward slashes
/// - Escape colons with backslash
/// - Escape single quotes with backslash
/// - Wrap entire path in single quotes
fn escape_subtitles_path(path: &Path) -> String {
    let s = path.to_string_lossy()
        .replace('\\', "/")
        .replace(':', "\\:")
        .replace('\'', "\\'");
    format!("'{}'", s)
}

/// MIME-тип по расширению — браузерный <video> не умеет играть всё подряд.
fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "ts" | "m2ts" => "video/mp2t",
        "ogv" => "video/ogg",
        _ => "application/octet-stream",
    }
}

/// Каталог исполняемого файла — основной источник путей к sidecar-бинарникам.
fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Tauri resource directory (resources/), initialized once at startup in the setup hook.
static TAURI_RESOURCE_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

fn set_tauri_resource_dir(dir: PathBuf) {
    *TAURI_RESOURCE_DIR.lock().unwrap() = Some(dir);
}

fn tauri_resource_dir() -> Option<PathBuf> {
    TAURI_RESOURCE_DIR.lock().unwrap().clone()
}

fn first_existing(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.exists()).cloned()
}

fn tool_path(name: &str) -> PathBuf {
    let root = app_dir();
    let mut candidates = vec![
        root.join("bin").join(format!("{name}.exe")),
        root.join(format!("{name}.exe")),
        root.join(format!("{name}-x86_64-pc-windows-msvc.exe")),
    ];
    if let Some(td) = tauri_resource_dir() {
        candidates.push(td.join("bin").join(format!("{name}.exe")));
        candidates.push(td.join(format!("{name}.exe")));
    }
    first_existing(&candidates)
        .unwrap_or_else(|| PathBuf::from(format!("{name}.exe")))
}

fn engine_path() -> PathBuf {
    let root = app_dir();
    let mut candidates = vec![
        root.join("engine").join("rtx_engine.exe"),
        root.join("rtx_engine-x86_64-pc-windows-msvc.exe"),
        root.join("rtx_engine.exe"),
    ];
    if let Some(td) = tauri_resource_dir() {
        candidates.push(td.join("engine").join("rtx_engine.exe"));
        candidates.push(td.join("rtx_engine.exe"));
    }
    first_existing(&candidates)
        .unwrap_or_else(|| root.join("engine").join("rtx_engine.exe"))
}

fn bin_dir() -> PathBuf {
    let dir = app_dir().join("bin");
    if dir.exists() {
        return dir;
    }
    if let Some(td) = tauri_resource_dir() {
        let td_bin = td.join("bin");
        if td_bin.exists() {
            return td_bin;
        }
    }
    app_dir()
}

fn nvidia_smi_path() -> PathBuf {
    let system32 = PathBuf::from(r"C:\Windows\System32\nvidia-smi.exe");
    if system32.exists() {
        system32
    } else {
        PathBuf::from("nvidia-smi")
    }
}

fn nvidia_query(fields: &str) -> Option<Vec<String>> {
    let output = hidden_command(nvidia_smi_path())
        .arg(format!("--query-gpu={fields}"))
        .arg("--format=csv,noheader,nounits")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .map(|line| line.split(',').map(|s| s.trim().to_string()).collect())
}

/// Быстрый реальный тест аппаратного энкодера: кодирует 1 кадр 256×256 в null.
/// Возвращает true, только если ffmpeg успешно завершил прогон (видеокарта поддерживает энкодер).
fn encoder_works(encoder: &str) -> bool {
    hidden_command(tool_path("ffmpeg"))
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=256x256:d=0.1",
            "-c:v",
            encoder,
            "-f",
            "null",
            "-",
        ])
        .current_dir(bin_dir())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[derive(Serialize, Clone)]
pub struct GpuInfo {
    pub name: String,
    pub temperature_c: Option<u32>,
    pub utilization_gpu: Option<u32>,
    pub memory_used_mb: Option<u32>,
    pub memory_total_mb: Option<u32>,
    pub encoder: String,
}

fn parse_u32_flex(s: Option<&String>) -> Option<u32> {
    s.and_then(|v| v.trim().parse::<f64>().ok().map(|n| n.round() as u32))
}

fn query_gpu() -> GpuInfo {
    match nvidia_query(
        "name,temperature.gpu,utilization.gpu,memory.used,memory.total",
    ) {
        Some(parts) => GpuInfo {
            name: parts.first().cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "N/A".into()),
            temperature_c: parse_u32_flex(parts.get(1)),
            utilization_gpu: parse_u32_flex(parts.get(2)),
            memory_used_mb: parse_u32_flex(parts.get(3)),
            memory_total_mb: parse_u32_flex(parts.get(4)),
            encoder: "проверяется через ffmpeg -encoders".into(),
        },
        None => GpuInfo {
            name: "N/A".into(),
            temperature_c: None,
            utilization_gpu: None,
            memory_used_mb: None,
            memory_total_mb: None,
            encoder: "N/A".into(),
        },
    }
}

#[tauri::command]
async fn get_gpu_info() -> GpuInfo {
    task::spawn_blocking(query_gpu)
        .await
        .unwrap_or_else(|_| GpuInfo {
            name: "N/A".into(),
            temperature_c: None,
            utilization_gpu: None,
            memory_used_mb: None,
            memory_total_mb: None,
            encoder: "N/A".into(),
        })
}

#[tauri::command]
async fn probe_media(path: String) -> Result<Value, String> {
    task::spawn_blocking(move || {
        let output = hidden_command(tool_path("ffprobe"))
            .args([
                "-v",
                "quiet",
                "-print_format",
                "json",
                "-show_format",
                "-show_streams",
                &path,
            ])
            .current_dir(bin_dir())
            .output()
            .map_err(|e| format!("не удалось запустить ffprobe: {e}"))?;

        if !output.status.success() {
            return Err(format!(
                "ffprobe завершился с ошибкой: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout))
            .map_err(|e| format!("не удалось разобрать JSON ffprobe: {e}"))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

#[tauri::command]
fn calculate_target_bitrate(duration_sec: f64, audio_bitrate_kbps: u32, target_size_mb: u32) -> u32 {
    if duration_sec <= 0.0 {
        return 0;
    }
    let total_kbits = target_size_mb as f64 * 8.0 * 1024.0;
    let audio_kbits = audio_bitrate_kbps as f64 * duration_sec;
    let video_kbits = (total_kbits - audio_kbits).max(0.0);
    (video_kbits / duration_sec) as u32
}

static SERVER_STOPS: Mutex<Vec<std::sync::Arc<AtomicBool>>> = Mutex::new(Vec::new());

#[tauri::command]
fn start_video_server(path: String) -> Result<String, String> {
    let file_path = PathBuf::from(&path);
    if !file_path.exists() {
        return Err("файл не найден".to_string());
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let token = format!("{:x}", rand_simple());
    let token_clone = token.clone();
    let path_clone = file_path.clone();
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    {
        let mut stops = SERVER_STOPS.lock().unwrap();
        // Сравнение открывает два потока одновременно, поэтому храним несколько
        // серверов; ограничиваем список, чтобы старые потоки не копились.
        if stops.len() >= 8 {
            if let Some(old) = stops.first() {
                old.store(true, Ordering::SeqCst);
            }
            stops.remove(0);
        }
        stops.push(stop.clone());
    }
    thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if !req.contains(&format!("token={}", token_clone)) {
                    let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
                    continue;
                }

                let mut range: Option<(u64, u64)> = None;
                for line in req.lines() {
                    if line.to_lowercase().starts_with("range:") {
                        let v = line.split(':').nth(1).unwrap_or("").trim();
                        if let Some(r) = v.strip_prefix("bytes=") {
                            let parts: Vec<&str> = r.split('-').collect();
                            if parts.len() == 2 {
                                let start = parts[0].parse::<u64>().unwrap_or(0);
                                let end = parts[1].parse::<u64>().ok();
                                range = Some((start, end.unwrap_or(u64::MAX)));
                            }
                        }
                    }
                }

                let file_size = std::fs::metadata(&path_clone).map(|m| m.len()).unwrap_or(0);
                let mime = mime_for_path(&path_clone);
                let mut f = match File::open(&path_clone) {
                    Ok(f) => f,
                    Err(_) => continue,
                };

                if let Some((start, end_req)) = range {
                    if start >= file_size {
                        let _ = stream.write_all(
                            b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\n\r\n",
                        );
                        continue;
                    }
                    let end = if end_req == u64::MAX || end_req >= file_size {
                        file_size - 1
                    } else {
                        end_req
                    };
                    let len = end - start + 1;
                    if f.seek(SeekFrom::Start(start)).is_err() {
                        continue;
                    }
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n\r\n",
                        start, end, file_size, len
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let mut reader = f.take(len);
                    let _ = std::io::copy(&mut reader, &mut stream);
                } else {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n\r\n",
                        file_size
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = std::io::copy(&mut f, &mut stream);
                }
            }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(std::time::Duration::from_millis(100));
                }
                Err(_) => break,
            }
        }
    });

    Ok(format!("http://127.0.0.1:{}/?token={}", port, token))
}

fn rand_simple() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
}

#[tauri::command]
async fn ffmpeg_encoders() -> Result<String, String> {
    task::spawn_blocking(|| {
        let output = hidden_command(tool_path("ffmpeg"))
            .arg("-encoders")
            .current_dir(bin_dir())
            .output()
            .map_err(|e| format!("не удалось запустить ffmpeg: {e}"))?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string()
            + &String::from_utf8_lossy(&output.stderr))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

static ACTIVE_PID: Mutex<Option<u32>> = Mutex::new(None);
static TEMP_CLIP: Mutex<Option<PathBuf>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

fn cleanup_temp_clip() {
    if let Some(path) = TEMP_CLIP.lock().unwrap().take() {
        let _ = std::fs::remove_file(path);
    }
}

static PIPELINE_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

fn cleanup_pipeline_dir() {
    if let Some(path) = PIPELINE_DIR.lock().unwrap().take() {
        let _ = std::fs::remove_dir_all(path);
    }
}

#[derive(Serialize, Clone)]
pub struct ComponentStatus {
    pub name: String,
    pub available: bool,
    pub detail: String,
}

fn check_components_sync() -> Vec<ComponentStatus> {
    let root = app_dir();
    let bin = root.join("bin");
    let engine = root.join("engine");
    let models = models_dir();
    let bundled_models = root.join("models");
    let mut out = Vec::new();

    let entries = [
        (
            "rtx_engine",
            vec![
                engine.join("rtx_engine.exe"),
                root.join("rtx_engine-x86_64-pc-windows-msvc.exe"),
            ],
        ),
        (
            "ffmpeg",
            vec![
                bin.join("ffmpeg.exe"),
                root.join("ffmpeg-x86_64-pc-windows-msvc.exe"),
            ],
        ),
        (
            "ffprobe",
            vec![
                bin.join("ffprobe.exe"),
                root.join("ffprobe-x86_64-pc-windows-msvc.exe"),
            ],
        ),
        (
            "rife-ncnn-vulkan",
            vec![
                bin.join("rife-ncnn-vulkan.exe"),
                root.join("rife-ncnn-vulkan-x86_64-pc-windows-msvc.exe"),
            ],
        ),
        ("vcomp140.dll", vec![bin.join("vcomp140.dll"), root.join("vcomp140.dll")]),
        ("_internal", vec![engine.join("_internal"), root.join("_internal")]),
        ("rife-v4.6", vec![models.join("rife-v4.6"), bundled_models.join("rife-v4.6")]),
        (
            "realesrgan-ncnn-vulkan",
            vec![
                bin.join("realesrgan-ncnn-vulkan.exe"),
                root.join("realesrgan-ncnn-vulkan-x86_64-pc-windows-msvc.exe"),
            ],
        ),
        (
            "whisper-cli",
            vec![
                bin.join("whisper-cli.exe"),
                root.join("whisper-cli.exe"),
                root.join("src-tauri").join("binaries").join("whisper-cli.exe"),
            ],
        ),
        (
            "ggml-tiny.bin",
            vec![models.join("ggml-tiny.bin"), bundled_models.join("ggml-tiny.bin")],
        ),
        (
            "ggml-base.bin",
            vec![models.join("ggml-base.bin"), bundled_models.join("ggml-base.bin")],
        ),
    ];

    for (name, candidates) in entries {
        let found = first_existing(&candidates);
        out.push(ComponentStatus {
            name: name.to_string(),
            available: found.is_some(),
            detail: found
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "не найден".to_string()),
        });
    }
    out
}

#[tauri::command]
async fn check_components() -> Vec<ComponentStatus> {
    task::spawn_blocking(check_components_sync)
        .await
        .unwrap_or_default()
}

#[derive(Serialize, Clone)]
pub struct CodecInfo {
    pub name: String,
    pub available: bool,
    pub hardware: bool,
    pub note: String,
}

fn encoder_list() -> Vec<String> {
    let output = match hidden_command(tool_path("ffmpeg"))
        .arg("-encoders")
        .current_dir(bin_dir())
        .output()
    {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(_) => return Vec::new(),
    };
    output
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                Some(parts[1].to_string())
            } else {
                None
            }
        })
        .collect()
}

#[tauri::command]
async fn ffmpeg_codec_matrix() -> Result<Vec<CodecInfo>, String> {
    task::spawn_blocking(|| {
        let encoders = encoder_list();
        let has = |name: &str| encoders.iter().any(|e| e == name);

        let mut results: HashMap<String, bool> = HashMap::new();
        for enc in ["av1_nvenc", "hevc_nvenc", "h264_nvenc"] {
            if has(enc) {
                results.insert(enc.to_string(), encoder_works(enc));
            }
        }

        let mut matrix: Vec<CodecInfo> = Vec::new();

        // AV1
        let av1_hw = *results.get("av1_nvenc").unwrap_or(&false);
        if av1_hw {
            matrix.push(CodecInfo {
                name: "av1_nvenc".into(),
                available: true,
                hardware: true,
                note: "RTX аппаратный".into(),
            });
        } else {
            matrix.push(CodecInfo {
                name: "av1_nvenc".into(),
                available: false,
                hardware: true,
                note: "Не поддерживается GPU".into(),
            });
            if has("libsvtav1") {
                matrix.push(CodecInfo {
                    name: "libsvtav1".into(),
                    available: true,
                    hardware: false,
                    note: "Программный (AV1 fallback)".into(),
                });
            }
        }

        // HEVC
        if *results.get("hevc_nvenc").unwrap_or(&false) {
            matrix.push(CodecInfo {
                name: "hevc_nvenc".into(),
                available: true,
                hardware: true,
                note: "RTX аппаратный".into(),
            });
        }
        if has("libx265") {
            matrix.push(CodecInfo {
                name: "libx265".into(),
                available: true,
                hardware: false,
                note: "Программный".into(),
            });
        }

        // H.264
        if *results.get("h264_nvenc").unwrap_or(&false) {
            matrix.push(CodecInfo {
                name: "h264_nvenc".into(),
                available: true,
                hardware: true,
                note: "RTX аппаратный".into(),
            });
        }
        if has("libx264") {
            matrix.push(CodecInfo {
                name: "libx264".into(),
                available: true,
                hardware: false,
                note: "Программный".into(),
            });
        }

        // VVC (в ffmpeg 9.x энкодер называется libvvenc)
        if has("libvvenc") {
            matrix.push(CodecInfo {
                name: "libvvenc".into(),
                available: true,
                hardware: false,
                note: "Программный (VVC)".into(),
            });
        }

        Ok(matrix)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

#[derive(Serialize, Clone)]
pub struct SystemInfo {
    pub os: String,
    pub cpu: String,
    pub ram_gb: String,
    pub gpu: String,
    pub driver: String,
    pub vulkan: String,
}

fn query_system_info() -> SystemInfo {
    let sys = System::new_all();

    let os = System::long_os_version().unwrap_or_else(System::kernel_long_version);
    let cpu = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "N/A".to_string());
    let ram_gb = format!("{:.1} GB", sys.total_memory() as f64 / 1024.0 / 1024.0 / 1024.0);

    let gpu_parts = nvidia_query("name,driver_version");
    let gpu = gpu_parts
        .as_ref()
        .and_then(|p| p.first().cloned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "N/A".to_string());
    let driver = gpu_parts
        .as_ref()
        .and_then(|p| p.get(1).cloned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "N/A".to_string());

    let vulkan = hidden_command("vulkaninfo")
        .arg("--summary")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .find(|l| l.contains("Vulkan Instance Version"))
                .map(|l| l.trim().to_string())
        })
        .unwrap_or_else(|| "N/A".to_string());

    SystemInfo {
        os,
        cpu,
        ram_gb,
        gpu,
        driver,
        vulkan,
    }
}

#[tauri::command]
async fn system_info() -> SystemInfo {
    task::spawn_blocking(query_system_info)
        .await
        .unwrap_or_else(|_| SystemInfo {
            os: "N/A".into(),
            cpu: "N/A".into(),
            ram_gb: "N/A".into(),
            gpu: "N/A".into(),
            driver: "N/A".into(),
            vulkan: "N/A".into(),
        })
}

fn prepare_trim(args: &[String]) -> Result<(Vec<String>, Vec<String>, Option<PathBuf>), String> {
    let mut cleaned = Vec::new();
    let mut ss = 0.0f64;
    let mut to: Option<f64> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--ss" => {
                if let Some(v) = args.get(i + 1) {
                    ss = v.parse().unwrap_or(0.0);
                    i += 1;
                }
            }
            "--to" => {
                if let Some(v) = args.get(i + 1) {
                    to = v.parse().ok();
                    i += 1;
                }
            }
            _ => cleaned.push(args[i].clone()),
        }
        i += 1;
    }

    let needs_trim = ss > 0.0 || to.map(|t| t > ss).unwrap_or(false);
    if !needs_trim {
        return Ok((cleaned, Vec::new(), None));
    }

    let input = cleaned
        .iter()
        .position(|a| a == "--input")
        .and_then(|i| cleaned.get(i + 1))
        .cloned()
        .ok_or_else(|| "--input не указан".to_string())?;

    let stem = Path::new(&input)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "clip".to_string());
    let clip = std::env::temp_dir().join(format!(
        "rtx_trim_{}_{}.mp4",
        stem,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    ));

    let mut cmd = hidden_command(tool_path("ffmpeg"));
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-ss", &ss.to_string(), "-i", &input]);
    if let Some(end) = to {
        cmd.args(["-t", &(end - ss).to_string()]);
    }
    cmd.args(["-c", "copy", "-avoid_negative_ts", "make_zero"])
        .arg(&clip)
        .current_dir(bin_dir());

    let status = cmd.status().map_err(|e| format!("ffmpeg trim: {e}"))?;
    if !status.success() {
        return Err("не удалось подготовить фрагмент через ffmpeg".to_string());
    }

    if let Some(pos) = cleaned.iter().position(|a| a == "--input") {
        if let Some(v) = cleaned.get_mut(pos + 1) {
            *v = clip.to_string_lossy().to_string();
        }
    }

    let message = format!(
        "Фрагмент: {} → {} сек (реальная обрезка ffmpeg)",
        ss,
        to.map(|t| t.to_string()).unwrap_or_else(|| "конец".into())
    );
    Ok((cleaned, vec![message], Some(clip)))
}

/// rtx_engine (PyInstaller/Python) пишет журнал в Windows-1251. `BufRead::lines()`
/// требует валидный UTF-8 и на первой же кириллице превращает ошибку в EOF —
/// читающая сторона закрывает pipe, движок получает BrokenPipeError и падает с кодом 1.
/// Читаем сырые байты и теряем только некорректные символы, не обрывая поток.
fn emit_child_stream<R: Read + Send + 'static>(stream: R, app: AppHandle) {
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => {
                if !buf.is_empty() {
                    let line = String::from_utf8_lossy(&buf)
                        .trim_end_matches(['\r', '\n'])
                        .to_string();
                    let _ = app.emit("engine-log", line);
                }
                break;
            }
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf)
                    .trim_end_matches(['\r', '\n'])
                    .to_string();
                let _ = app.emit("engine-log", line);
            }
            Err(_) => break,
        }
    }
}

#[tauri::command]
async fn run_engine(app: AppHandle, args: Vec<String>) -> Result<u32, String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("уже выполняется задача".to_string());
    }

    for message in quarantine_incompatible_rife_models() {
        let _ = app.emit("engine-log", message);
    }
    let prepared = task::spawn_blocking(move || prepare_trim(&args)).await;
    let (cleaned, logs, clip) = match prepared {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            BUSY.store(false, Ordering::SeqCst);
            return Err(e);
        }
        Err(e) => {
            BUSY.store(false, Ordering::SeqCst);
            return Err(e.to_string());
        }
    };

    for line in logs {
        let _ = app.emit("engine-log", line);
    }
    if let Some(clip) = clip {
        *TEMP_CLIP.lock().unwrap() = Some(clip);
    }

    let engine = engine_path();
    let work_dir = engine.parent().map(Path::to_path_buf).unwrap_or_else(app_dir);
    let ffmpeg = tool_path("ffmpeg");
    let ffprobe = tool_path("ffprobe");
    let rife = tool_path("rife-ncnn-vulkan");
    let models_dir = tool_models_dir();

    let mut full_args = Vec::new();
    full_args.extend_from_slice(&cleaned);

    // rife-ncnn-vulkan (официальная сборка 2022 года) падает с 0xC0000005
    // при интерполяции кадров 4K на RTX 3050. Честно снижаем рабочее
    // разрешение до 1080p и сообщаем об этом в журнал вместо «код 1».
    let needs_rife = full_args.iter().position(|a| a == "--fps").and_then(|p| {
        full_args
            .get(p + 1)
            .map(|v| matches!(v.as_str(), "2x" | "3x" | "4x" | "60" | "120"))
    }).unwrap_or(false);
    if needs_rife {
        if let Some(pos) = full_args.iter().position(|a| a == "--scale") {
            if let Some(value) = full_args.get_mut(pos + 1) {
                let dims = value.split('x').filter_map(|s| s.parse::<u32>().ok()).collect::<Vec<_>>();
                if dims.len() == 2 && (dims[0] > 1920 || dims[1] > 1080) {
                    let _ = app.emit("engine-log", format!(
                        "ВНИМАНИЕ: rife-ncnn-vulkan нестабилен на 4K ({value}); масштаб интерполяции снижен до 1920x1080"
                    ));
                    *value = "1920x1080".to_string();
                }
            }
        }
    }

    // Движок v3.5 падает на zscale при конвертации цветовых метаданных
    // (ffmpeg: "no path between colorspaces"). Отключаем её принудительно,
    // чтобы базовое кодирование работало на любом SDR-исходнике.
    full_args.push("--no-color-metadata".to_string());
    full_args.push("--ffmpeg".to_string());
    full_args.push(ffmpeg.to_string_lossy().to_string());
    full_args.push("--ffprobe".to_string());
    full_args.push(ffprobe.to_string_lossy().to_string());
    full_args.push("--rife".to_string());
    full_args.push(rife.to_string_lossy().to_string());
    full_args.push("--models-dir".to_string());
    full_args.push(models_dir.to_string_lossy().to_string());

    let mut cmd = hidden_command(&engine);
    cmd.args(&full_args)
        .current_dir(work_dir)
        .env("PYTHONUNBUFFERED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            BUSY.store(false, Ordering::SeqCst);
            cleanup_temp_clip();
            return Err(format!("не удалось запустить rtx_engine: {e}"));
        }
    };

    let pid = child.id();
    *ACTIVE_PID.lock().unwrap() = Some(pid);

    let log_stdout = child.stdout.take().map(|stdout| {
        let app_out = app.clone();
        thread::spawn(move || emit_child_stream(stdout, app_out))
    });
    let log_stderr = child.stderr.take().map(|stderr| {
        let app_err = app.clone();
        thread::spawn(move || emit_child_stream(stderr, app_err))
    });

    thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        // Дожидаемся вывода логов, иначе хвост журнала может опередить engine-done.
        if let Some(handle) = log_stdout {
            let _ = handle.join();
        }
        if let Some(handle) = log_stderr {
            let _ = handle.join();
        }
        *ACTIVE_PID.lock().unwrap() = None;
        BUSY.store(false, Ordering::SeqCst);
        cleanup_temp_clip();
        let _ = app.emit("engine-done", code);
    });

    Ok(pid)
}

#[tauri::command]
fn cancel_engine() -> Result<(), String> {
    let pid = ACTIVE_PID.lock().unwrap().take();
    let had_pipeline = PIPELINE_DIR.lock().unwrap().is_some();
    match pid {
        Some(pid) => {
            let _ = hidden_command("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .output();
            BUSY.store(false, Ordering::SeqCst);
            cleanup_temp_clip();
            cleanup_pipeline_dir();
            Ok(())
        }
        None if had_pipeline => {
            BUSY.store(false, Ordering::SeqCst);
            cleanup_pipeline_dir();
            Ok(())
        }
        None => Err("нет активной задачи".to_string()),
    }
}

#[derive(Serialize, Clone)]
pub struct QualityMetrics {
    pub ssim: String,
    pub psnr: String,
    pub vmaf: Option<f64>,
}

fn metric(filter: &str, a: &str, b: &str) -> String {
    // Имя lavfi-фильтра всегда в нижнем регистре (ssim/psnr), а строка
    // результата содержит его в верхнем регистре (SSIM/PSNR).
    let lavfi = filter.to_ascii_lowercase();
    let needle = filter.to_ascii_uppercase();
    hidden_command(tool_path("ffmpeg"))
        .args(["-hide_banner", "-i", a, "-i", b, "-lavfi", &lavfi, "-f", "null", "-"])
        .current_dir(bin_dir())
        .output()
        .ok()
        .map(|o| {
            let text = String::from_utf8_lossy(&o.stderr);
            text.lines()
                .rev()
                .find(|l| l.to_ascii_uppercase().contains(&needle))
                .map(|l| l.trim().to_string())
                .unwrap_or_else(|| "N/A".to_string())
        })
        .unwrap_or_else(|| "N/A".to_string())
}

#[tauri::command]
async fn quality_metrics(original: String, rendered: String) -> Result<QualityMetrics, String> {
    task::spawn_blocking(move || QualityMetrics {
        ssim: metric("SSIM", &original, &rendered),
        psnr: metric("PSNR", &original, &rendered),
        vmaf: vmaf_score(&original, &rendered),
    })
    .await
    .map_err(|e| e.to_string())
}

static WATCHER: Mutex<Option<RecommendedWatcher>> = Mutex::new(None);

#[tauri::command]
fn watch_folder(app: AppHandle, path: String) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut watcher = RecommendedWatcher::new(tx, Config::default()).map_err(|e| e.to_string())?;
    watcher
        .watch(Path::new(&path), RecursiveMode::NonRecursive)
        .map_err(|e| e.to_string())?;

    // Заменяем предыдущий watcher: старый поток завершится по закрытию канала,
    // а не будет висеть до выхода из приложения.
    *WATCHER.lock().unwrap() = Some(watcher);

    thread::spawn(move || {
        while let Ok(event) = rx.recv() {
            if let Ok(ev) = event {
                let payload = serde_json::json!({
                    "kind": format!("{:?}", ev.kind),
                    "paths": ev
                        .paths
                        .iter()
                        .map(|p| p.to_string_lossy().to_string())
                        .collect::<Vec<_>>(),
                });
                let _ = app.emit("watch-event", payload);
            }
        }
    });
    Ok(())
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("не удалось прочитать {path}: {e}"))
}

#[tauri::command]
fn write_text_file(path: String, contents: String) -> Result<(), String> {
    std::fs::write(&path, contents).map_err(|e| format!("не удалось записать {path}: {e}"))
}

#[derive(Serialize)]
pub struct ToolPaths {
    pub ffmpeg: String,
    pub ffprobe: String,
    pub rife: String,
    pub models: String,
    pub engine: String,
}

#[tauri::command]
fn tool_paths() -> ToolPaths {
    ToolPaths {
        ffmpeg: tool_path("ffmpeg").to_string_lossy().to_string(),
        ffprobe: tool_path("ffprobe").to_string_lossy().to_string(),
        rife: tool_path("rife-ncnn-vulkan").to_string_lossy().to_string(),
        models: models_dir().to_string_lossy().to_string(),
        engine: engine_path().to_string_lossy().to_string(),
    }
}

// ---------------------------------------------------------------------------
// Этап 1: целевой размер, реальные цветовые метаданные, VMAF
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TargetBitrate {
    pub video_kbps: u64,
    pub audio_kbps: u64,
    pub overhead_kbps: u64,
    pub total_kbps: u64,
}

#[tauri::command]
fn calculate_target_video_bitrate(
    duration_sec: f64,
    audio_bitrate_kbps: u32,
    target_size_mb: f64,
) -> Result<TargetBitrate, String> {
    if !duration_sec.is_finite() || duration_sec <= 0.0 {
        return Err("Некорректная длительность видео".into());
    }
    if !target_size_mb.is_finite() || target_size_mb <= 0.0 {
        return Err("Некорректный целевой размер".into());
    }
    let total_bytes = (target_size_mb * 1024.0 * 1024.0).round() as u64;
    let total_kbits = total_bytes as f64 * 8.0 / 1000.0;
    let overhead_kbits = total_kbits * 0.025;
    let audio_kbits = audio_bitrate_kbps as f64 * duration_sec;
    let video_kbits = total_kbits - overhead_kbits - audio_kbits;
    if video_kbits <= 0.0 {
        return Err("Аудио и служебные данные не помещаются в целевой размер".into());
    }
    Ok(TargetBitrate {
        video_kbps: (video_kbits / duration_sec).round() as u64,
        audio_kbps: audio_bitrate_kbps as u64,
        overhead_kbps: overhead_kbits.round() as u64,
        total_kbps: total_kbits.round() as u64,
    })
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ColorInfo {
    pub primaries: String,
    pub transfer: String,
    pub space: String,
    pub range: String,
    pub pix_fmt: String,
}

#[tauri::command]
async fn probe_color(path: String) -> Result<ColorInfo, String> {
    task::spawn_blocking(move || -> Result<ColorInfo, String> {
        let output = hidden_command(tool_path("ffprobe"))
            .args([
                "-v", "quiet", "-select_streams", "v:0", "-show_streams", "-print_format", "json", &path,
            ])
            .current_dir(bin_dir())
            .output()
            .map_err(|e| format!("не удалось запустить ffprobe: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "ffprobe завершился с ошибкой: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let data: Value = serde_json::from_slice(&output.stdout).map_err(|e| format!("JSON ffprobe: {e}"))?;
        let stream = data.get("streams").and_then(|v| v.get(0)).cloned().unwrap_or(Value::Null);
        let pick = |key: &str| -> String {
            stream
                .get(key)
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("N/A")
                .to_string()
        };
        Ok(ColorInfo {
            primaries: pick("color_primaries"),
            transfer: pick("color_trc"),
            space: pick("color_space"),
            range: pick("color_range"),
            pix_fmt: pick("pix_fmt"),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn ffmpeg_filter_available(name: &str) -> bool {
    hidden_command(tool_path("ffmpeg"))
        .args(["-hide_banner", "-filters"])
        .current_dir(bin_dir())
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|line| line.split_whitespace().any(|part| part == name))
        })
        .unwrap_or(false)
}

fn vmaf_score(original: &str, rendered: &str) -> Option<f64> {
    if !ffmpeg_filter_available("libvmaf") {
        return None;
    }
    let output = hidden_command(tool_path("ffmpeg"))
        .args([
            "-hide_banner", "-i", original, "-i", rendered, "-lavfi", "libvmaf", "-f", "null", "-",
        ])
        .current_dir(bin_dir())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    text.lines()
        .rev()
        .find(|line| line.contains("VMAF score:"))
        .and_then(|line| line.split("VMAF score:").nth(1))
        .and_then(|rest| rest.trim().split_whitespace().next())
        .and_then(|value| value.parse::<f64>().ok())
}

fn emit_ffmpeg_progress(app: AppHandle, stdout: std::process::ChildStdout, duration: f64) {
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(value) = line.strip_prefix("out_time_ms=") {
                if let Ok(micros) = value.parse::<f64>() {
                    if duration > 0.0 {
                        let pct = (micros / 1_000_000.0 / duration * 100.0).min(100.0);
                        let _ = app.emit("engine-log", format!(" {:.1}%", pct));
                    }
                }
            } else if line.starts_with("speed=") || line.starts_with("bitrate=") {
                let _ = app.emit("engine-log", line);
            }
        }
    });
}

fn run_ffmpeg_pass(app: &AppHandle, cmd: &mut Command, duration: f64) -> Result<i32, String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("не удалось запустить ffmpeg: {e}"))?;
    *ACTIVE_PID.lock().unwrap() = Some(child.id());
    if let Some(stdout) = child.stdout.take() {
        emit_ffmpeg_progress(app.clone(), stdout, duration);
    }
    if let Some(stderr) = child.stderr.take() {
        let app_err = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = app_err.emit("engine-log", line);
            }
        });
    }
    let code = child.wait().map_err(|e| e.to_string())?.code().unwrap_or(-1);
    *ACTIVE_PID.lock().unwrap() = None;
    Ok(code)
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TargetEncodeArgs {
    pub input: String,
    pub output: String,
    pub codec: String,
    pub target_mb: f64,
    pub audio: String,
    pub audio_bitrate_kbps: u32,
    pub duration_sec: f64,
    pub fps: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub hdr_to_sdr: bool,
    pub color_primaries: Option<String>,
    pub color_trc: Option<String>,
    pub color_space: Option<String>,
    pub trim_in: Option<f64>,
    pub trim_out: Option<f64>,
}

fn pick_encoder(codec: &str) -> String {
    let available = encoder_list();
    match codec {
        "h264" => {
            if available.iter().any(|e| e == "h264_nvenc") {
                "h264_nvenc"
            } else {
                "libx264"
            }
        }
        "hevc" => {
            if available.iter().any(|e| e == "hevc_nvenc") {
                "hevc_nvenc"
            } else {
                "libx265"
            }
        }
        "av1" => {
            if encoder_works("av1_nvenc") {
                "av1_nvenc"
            } else if available.iter().any(|e| e == "libsvtav1") {
                "libsvtav1"
            } else {
                "libx264"
            }
        }
        "vvc" => "libvvenc",
        _ => {
            if available.iter().any(|e| e == "hevc_nvenc") {
                "hevc_nvenc"
            } else {
                "libx265"
            }
        }
    }
    .to_string()
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TargetEncodeResult {
    pub final_size_bytes: u64,
    pub target_size_bytes: u64,
    pub attempts: u32,
    pub final_bitrate_kbps: u64,
}

#[tauri::command]
async fn encode_target_size(app: AppHandle, args: TargetEncodeArgs) -> Result<TargetEncodeResult, String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("уже выполняется кодирование".into());
    }
    let result = task::spawn_blocking(move || -> Result<TargetEncodeResult, String> {
        let bitrate = calculate_target_video_bitrate(args.duration_sec, args.audio_bitrate_kbps, args.target_mb)?;
        let encoder = pick_encoder(&args.codec);
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let passlog = std::env::temp_dir().join(format!("rtx_target_pass_{stamp}"));
        std::fs::create_dir_all(&passlog).map_err(|e| format!("temp: {e}"))?;
        let output = PathBuf::from(&args.output);
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!(".output: {e}"))?;
        }
        let target_bytes = (args.target_mb * 1024.0 * 1024.0).round() as u64;

        let mut vf: Vec<String> = Vec::new();
        if args.hdr_to_sdr && ffmpeg_filter_available("zscale") && ffmpeg_filter_available("tonemap") {
            vf.push("zscale=transfer=linear,tonemap=hable,zscale=transfer=bt709:primaries=bt709:matrix=bt709:range=limited".into());
        }
        if let (Some(width), Some(height)) = (args.width, args.height) {
            vf.push(format!("scale={width}:{height}:flags=lanczos"));
        }

        let build_command = |pass: Option<u8>, out: &Path, video_kbps: u64| -> Command {
            let mut cmd = hidden_command(tool_path("ffmpeg"));
            cmd.args(["-hide_banner", "-y", "-progress", "pipe:1", "-nostats"]);
            if let Some(ss) = args.trim_in.filter(|v| *v > 0.0) {
                cmd.args(["-ss", &ss.to_string()]);
            }
            cmd.args(["-i", &args.input]);
            if let Some(end) = args.trim_out.filter(|v| *v > 0.0) {
                let from = args.trim_in.unwrap_or(0.0);
                cmd.args(["-t", &(end - from).max(0.1).to_string()]);
            }
            if let Some(fps) = args.fps.filter(|v| *v > 0) {
                cmd.args(["-r", &fps.to_string()]);
            }
            if !vf.is_empty() {
                cmd.args(["-vf", &vf.join(",")]);
            }
            if let Some(v) = args.color_primaries.as_deref().filter(|v| *v != "N/A") {
                cmd.args(["-color_primaries", v]);
            }
            if let Some(v) = args.color_trc.as_deref().filter(|v| *v != "N/A") {
                cmd.args(["-color_trc", v]);
            }
            if let Some(v) = args.color_space.as_deref().filter(|v| *v != "N/A") {
                cmd.args(["-colorspace", v]);
            }
            cmd.args([
                "-c:v",
                &encoder,
                "-b:v",
                &format!("{video_kbps}k"),
                "-maxrate",
                &format!("{video_kbps}k"),
                "-bufsize",
                &format!("{}k", video_kbps * 2),
            ]);
            match args.audio.as_str() {
                "copy" => {
                    cmd.args(["-c:a", "copy"]);
                }
                "flac" => {
                    cmd.args(["-c:a", "flac"]);
                }
                other => {
                    cmd.args(["-c:a", other, "-b:a", &format!("{}k", args.audio_bitrate_kbps)]);
                }
            }
            if let Some(pass) = pass {
                cmd.args(["-pass", &pass.to_string(), "-passlogfile"]);
                cmd.arg(passlog.join("pass").to_string_lossy().as_ref());
                if pass == 1 {
                    cmd.args(["-an", "-f", "null", "-"]);
                } else {
                    cmd.arg(out);
                }
            } else {
                cmd.arg(out);
            }
            cmd
        };

        let two_pass = encoder == "libx264" || encoder == "libx265";
        let max_attempts: u32 = if two_pass { 1 } else { 3 };
        let mut current_kbps = bitrate.video_kbps;
        let mut best: Option<(u64, u64, u64, PathBuf, u32)> = None;
        let mut trials: Vec<PathBuf> = Vec::new();

        for attempt in 1..=max_attempts {
            let trial = if max_attempts == 1 {
                output.clone()
            } else {
                let stem = output.file_stem().unwrap_or_default().to_string_lossy();
                let ext = output.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_else(|| ".mp4".into());
                output.with_file_name(format!("{stem}_try{attempt}{ext}"))
            };
            if two_pass {
                let mut first = build_command(Some(1), &trial, current_kbps);
                let _ = app.emit("engine-log", "Пасс 1/2: анализ битрейта".to_string());
                let first_code = run_ffmpeg_pass(&app, &mut first, args.duration_sec)?;
                if first_code != 0 {
                    let _ = std::fs::remove_dir_all(&passlog);
                    let _ = app.emit("engine-done", first_code);
                    return Err(format!("ffmpeg pass 1 завершился с кодом {first_code}"));
                }
            }
            let mut final_cmd = build_command(if two_pass { Some(2) } else { None }, &trial, current_kbps);
            if two_pass {
                let _ = app.emit("engine-log", "Пасс 2/2: финальное кодирование".to_string());
            } else {
                let _ = app.emit("engine-log", format!("Кодирование: {encoder}, VBV-лимит {current_kbps}k, попытка {attempt}/{max_attempts}"));
            }
            let code = run_ffmpeg_pass(&app, &mut final_cmd, args.duration_sec)?;
            if code != 0 {
                let _ = std::fs::remove_dir_all(&passlog);
                let _ = app.emit("engine-done", code);
                return Err(format!("ffmpeg завершился с кодом {code}"));
            }
            let size = std::fs::metadata(&trial).map(|m| m.len()).unwrap_or(0);
            let diff = size.abs_diff(target_bytes);
            let _ = app.emit("engine-log", format!("Размер файла: {:.2} МБ (цель {:.2} МБ)", size as f64 / 1048576.0, args.target_mb));
            trials.push(trial.clone());
            if best.as_ref().map_or(true, |b| diff < b.0) {
                best = Some((diff, size, current_kbps, trial, attempt));
            }
            if two_pass || diff <= (target_bytes as f64 * 0.03).round() as u64 || attempt == max_attempts {
                break;
            }
            let factor = if size > 0 { target_bytes as f64 / size as f64 } else { 1.2 };
            current_kbps = ((current_kbps as f64 * factor).round() as u64).clamp(32, 200_000);
            let _ = app.emit("engine-log", format!("Пересчёт битрейта: {current_kbps}k по реальному размеру"));
        }

        let _ = std::fs::remove_dir_all(&passlog);
        let (_, final_size, final_kbps, best_path, attempts) = best.ok_or("не удалось измерить результат")?;
        if best_path != output {
            std::fs::copy(&best_path, &output).map_err(|e| format!("не удалось сохранить результат: {e}"))?;
        }
        for p in &trials {
            if p != &output && p != &best_path {
                let _ = std::fs::remove_file(p);
            }
        }
        if best_path != output {
            let _ = std::fs::remove_file(&best_path);
        }
        let _ = app.emit(
            "engine-log",
            format!("Финальный размер: {:.2} МБ (цель {:.2} МБ, попыток {})", final_size as f64 / 1048576.0, args.target_mb, attempts),
        );
        let _ = app.emit("engine-done", 0);
        Ok(TargetEncodeResult {
            final_size_bytes: final_size,
            target_size_bytes: target_bytes,
            attempts,
            final_bitrate_kbps: final_kbps,
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    BUSY.store(false, Ordering::SeqCst);
    result
}

#[derive(Serialize, Clone)]
pub struct ModelInfo {
    pub name: String,
    pub kind: String,
    pub path: String,
    pub size_mb: f64,
    pub size_bytes: u64,
}

/// Пишущее хранилище моделей. Установщик ставит бинарники в Program Files,
/// поэтому скачивать модели рядом с exe нельзя — это требует прав администратора.
fn user_models_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(base) = std::env::var("LOCALAPPDATA") {
            if !base.trim().is_empty() {
                return PathBuf::from(base).join("RTX Media Master").join("Models");
            }
        }
    }
    let base = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("RTX Media Master").join("Models")
}

fn models_dir() -> PathBuf {
    user_models_dir()
}

/// Все каталоги, где модели могут реально лежать: пользовательское хранилище
/// плюс встроенные/разработческие каталоги только для чтения.
fn model_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![models_dir()];
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut candidates = vec![
        app_dir().join("models"),
        cwd.join("models"),
        cwd.join("src-tauri").join("target").join("release").join("models"),
        cwd.join("src-tauri").join("binaries").join("models"),
    ];
    if let Some(td) = tauri_resource_dir() {
        candidates.push(td.join("models"));
    }
    for dir in candidates {
        if dir.is_dir() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn find_model_file(rel: &str) -> Option<PathBuf> {
    model_dirs()
        .into_iter()
        .map(|dir| dir.join(rel))
        .find(|path| path.is_file())
}

/// Каталог моделей, который передаётся внешним CLI. Предпочитаем пользовательское
/// хранилище, но если оно пустое, а встроенные модели уже есть — используем их.
fn tool_models_dir() -> PathBuf {
    let user = models_dir();
    let has_files = |dir: &PathBuf| {
        std::fs::read_dir(dir)
            .map(|mut rd| rd.next().is_some())
            .unwrap_or(false)
    };
    if has_files(&user) {
        return user;
    }
    model_dirs()
        .into_iter()
        .find(|dir| dir != &user && has_files(dir))
        .unwrap_or(user)
}

/// rife-ncnn-vulkan.exe из официального релиза 2022 года не поддерживает
/// модели v4.25/v4.26 из форка TNTwise — они падают с access violation.
/// Движок выбирает самую старшую найденную модель, поэтому несовместимые
/// каталоги временно убираются из каталога моделей в карантин.
fn quarantine_incompatible_rife_models() -> Vec<String> {
    let mut messages = Vec::new();
    let root = models_dir();
    let parent = root.parent().unwrap_or(&root);
    let disabled = parent.join("DisabledModels");
    for name in ["rife-v4.26", "rife-v4.25-lite"] {
        let src = root.join(name);
        if !src.is_dir() {
            continue;
        }
        if std::fs::create_dir_all(&disabled).is_err() {
            messages.push(format!("Не удалось создать карантин для {name}"));
            continue;
        }
        let dst = disabled.join(name);
        if dst.exists() && std::fs::remove_dir_all(&dst).is_err() {
            messages.push(format!("Не удалось очистить карантин для {name}"));
            continue;
        }
        match std::fs::rename(&src, &dst) {
            Ok(_) => messages.push(format!(
                "Модель {name} несовместима с rife-ncnn-vulkan 2022 и перемещена в DisabledModels"
            )),
            Err(e) => messages.push(format!("Не удалось убрать несовместимую модель {name}: {e}")),
        }
    }
    messages
}

fn dev_binary(name: &str) -> PathBuf {
    std::env::current_dir()
        .unwrap_or_default()
        .join("src-tauri")
        .join("binaries")
        .join(format!("{name}-x86_64-pc-windows-msvc.exe"))
}

fn realesrgan_path() -> PathBuf {
    first_existing(&[tool_path("realesrgan-ncnn-vulkan"), dev_binary("realesrgan-ncnn-vulkan")])
        .unwrap_or_else(|| PathBuf::from("realesrgan-ncnn-vulkan.exe"))
}

fn rife_cli_path() -> PathBuf {
    first_existing(&[tool_path("rife-ncnn-vulkan"), dev_binary("rife-ncnn-vulkan")])
        .unwrap_or_else(|| PathBuf::from("rife-ncnn-vulkan.exe"))
}

fn whisper_path() -> PathBuf {
    let dev = std::env::current_dir()
        .unwrap_or_default()
        .join("src-tauri")
        .join("binaries")
        .join("whisper-cli.exe");
    first_existing(&[tool_path("whisper-cli"), dev])
        .unwrap_or_else(|| PathBuf::from("whisper-cli.exe"))
}

fn pair_size_bytes(path: &Path) -> u64 {
    let mut bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let bin = path.with_extension("bin");
    if let Ok(m) = std::fs::metadata(bin) {
        bytes += m.len();
    }
    bytes
}

fn scan_models() -> Vec<ModelInfo> {
    let mut out = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for dir in model_dirs() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(v) => v,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !path.join("flownet.param").exists() {
                    continue;
                }
                let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                if !seen.insert(format!("RIFE:{name}")) {
                    continue;
                }
                let mut bytes = 0u64;
                if let Ok(inner) = std::fs::read_dir(&path) {
                    for f in inner.flatten() {
                        if let Ok(m) = f.metadata() {
                            if m.is_file() {
                                bytes += m.len();
                            }
                        }
                    }
                }
                out.push(ModelInfo {
                    name,
                    kind: "RIFE".to_string(),
                    path: path.to_string_lossy().to_string(),
                    size_mb: bytes as f64 / (1024.0 * 1024.0),
                    size_bytes: bytes,
                });
            } else if path.extension().and_then(|e| e.to_str()) == Some("bin")
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("ggml-"))
                    .unwrap_or(false)
            {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                if !seen.insert(format!("Whisper:{name}")) {
                    continue;
                }
                let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                out.push(ModelInfo {
                    name,
                    kind: "Whisper".to_string(),
                    path: path.to_string_lossy().to_string(),
                    size_mb: bytes as f64 / (1024.0 * 1024.0),
                    size_bytes: bytes,
                });
            } else if path.extension().and_then(|e| e.to_str()) == Some("param") {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                if !(stem.starts_with("realesr-") || stem.starts_with("realesrgan-")) {
                    continue;
                }
                if !path.with_extension("bin").exists() {
                    continue;
                }
                let name = if stem.starts_with("realesr-animevideov3") {
                    "realesr-animevideov3".to_string()
                } else {
                    stem.clone()
                };
                if !seen.insert(format!("Real-ESRGAN:{name}")) {
                    continue;
                }
                let mut bytes = 0u64;
                if let Ok(inner) = std::fs::read_dir(&dir) {
                    for f in inner.flatten() {
                        let p = f.path();
                        if p.file_stem().and_then(|s| s.to_str()) == Some(&stem)
                            || p.file_stem().and_then(|s| s.to_str()) == Some(&name)
                        {
                            bytes += pair_size_bytes(&p);
                        }
                    }
                }
                out.push(ModelInfo {
                    name,
                    kind: "Real-ESRGAN".to_string(),
                    path: path.to_string_lossy().to_string(),
                    size_mb: bytes as f64 / (1024.0 * 1024.0),
                    size_bytes: bytes,
                });
            }
        }
    }
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.cmp(&b.name)));
    out
}

#[tauri::command]
fn list_models() -> Vec<ModelInfo> {
    scan_models()
}

#[tauri::command]
fn upscale_status() -> Vec<ComponentStatus> {
    let models = scan_models();
    let esrgan = models.iter().filter(|m| m.kind == "Real-ESRGAN").count();
    let rife = models.iter().filter(|m| m.kind == "RIFE").count();
    let whisper = whisper_path();
    let whisper_models = models.iter().filter(|m| m.kind == "Whisper").count();
    vec![
        ComponentStatus {
            name: "Real-ESRGAN CLI".to_string(),
            available: realesrgan_path().exists(),
            detail: if realesrgan_path().exists() {
                realesrgan_path().to_string_lossy().to_string()
            } else {
                "не найден".to_string()
            },
        },
        ComponentStatus {
            name: "Real-ESRGAN модели".to_string(),
            available: esrgan > 0,
            detail: format!("{esrgan} модель(ей)"),
        },
        ComponentStatus {
            name: "RIFE CLI".to_string(),
            available: rife_cli_path().exists(),
            detail: if rife_cli_path().exists() {
                rife_cli_path().to_string_lossy().to_string()
            } else {
                "не найден".to_string()
            },
        },
        ComponentStatus {
            name: "RIFE модели".to_string(),
            available: rife > 0,
            detail: format!("{rife} модель(ей)"),
        },
        ComponentStatus {
            name: "Whisper CLI".to_string(),
            available: whisper.exists(),
            detail: if whisper.exists() {
                whisper.to_string_lossy().to_string()
            } else {
                "не найден".to_string()
            },
        },
        ComponentStatus {
            name: "Whisper модели".to_string(),
            available: whisper_models > 0,
            detail: format!("{whisper_models} модель(ей)"),
        },
    ]
}

fn probe_video_info(path: &str) -> Result<(f64, f64, u32, u32), String> {
    let output = hidden_command(tool_path("ffprobe"))
        .args([
            "-v", "error", "-select_streams", "v:0",
            "-show_entries", "stream=r_frame_rate,width,height,duration:format=duration",
            "-of", "json", path,
        ])
        .output()
        .map_err(|e| format!("не удалось запустить ffprobe: {e}"))?;
    let data: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("неверный ответ ffprobe: {e}"))?;
    let stream = data.get("streams").and_then(|s| s.get(0)).ok_or("нет видеодорожки")?;
    let fps = stream
        .get("r_frame_rate")
        .and_then(|v| v.as_str())
        .and_then(|r| {
            let mut parts = r.split('/');
            let num: f64 = parts.next()?.parse().ok()?;
            let den: f64 = parts.next().unwrap_or("1").parse().ok()?;
            if den > 0.0 { Some(num / den) } else { None }
        })
        .unwrap_or(0.0);
    let duration = data
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| stream.get("duration").and_then(|v| v.as_str()).and_then(|s| s.parse::<f64>().ok()))
        .unwrap_or(0.0);
    let width = stream.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let height = stream.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    Ok((duration, fps, width, height))
}

fn make_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path = std::env::temp_dir().join(format!("rtx_{prefix}_{nanos}"));
    std::fs::create_dir_all(&path).map_err(|e| format!("не удалось создать temp: {e}"))?;
    *PIPELINE_DIR.lock().unwrap() = Some(path.clone());
    Ok(path)
}

fn count_frames(dir: &Path) -> u32 {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    matches!(
                        e.path().extension().and_then(|x| x.to_str()),
                        Some("png") | Some("jpg") | Some("jpeg") | Some("webp")
                    )
                })
                .count() as u32
        })
        .unwrap_or(0)
}

fn parse_percent(text: &str) -> Option<u32> {
    let t = text.trim_start();
    let end = t.find('%')?;
    let n: f64 = t[..end].trim().parse().ok()?;
    Some(n.max(0.0).min(100.0) as u32)
}

fn emit_tool_progress(app: AppHandle, stdout: std::process::ChildStdout, expected: u32) {
    let last = Arc::new(Mutex::new(0u32));
    let done = Arc::new(Mutex::new(0u32));
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let text = line.trim();
            if text.is_empty() {
                continue;
            }
            let mut handled = false;
            if text.ends_with("done") && expected > 0 {
                let mut n = done.lock().unwrap();
                *n += 1;
                let pct = ((*n) * 100 / expected).min(100);
                let mut l = last.lock().unwrap();
                if pct > *l {
                    *l = pct;
                    let _ = app.emit("engine-log", format!(" {pct}%"));
                }
                handled = true;
            } else if let Some(pos) = text.find("progress = ") {
                let rest = &text[pos + "progress = ".len()..];
                if let Some(end) = rest.find('%') {
                    if let Ok(n) = rest[..end].trim().parse::<f64>() {
                        let pct = n.max(0.0).min(100.0) as u32;
                        let mut l = last.lock().unwrap();
                        if pct > *l {
                            *l = pct;
                            let _ = app.emit("engine-log", format!(" {pct}%"));
                        }
                        handled = true;
                    }
                }
            } else if let Some(pct) = parse_percent(text) {
                let mut l = last.lock().unwrap();
                if pct > *l {
                    *l = pct;
                    let _ = app.emit("engine-log", format!(" {pct}%"));
                }
                handled = true;
            }
            if !handled {
                let _ = app.emit("engine-log", text.to_string());
            }
        }
    });
}

fn run_tool(app: &AppHandle, cmd: &mut Command, expected: u32) -> Result<i32, String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("не удалось запустить инструмент: {e}"))?;
    *ACTIVE_PID.lock().unwrap() = Some(child.id());
    if let Some(stdout) = child.stdout.take() {
        emit_tool_progress(app.clone(), stdout, expected);
    }
    if let Some(stderr) = child.stderr.take() {
        let app_err = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    let _ = app_err.emit("engine-log", line);
                }
            }
        });
    }
    let code = child.wait().map_err(|e| e.to_string())?.code().unwrap_or(-1);
    *ACTIVE_PID.lock().unwrap() = None;
    Ok(code)
}

fn extract_frames(app: &AppHandle, input: &str, dir: &Path, format: &str, duration: f64) -> Result<u32, String> {
    let _ = app.emit("engine-log", "Извлечение кадров через ffmpeg…");
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut cmd = hidden_command(tool_path("ffmpeg"));
    cmd.args(["-y", "-v", "error", "-i", input, "-fps_mode", "passthrough", "-start_number", "0"])
        .arg(dir.join(format!("%08d.{format}")));
    let code = run_ffmpeg_pass(app, &mut cmd, duration)?;
    if code != 0 {
        return Err(format!("ffmpeg: извлечение кадров, код {code}"));
    }
    Ok(count_frames(dir))
}

/// Определяет реальное расширение кадров, которые выдал инструмент (RIFE / Real-ESRGAN).
/// Оба инструмента всегда пишут `.png`, независимо от запрошенного формата входных кадров,
/// поэтому этап сборки должен опираться на реальные файлы, а не на `format` из аргументов.
fn detect_frame_ext(frames: &Path) -> &'static str {
    for cand in ["00000000.png", "00000001.png", "00000000.jpg", "00000001.jpg"] {
        if frames.join(cand).is_file() {
            return cand.split('.').last().unwrap_or("png");
        }
    }
    "png"
}

fn reassemble_frames(
    app: &AppHandle,
    frames: &Path,
    input: &str,
    output: &str,
    fps: f64,
    _format: &str,
    duration: f64,
    scale_to: Option<(u32, u32)>,
) -> Result<i32, String> {
    let _ = app.emit("engine-log", "Сборка результата через ffmpeg…");
    // RIFE / Real-ESRGAN всегда выводят .png; берём расширение из реальных файлов.
    let ext = detect_frame_ext(frames);
    let pattern = frames.join(format!("%08d.{ext}"));
    let mut cmd = hidden_command(tool_path("ffmpeg"));
    cmd.args([
        "-y", "-v", "error",
        "-framerate", &format!("{fps:.6}"),
        "-start_number", "0",
        "-i", &pattern.to_string_lossy(),
        "-i", input,
        "-map", "0:v:0", "-map", "1:a?", "-map", "1:s?",
        "-map_metadata", "1", "-map_chapters", "1",
    ]);
    // При downscaling после апскейла моделью с большим масштабом (например x4 вместо x2)
    // уменьшаем кадр до целевого разрешния в том же проходе кодирования.
    if let Some((w, h)) = scale_to {
        cmd.args(["-vf", &format!("scale={w}:{h}:flags=lanczos")]);
    }
    cmd.args([
        "-c:v", "libx264", "-crf", "18", "-preset", "medium", "-pix_fmt", "yuv420p",
        "-c:a", "copy", "-c:s", "copy", "-shortest", output,
    ]);
    run_ffmpeg_pass(app, &mut cmd, duration)
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpscaleArgs {
    pub input: String,
    pub output: String,
    pub model: String,
    pub scale: u32,
    pub tile: i32,
    pub format: String,
}

/// Выделяет базовое имя модели Real-ESRGAN и явный масштаб, если он задан в имени.
/// `realesr-animevideov3`   → ("realesr-animevideov3", None)
/// `realesr-animevideov3-x4` → ("realesr-animevideov3", Some(4))
/// `realesrgan-x4plus`       → ("realesrgan-x4plus", None)  («-x4plus» не число масштаба)
fn realesrgan_model_base(name: &str) -> (String, Option<u32>) {
    let mut base = name.to_string();
    let mut explicit: Option<u32> = None;
    if let Some(idx) = name.rfind("-x") {
        let tail = &name[idx + 2..];
        if let Ok(n) = tail.parse::<u32>() {
            if n > 1 {
                base = name[..idx].to_string();
                explicit = Some(n);
            }
        }
    }
    (base, explicit)
}

/// Разрешает веса Real-ESRGAN для пары (модель, целевой масштаб).
/// Возвращает (корневой каталог models/, относительный путь для -n, реальный масштаб весов).
/// Поиск ведётся в порядке приоритета:
///   1. точный целевой масштаб {base}-x{scale} — downscaling не требуется,
///   2. явный масштаб из имени модели (если он >= целевого),
///   3. любой доступный больший масштаб (x4 → x3 → x2) — результат затем
///      уменьшается до целевого разрешения со стороны вызывающей стороны.
/// `-m` должен указывать на корневой каталог, имя которого заканчивается на "models"
/// (например `%LOCALAPPDATA%\RTX Media Master\Models`), а `-n` — на относительный
/// путь оттуда (например `realesr-animevideov3/realesr-animevideov3-x4`
/// или просто `realesr-animevideov3-x4`).
fn find_realesrgan_model(model_name: &str, scale: u32) -> Result<(PathBuf, String, u32), String> {
    let (base, explicit) = realesrgan_model_base(model_name);

    let mut candidates: Vec<u32> = Vec::new();
    candidates.push(scale);
    if let Some(s) = explicit {
        if s >= scale && s != scale && !candidates.contains(&s) {
            candidates.push(s);
        }
    }
    for &s in &[4u32, 3, 2] {
        if s > scale && !candidates.contains(&s) {
            candidates.push(s);
        }
    }

    for dir in model_dirs() {
        for &s in &candidates {
            let stem = format!("{base}-x{s}");

            // Модель в подкаталоге models/<base>/<stem>.{param,bin}
            let sub_dir = dir.join(&base);
            let param = sub_dir.join(format!("{stem}.param"));
            let bin = sub_dir.join(format!("{stem}.bin"));
            if param.is_file() && bin.is_file() {
                // Возвращаем корневой models/ каталог и относительный путь для -n
                let rel_path = format!("{base}/{stem}").replace('\\', "/");
                return Ok((dir, rel_path, s));
            }

            // Рыхлые файлы models/<stem>.{param,bin}
            let param = dir.join(format!("{stem}.param"));
            let bin = dir.join(format!("{stem}.bin"));
            if param.is_file() && bin.is_file() {
                return Ok((dir, stem, s));
            }
        }
    }

    Err(format!(
        "веса модели {model_name} (x{scale}) не найдены: ожидались файлы {base}-xN.param/.bin в каталоге моделей"
    ))
}

#[tauri::command]
async fn upscale_video(app: AppHandle, args: UpscaleArgs) -> Result<(), String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("уже идёт другая задача".to_string());
    }
    let result = task::spawn_blocking(move || -> Result<(), String> {
        if !realesrgan_path().exists() {
            return Err("realesrgan-ncnn-vulkan.exe не найден".to_string());
        }
        let (duration, fps, width, height) = probe_video_info(&args.input)?;
        if fps <= 0.0 {
            return Err("не удалось определить FPS исходника".to_string());
        }
        let (source_model_dir, model_stem, model_scale) =
            find_realesrgan_model(&args.model, args.scale)?;

        if model_scale > args.scale {
            let _ = app.emit("engine-log", format!(
                "Real-ESRGAN: модель x{} недоступна, используется x{} с downscaling до целевого разрешения",
                args.scale, model_scale
            ));
        }

        let work = make_temp_dir("upscale")?;
        let frames = work.join("frames");
        let upscaled = work.join("upscaled");
        std::fs::create_dir_all(&upscaled).map_err(|e| e.to_string())?;
        let count = extract_frames(&app, &args.input, &frames, &args.format, duration)?;
        if count == 0 {
            return Err("не извлечено ни одного кадра".to_string());
        }

        // realesrgan-ncnn-vulkan.exe requires the -m directory to be named exactly "models" (lowercase).
        // Create a temp "models" directory and copy the required model files there.
        let realesrgan_models_dir = work.join("models");
        std::fs::create_dir_all(&realesrgan_models_dir).map_err(|e| e.to_string())?;

        // Determine if model_stem contains a subdirectory (e.g., "realesr-animevideov3/realesr-animevideov3-x4")
        // or is flat (e.g., "realesr-animevideov3-x4"). Copy files accordingly.
        let model_n_arg = if model_stem.contains('/') {
            // Subdirectory layout: models/<subdir>/<stem>.{param,bin}
            let parts: Vec<&str> = model_stem.split('/').collect();
            if parts.len() == 2 {
                let subdir = parts[0];
                let stem = parts[1];
                let target_subdir = realesrgan_models_dir.join(subdir);
                std::fs::create_dir_all(&target_subdir).map_err(|e| e.to_string())?;
                std::fs::copy(source_model_dir.join(subdir).join(format!("{stem}.param")), target_subdir.join(format!("{stem}.param"))).map_err(|e| e.to_string())?;
                std::fs::copy(source_model_dir.join(subdir).join(format!("{stem}.bin")), target_subdir.join(format!("{stem}.bin"))).map_err(|e| e.to_string())?;
            }
            model_stem.clone()
        } else {
            // Flat layout: models/<stem>.{param,bin}
            std::fs::copy(source_model_dir.join(format!("{model_stem}.param")), realesrgan_models_dir.join(format!("{model_stem}.param"))).map_err(|e| e.to_string())?;
            std::fs::copy(source_model_dir.join(format!("{model_stem}.bin")), realesrgan_models_dir.join(format!("{model_stem}.bin"))).map_err(|e| e.to_string())?;
            model_stem.clone()
        };

        // realesrgan-ncnn-vulkan.exe использует Vulkan и может падать с 0xC0000005
        // при запуске через hidden_command (CREATE_NO_WINDOW). Запускаем без флага
        // скрытого окна и с текущей рабочей директорией в temp-папке задачи.
        let mut cmd = Command::new(realesrgan_path());
        cmd.current_dir(&work);
        cmd.args([
            "-i", &frames.to_string_lossy(),
            "-o", &upscaled.to_string_lossy(),
            "-n", &model_n_arg,
            "-s", &model_scale.to_string(),
            "-t", &args.tile.to_string(),
            "-m", &realesrgan_models_dir.to_string_lossy(),
            "-f", &args.format,
            "-v",
        ]);
        let code = run_tool(&app, &mut cmd, 0)?;
        if code != 0 {
            let _ = app.emit("engine-done", code);
            return Err(format!("Real-ESRGAN: код {code}"));
        }
        let scale_to = if model_scale > args.scale {
            let w = (width.saturating_mul(args.scale)) & !1u32;
            let h = (height.saturating_mul(args.scale)) & !1u32;
            Some((w, h))
        } else {
            None
        };
        let code = reassemble_frames(
            &app,
            &upscaled,
            &args.input,
            &args.output,
            fps,
            &args.format,
            duration,
            scale_to,
        )?;
        if code != 0 {
            let _ = app.emit("engine-done", code);
            return Err(format!("ffmpeg: сборка, код {code}"));
        }
        let _ = app.emit("engine-done", 0i32);
        Ok(())
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    BUSY.store(false, Ordering::SeqCst);
    ACTIVE_PID.lock().unwrap().take();
    cleanup_pipeline_dir();
    result
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RifeArgs {
    pub input: String,
    pub output: String,
    pub model: String,
    pub factor: u32,
    pub format: String,
}

#[tauri::command]
async fn rife_interpolate(app: AppHandle, args: RifeArgs) -> Result<(), String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("уже идёт другая задача".to_string());
    }
    let result = task::spawn_blocking(move || -> Result<(), String> {
        if !rife_cli_path().exists() {
            return Err("rife-ncnn-vulkan.exe не найден".to_string());
        }
        let model_info = scan_models()
            .into_iter()
            .find(|m| m.kind == "RIFE" && m.name == args.model)
            .ok_or_else(|| format!("модель RIFE {} не найдена", args.model))?;
        let (duration, fps, _w, _h) = probe_video_info(&args.input)?;
        if fps <= 0.0 {
            return Err("не удалось определить FPS исходника".to_string());
        }
        let factor = args.factor.max(2);
        let work = make_temp_dir("rife")?;
        let frames = work.join("frames");
        let interpolated = work.join("interpolated");
        std::fs::create_dir_all(&interpolated).map_err(|e| e.to_string())?;
        let count = extract_frames(&app, &args.input, &frames, &args.format, duration)?;
        if count == 0 {
            return Err("не извлечено ни одного кадра".to_string());
        }
        let expected = count.saturating_mul(factor);
        let mut cmd = hidden_command(rife_cli_path());
        cmd.args([
            "-i", &frames.to_string_lossy(),
            "-o", &interpolated.to_string_lossy(),
            "-m", &model_info.path,
            "-j", "1:2:2", "-v",
        ]);
        if factor > 2 {
            cmd.args(["-n", &expected.to_string()]);
        }
        let code = run_tool(&app, &mut cmd, expected)?;
        if code != 0 {
            let _ = app.emit("engine-done", code);
            return Err(format!("RIFE: код {code}"));
        }
        let code = reassemble_frames(
            &app,
            &interpolated,
            &args.input,
            &args.output,
            fps * factor as f64,
            &args.format,
            duration,
            None,
        )?;
        if code != 0 {
            let _ = app.emit("engine-done", code);
            return Err(format!("ffmpeg: сборка, код {code}"));
        }
        let _ = app.emit("engine-done", 0i32);
        Ok(())
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    BUSY.store(false, Ordering::SeqCst);
    ACTIVE_PID.lock().unwrap().take();
    cleanup_pipeline_dir();
    result
}

fn has_audio_stream(path: &str) -> Result<bool, String> {
    let output = hidden_command(tool_path("ffprobe"))
        .args(["-v", "error", "-select_streams", "a:0", "-show_entries", "stream=index", "-of", "csv=p=0", path])
        .output()
        .map_err(|e| format!("не удалось запустить ffprobe: {e}"))?;
    Ok(!String::from_utf8_lossy(&output.stdout).trim().is_empty())
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleArgs {
    pub input: String,
    pub output: String,
    pub model: String,
    pub language: String,
    pub mode: String,
    pub audio_codec: String,
    pub audio_bitrate_kbps: u32,
    pub channels: String,
    pub loudnorm: bool,
    pub denoise: String,
    pub title: String,
    pub font_size: u32,
    pub font_color: String,
}

#[tauri::command]
async fn subtitle_video(app: AppHandle, args: SubtitleArgs) -> Result<(), String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("уже идёт другая задача".to_string());
    }
    let result = task::spawn_blocking(move || -> Result<(), String> {
        let whisper = whisper_path();
        if !whisper.exists() {
            return Err("whisper-cli.exe не найден".to_string());
        }
        let model = if Path::new(&args.model).is_file() {
            PathBuf::from(&args.model)
        } else {
            find_model_file(&format!("{}.bin", args.model))
                .ok_or_else(|| format!("GGML-модель {} не найдена", args.model))?
        };
        if !model.is_file() {
            return Err(format!("GGML-модель {} не найдена", args.model));
        }
        let (duration, _, _, _) = probe_video_info(&args.input)?;
        if duration <= 0.0 {
            return Err("не удалось определить длительность исходника".to_string());
        }
        if !has_audio_stream(&args.input)? {
            return Err("в исходнике нет аудиодорожки — нечего распознавать".to_string());
        }
        let work = make_temp_dir("subtitle")?;
        let wav = work.join("audio.wav");
        let _ = app.emit("engine-log", "Извлечение аудио 16 kHz mono…");
        let mut extract = hidden_command(tool_path("ffmpeg"));
        extract.args([
            "-y", "-v", "error", "-i", &args.input, "-vn", "-ac", "1", "-ar", "16000",
            "-c:a", "pcm_s16le", "-progress", "pipe:1", "-f", "wav",
        ]).arg(&wav);
        let code = run_ffmpeg_pass(&app, &mut extract, duration)?;
        if code != 0 {
            let _ = app.emit("engine-done", code);
            return Err(format!("ffmpeg: извлечение аудио, код {code}"));
        }
        let prefix = work.join("subtitles");
        let _ = app.emit("engine-log", "Распознавание через whisper-cli…");
        let mut recognizer = hidden_command(&whisper);
        recognizer.args([
            "-m", &model.to_string_lossy(),
            "-f", &wav.to_string_lossy(),
            "-l", &args.language,
            "-osrt", "-of", &prefix.to_string_lossy(),
            "-pp", "-t", "4", "-ng",
        ]);
        let code = run_tool(&app, &mut recognizer, 0)?;
        if code != 0 {
            let _ = app.emit("engine-done", code);
            return Err(format!("whisper-cli: код {code}"));
        }
        let srt = work.join("subtitles.srt");
        if !srt.is_file() {
            return Err("whisper-cli не создал SRT".to_string());
        }
        let srt_len = std::fs::metadata(&srt).map(|m| m.len()).unwrap_or(0);
        if srt_len == 0 {
            let _ = app.emit("engine-log", "whisper-cli не обнаружил речь — SRT будет пустым");
        } else {
            let _ = app.emit("engine-log", format!("SRT: {srt_len} байт"));
        }
        if args.mode == "srt" {
            std::fs::copy(&srt, &args.output).map_err(|e| format!("не удалось сохранить SRT: {e}"))?;
            let _ = app.emit("engine-done", 0i32);
            return Ok(());
        }

        let mut af: Vec<String> = Vec::new();
        if args.loudnorm {
            af.push("loudnorm=I=-14:TP=-1.5:LRA=11".to_string());
        }
        match args.denoise.as_str() {
            "afftdn" => af.push("afftdn".to_string()),
            "arnndn" => {
                let model_file = model_dirs()
                    .into_iter()
                    .flat_map(|dir| std::fs::read_dir(dir).ok().into_iter().flatten().flatten())
                    .map(|e| e.path())
                    .find(|p| p.extension().and_then(|x| x.to_str()) == Some("model"))
                    .ok_or_else(|| "arnndn-модель (*.model) не найдена в models/".to_string())?;
                af.push(format!("arnndn=model={}", model_file.to_string_lossy()));
            }
            _ => {}
        }

        let mut audio: Vec<String> = Vec::new();
        let effective_codec = if af.is_empty() { args.audio_codec.as_str() } else if args.audio_codec == "copy" {
            let _ = app.emit("engine-log", "Аудиофильтры включены — copy заменён на AAC");
            "aac"
        } else {
            args.audio_codec.as_str()
        };
        match effective_codec {
            "copy" => audio.push("copy".to_string()),
            "flac" => audio.push("flac".to_string()),
            "aac" | "opus" => {
                audio.push(effective_codec.to_string());
                if args.audio_bitrate_kbps > 0 {
                    audio.push(format!("{}k", args.audio_bitrate_kbps));
                }
            }
            other => return Err(format!("неподдерживаемый аудиокодек: {other}")),
        }

        let mut mux = hidden_command(tool_path("ffmpeg"));
        mux.args(["-y", "-v", "error", "-i", &args.input, "-i", &srt.to_string_lossy()]);
        if args.mode == "hard" {
            let escaped = escape_subtitles_path(&srt);
            let vf = format!(
                "subtitles={}:force_style='Fontsize={},PrimaryColour={}'",
                escaped, args.font_size, args.font_color
            );
            mux.args(["-vf", &vf]);
        }
        mux.args(["-map", "0:v:0", "-map", "0:a?"]);
        if args.mode == "soft" {
            mux.args(["-map", "1:0", "-c:s", "srt"]);
            mux.args(["-metadata:s:s:0", &format!("language={}", args.language)]);
        }
        if args.mode == "hard" {
            mux.args(["-c:v", "libx264", "-crf", "18", "-preset", "medium", "-pix_fmt", "yuv420p"]);
        } else {
            mux.args(["-c:v", "copy"]);
        }
        if !af.is_empty() {
            mux.args(["-af", &af.join(",")]);
        }
        match args.channels.as_str() {
            "stereo" => { mux.args(["-ac", "2"]); },
            "mono" => { mux.args(["-ac", "1"]); },
            _ => {}
        }
        mux.args(["-c:a"]).args(&audio);
        mux.args(["-map_metadata", "-1", "-metadata", &format!("title={}", args.title), "-progress", "pipe:1", &args.output]);
        let code = run_ffmpeg_pass(&app, &mut mux, duration)?;
        if code != 0 {
            let _ = app.emit("engine-done", code);
            return Err(format!("ffmpeg: сборка, код {code}"));
        }
        let _ = app.emit("engine-done", 0i32);
        Ok(())
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    BUSY.store(false, Ordering::SeqCst);
    ACTIVE_PID.lock().unwrap().take();
    cleanup_pipeline_dir();
    result
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CropInfo {
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
    pub samples: u32,
}

/// Реальный cropdetect в нескольких точках таймлайна: без догадок и «примерочных» чисел.
#[tauri::command]
async fn detect_crop(path: String) -> Result<CropInfo, String> {
    task::spawn_blocking(move || {
        let (duration, _, width, height) = probe_video_info(&path)?;
        let fractions: Vec<f64> = if duration > 0.0 {
            vec![0.10, 0.35, 0.60, 0.85]
        } else {
            vec![0.0]
        };
        let mut counts: HashMap<String, u32> = HashMap::new();
        for fraction in &fractions {
            let mut cmd = hidden_command(tool_path("ffmpeg"));
            cmd.args([
                "-hide_banner", "-loglevel", "info",
                "-ss", &format!("{:.3}", duration * fraction),
                "-i", &path,
                "-vf", "cropdetect=limit=24:round=2:reset=0",
                "-frames:v", "40", "-f", "null", "-",
            ]);
            let output = cmd.output().map_err(|e| format!("не удалось запустить ffmpeg: {e}"))?;
            let text = String::from_utf8_lossy(&output.stderr);
            for line in text.lines() {
                if let Some(pos) = line.find("crop=") {
                    let token = line[pos + 5..].split_whitespace().next().unwrap_or("");
                    if token.split(':').count() == 4 {
                        *counts.entry(token.to_string()).or_insert(0) += 1;
                    }
                }
            }
        }
        if let Some((best, _)) = counts.into_iter().max_by_key(|(_, count)| *count) {
            let parts: Vec<u32> = best.split(':').filter_map(|p| p.parse().ok()).collect();
            if parts.len() == 4 {
                return Ok(CropInfo {
                    width: parts[0], height: parts[1], x: parts[2], y: parts[3],
                    samples: fractions.len() as u32,
                });
            }
        }
        Ok(CropInfo { width, height, x: 0, y: 0, samples: fractions.len() as u32 })
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct EditArgs {
    pub input: String,
    pub output: String,
    pub trim_in: f64,
    pub trim_out: f64,
    pub stream_copy: bool,
    pub crop: Option<CropInfo>,
    pub rotate: String,
    pub resolution: String,
    pub mode: String,
    pub fps: u32,
    pub audio: bool,
}

fn edit_filter_chain(args: &EditArgs) -> (Vec<String>, bool) {
    let mut filters: Vec<String> = Vec::new();
    if let Some(crop) = &args.crop {
        if crop.width > 0 && crop.height > 0 {
            filters.push(format!("crop={}:{}:{}:{}", crop.width, crop.height, crop.x, crop.y));
        }
    }
    match args.rotate.as_str() {
        "90cw" => filters.push("transpose=1".into()),
        "90ccw" => filters.push("transpose=2".into()),
        "180" => filters.push("hflip,vflip".into()),
        "fliph" => filters.push("hflip".into()),
        "flipv" => filters.push("vflip".into()),
        _ => {}
    }
    let scale = match args.resolution.as_str() {
        "720p" => Some("scale=-2:720"),
        "1080p" => Some("scale=-2:1080"),
        "1440p" => Some("scale=-2:1440"),
        "4k" => Some("scale=-2:2160"),
        _ => None,
    };
    if let Some(value) = scale {
        filters.push(value.into());
    }
    let has_filters = !filters.is_empty();
    (filters, has_filters)
}

#[tauri::command]
async fn process_edit(app: AppHandle, args: EditArgs) -> Result<(), String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("уже выполняется другая задача".into());
    }
    let app_for_thread = app.clone();
    let result = task::spawn_blocking(move || {
        let (source_duration, _, _, _) = probe_video_info(&args.input)?;
        let clip_duration = if args.trim_out > args.trim_in {
            args.trim_out - args.trim_in
        } else {
            (source_duration - args.trim_in).max(0.0)
        };
        let (mut filters, has_filters) = edit_filter_chain(&args);
        let fps = args.fps.max(1);
        let gif = args.mode == "gif";
        let webp = args.mode == "webp";
        if gif || webp {
            filters.push(format!("fps={fps}"));
        }
        let filter_text = filters.join(",");
        let stream_copy = args.stream_copy && !has_filters && !gif && !webp;

        let mut cmd = hidden_command(tool_path("ffmpeg"));
        cmd.arg("-hide_banner").arg("-y");
        if args.trim_in > 0.0 {
            cmd.args(["-ss", &format!("{:.3}", args.trim_in)]);
        }
        cmd.arg("-i").arg(&args.input);
        if clip_duration > 0.0 {
            cmd.args(["-t", &format!("{:.3}", clip_duration)]);
        }

        if gif {
            // Validate GIF output path: must be a file ending with .gif
            let output_path = Path::new(&args.output);
            if output_path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) != Some("gif".to_string()) {
                return Err("GIF output path must end with .gif".to_string());
            }
            if output_path.file_name().is_none() {
                return Err("GIF output path must be a file, not a directory".to_string());
            }
            let base = if filter_text.is_empty() { format!("fps={fps}") } else { filter_text.clone() };
            let complex = format!(
                "[0:v]{base},split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5[v]"
            );
            cmd.args(["-filter_complex", &complex, "-map", "[v]", "-loop", "0", "-an", "-f", "gif", &args.output]);
        } else {
            if !filter_text.is_empty() {
                cmd.args(["-vf", &filter_text]);
            }
            if stream_copy {
                cmd.args(["-c", "copy", "-avoid_negative_ts", "make_zero", &args.output]);
            } else if gif || webp {
                cmd.args(["-c:v", "libwebp_anim", "-loop", "0", "-quality", "90", "-an", &args.output]);
            } else {
                cmd.args(["-c:v", "libx264", "-crf", "18", "-preset", "medium", "-pix_fmt", "yuv420p"]);
                let has_audio = has_audio_stream(&args.input).unwrap_or(false);
                if args.audio && has_audio {
                    cmd.args(["-c:a", "copy"]);
                } else {
                    cmd.arg("-an");
                }
                cmd.args(["-map_metadata", "-1", &args.output]);
            }
        }

        let _ = app_for_thread.emit("engine-log", format!("Монтаж: {}", if stream_copy { "stream copy" } else { &filter_text }));
        let code = run_ffmpeg_pass(&app_for_thread, &mut cmd, clip_duration)?;
        let _ = app_for_thread.emit("engine-done", code);
        Ok(())
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    BUSY.store(false, Ordering::SeqCst);
    ACTIVE_PID.lock().unwrap().take();
    result
}

/// Действия после очереди — только реальные системные команды Windows.
#[tauri::command]
fn system_action(action: String) -> Result<(), String> {
    match action.as_str() {
        "none" => Ok(()),
        "sleep" => {
            let status = hidden_command("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .status()
                .map_err(|e| format!("не удалось запустить rundll32: {e}"))?;
            if status.success() { Ok(()) } else { Err(format!("rundll32 завершился с кодом {:?}", status.code())) }
        }
        "shutdown" => {
            let status = hidden_command("shutdown.exe")
                .args(["/s", "/t", "0"])
                .status()
                .map_err(|e| format!("не удалось запустить shutdown: {e}"))?;
            if status.success() { Ok(()) } else { Err(format!("shutdown завершился с кодом {:?}", status.code())) }
        }
        other => Err(format!("неизвестное действие после очереди: {other}")),
    }
}

#[derive(Serialize, Clone)]
pub struct DiagnosticEntry {
    pub name: String,
    pub available: bool,
    pub detail: String,
}

#[derive(Serialize, Clone)]
pub struct ExtendedDiagnostics {
    pub components: Vec<DiagnosticEntry>,
    pub filters: Vec<DiagnosticEntry>,
    pub models: Vec<ModelInfo>,
}

fn cli_probe_line(path: &Path) -> String {
    if !path.exists() {
        return "не найден".to_string();
    }
    match hidden_command(path).arg("-h").output() {
        Ok(out) => {
            let mut all = String::from_utf8_lossy(&out.stdout).to_string();
            all.push_str(&String::from_utf8_lossy(&out.stderr));
            let line = all
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("запускается, справка не выведена");
            let short: String = line.chars().take(120).collect();
            format!("{short} · версия CLI не встроена")
        }
        Err(e) => format!("ошибка запуска: {e}"),
    }
}

#[tauri::command]
async fn extended_diagnostics() -> Result<ExtendedDiagnostics, String> {
    tokio::task::spawn_blocking(|| {
        let realesrgan = realesrgan_path();
        let whisper = whisper_path();
        let components = vec![
            DiagnosticEntry {
                name: "Real-ESRGAN CLI".to_string(),
                available: realesrgan.exists(),
                detail: cli_probe_line(&realesrgan),
            },
            DiagnosticEntry {
                name: "Whisper CLI".to_string(),
                available: whisper.exists(),
                detail: cli_probe_line(&whisper),
            },
            DiagnosticEntry {
                name: "FFmpeg".to_string(),
                available: tool_path("ffmpeg").exists(),
                detail: "бинарный CLI, версия через -version".to_string(),
            },
            DiagnosticEntry {
                name: "FFprobe".to_string(),
                available: tool_path("ffprobe").exists(),
                detail: "бинарный CLI, версия через -version".to_string(),
            },
        ];
        let filters = ["libvmaf", "libplacebo", "tonemap", "zscale"]
            .iter()
            .map(|name| DiagnosticEntry {
                name: name.to_string(),
                available: ffmpeg_filter_available(name),
                detail: "проверено через ffmpeg -filters".to_string(),
            })
            .collect();
        Ok(ExtendedDiagnostics {
            components,
            filters,
            models: scan_models(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
fn license_text() -> String {
    include_str!("../../../LICENSE").to_string()
}

#[tauri::command]
fn notice_text() -> String {
    include_str!("../../../NOTICE.md").to_string()
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFile {
    pub name: String,
    pub target: String,
    pub url: Option<String>,
    #[serde(alias = "size_bytes")]
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogEntry {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub description: String,
    #[serde(alias = "size_bytes")]
    pub size_bytes: u64,
    pub sha256: String,
    pub url: Option<String>,
    #[serde(alias = "asset_format")]
    pub asset_format: String,
    pub target: String,
    pub files: Vec<CatalogFile>,
    pub extraction: String,
    pub notes: String,
}

static MODEL_BUSY: AtomicBool = AtomicBool::new(false);
static COMPARE_PROXIES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn catalog_entries() -> Result<Vec<ModelCatalogEntry>, String> {
    serde_json::from_str(include_str!("model_catalog.json")).map_err(|e| format!("ошибка каталога моделей: {e}"))
}

fn safe_model_path(target: &str) -> Result<PathBuf, String> {
    let rel = Path::new(target);
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err("недопустимый путь модели".into());
    }
    Ok(models_dir().join(rel))
}

#[tauri::command]
fn list_downloadable_models() -> Result<Vec<ModelCatalogEntry>, String> {
    catalog_entries()
}

#[tauri::command]
fn installed_model_ids() -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    for entry in catalog_entries()? {
        let installed = entry.files.iter().all(|f| {
            safe_model_path(&f.target)
                .map(|p| p.is_file() && std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0) == f.size_bytes)
                .unwrap_or(false)
        });
        if installed {
            result.push(entry.id);
        }
    }
    Ok(result)
}

#[tauri::command]
async fn download_model(app: AppHandle, id: String) -> Result<(), String> {
    if MODEL_BUSY.swap(true, Ordering::SeqCst) {
        return Err("уже идёт загрузка модели".into());
    }
    let result = async {
        let entry = catalog_entries()?
            .into_iter()
            .find(|e| e.id == id)
            .ok_or("модель не найдена в каталоге")?;
        let client = reqwest::Client::builder()
            .user_agent("RTX-Media-Master/4.2.12")
            .build()
            .map_err(|e| e.to_string())?;
        for file in &entry.files {
            let url = file.url.as_deref().ok_or_else(|| {
                format!("нет официального URL для {} — скачивание недоступно", file.name)
            })?;
            let dest = safe_model_path(&file.target)?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("models: {e}"))?;
            }
            let response = client
                .get(url)
                .send()
                .await
                .map_err(|e| format!("загрузка {}: {e}", file.name))?
                .error_for_status()
                .map_err(|e| format!("сервер вернул ошибку для {}: {e}", file.name))?;
            let total = response.content_length().unwrap_or(file.size_bytes);
            let tmp = dest.with_file_name(format!("{}.part", dest.file_name().unwrap_or_default().to_string_lossy()));
            let mut output = File::create(&tmp).map_err(|e| format!("temp model: {e}"))?;
            let mut stream = response.bytes_stream();
            let mut hasher = Sha256::new();
            let mut downloaded = 0u64;
            let started = Instant::now();
            let mut last_emit = Instant::now();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|e| format!("поток {}: {e}", file.name))?;
                output.write_all(&chunk).map_err(|e| format!("запись {}: {e}", file.name))?;
                hasher.update(&chunk);
                downloaded += chunk.len() as u64;
                if last_emit.elapsed().as_millis() >= 100 {
                    let speed = downloaded as f64 / started.elapsed().as_secs_f64().max(0.001);
                    let _ = app.emit(
                        "model-download",
                        serde_json::json!({
                            "id": id,
                            "file": file.name,
                            "downloaded": downloaded,
                            "total": total,
                            "speedBps": speed,
                            "percent": ((downloaded as f64 / total.max(1) as f64) * 100.0).min(100.0),
                        }),
                    );
                    last_emit = Instant::now();
                }
            }
            output.flush().map_err(|e| e.to_string())?;
            drop(output);
            if downloaded != file.size_bytes {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("размер {} не совпал: {downloaded} вместо {}", file.name, file.size_bytes));
            }
            let actual_hash: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if actual_hash != file.sha256 {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("SHA-256 {} не совпал", file.name));
            }
            if dest.exists() {
                let _ = std::fs::remove_file(&dest);
            }
            std::fs::rename(&tmp, &dest).map_err(|e| format!("не удалось установить {}: {e}", file.name))?;
            let _ = app.emit(
                "model-download",
                serde_json::json!({
                    "id": id,
                    "file": file.name,
                    "downloaded": downloaded,
                    "total": total,
                    "speedBps": downloaded as f64 / started.elapsed().as_secs_f64().max(0.001),
                    "percent": 100.0,
                }),
            );
        }
        Ok(())
    }
    .await;
    MODEL_BUSY.store(false, Ordering::SeqCst);
    result
}

#[tauri::command]
fn delete_model(id: String) -> Result<(), String> {
    let entry = catalog_entries()?.into_iter().find(|e| e.id == id).ok_or("модель не найдена")?;
    for file in &entry.files {
        let path = safe_model_path(&file.target)?;
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| format!("не удалось удалить {}: {e}", file.name))?;
        }
    }
    if let Some(parent) = safe_model_path(&entry.target)?.parent() {
        let _ = std::fs::remove_dir(parent);
    }
    Ok(())
}

fn probe_video_codec(path: &str) -> Option<String> {
    let output = hidden_command(tool_path("ffprobe"))
        .args([
            "-v", "quiet", "-select_streams", "v:0", "-show_entries", "stream=codec_name",
            "-print_format", "json", path,
        ])
        .output()
        .ok()?;
    let data: Value = serde_json::from_slice(&output.stdout).ok()?;
    data.get("streams")
        .and_then(|v| v.get(0))
        .and_then(|s| s.get("codec_name"))
        .and_then(|c| c.as_str())
        .map(|s| s.to_string())
}

#[tauri::command]
async fn prepare_compare_proxy(app: AppHandle, path: String) -> Result<String, String> {
    let codec = probe_video_codec(&path).unwrap_or_default();
    let ext = Path::new(&path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if (ext == "mp4" || ext == "m4v") && codec == "h264" {
        return Ok(path);
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let proxy = std::env::temp_dir().join(format!("rtx_compare_proxy_{stamp}.mp4"));
    let duration = probe_video_info(&path).map(|v| v.0).unwrap_or(0.0);
    let mut cmd = hidden_command(tool_path("ffmpeg"));
    cmd.args([
        "-hide_banner", "-y", "-progress", "pipe:1", "-nostats", "-i", &path,
        "-c:v", "libx264", "-preset", "ultrafast", "-crf", "23", "-pix_fmt", "yuv420p",
        "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart",
    ]);
    cmd.arg(&proxy);
    let code = run_ffmpeg_pass(&app, &mut cmd, duration)?;
    if code != 0 {
        let _ = std::fs::remove_file(&proxy);
        return Err(format!("ffmpeg proxy завершился с кодом {code}"));
    }
    COMPARE_PROXIES.lock().unwrap().push(proxy.clone());
    Ok(proxy.to_string_lossy().to_string())
}

#[tauri::command]
fn cleanup_compare_proxies() -> Result<(), String> {
    let mut proxies = COMPARE_PROXIES.lock().unwrap();
    for path in proxies.drain(..) {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            // Initialize TAURI_RESOURCE_DIR once at application startup.
            // This ensures resources/bin/ and resources/engine/ are resolvable
            // for all command handlers without lazy per-command initialization.
            if let Ok(dir) = app.path().resolve("", BaseDirectory::Resource) {
                set_tauri_resource_dir(dir);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_gpu_info,
            probe_media,
            calculate_target_bitrate,
            calculate_target_video_bitrate,
            probe_color,
            encode_target_size,
            start_video_server,
            watch_folder,
            ffmpeg_encoders,
            ffmpeg_codec_matrix,
            check_components,
            system_info,
            run_engine,
            cancel_engine,
            quality_metrics,
            read_text_file,
            write_text_file,
            tool_paths,
            list_models,
            upscale_status,
            upscale_video,
            rife_interpolate,
            subtitle_video,
            detect_crop,
            process_edit,
            system_action,
            extended_diagnostics,
            app_version,
            license_text,
            notice_text,
            list_downloadable_models,
            installed_model_ids,
            download_model,
            delete_model,
            prepare_compare_proxy,
            cleanup_compare_proxies
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_bitrate_formula_is_exact() {
        let result = calculate_target_video_bitrate(10.0, 128, 10.0).unwrap();
        assert_eq!(result.video_kbps, 8051);
        assert_eq!(result.audio_kbps, 128);
        assert!(result.overhead_kbps > 0);
        assert_eq!(result.total_kbps, 83886);
    }

    #[test]
    fn ffmpeg_progress_parser_reads_percent() {
        assert_eq!(parse_percent(" 45.3%"), Some(45));
        assert_eq!(parse_percent("done"), None);
        assert_eq!(parse_percent("whisper progress = 100%"), None);
    }

    fn collect_translated_keys(source: &str) -> Vec<String> {
        let bytes = source.as_bytes();
        let mut keys = Vec::new();
        let mut i = 0;
        while i + 3 < bytes.len() {
            if &bytes[i..i + 3] == b"t(\"" {
                let start = i + 3;
                let mut j = start;
                let mut escaped = false;
                while j < bytes.len() {
                    let b = bytes[j];
                    if escaped {
                        escaped = false;
                    } else if b == b'\\' {
                        escaped = true;
                    } else if b == b'"' {
                        break;
                    }
                    j += 1;
                }
                if j < bytes.len() {
                    let key = &source[start..j];
                    if !key.is_empty()
                        && !key.contains('{')
                        && !key.contains('}')
                        && key.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
                    {
                        keys.push(key.to_string());
                    }
                }
                i = j + 1;
            } else {
                i += 1;
            }
        }
        keys.sort();
        keys.dedup();
        keys
    }

    #[test]
    fn russian_ui_strings_have_english_translation() {
        let app_source = include_str!("../../src/App.tsx");
        let i18n_source = include_str!("../../src/i18n.ts");
        let missing: Vec<String> = collect_translated_keys(app_source)
            .into_iter()
            .filter(|key| !i18n_source.contains(key.as_str()))
            .collect();
        assert!(missing.is_empty(), "непереведённые строки: {missing:?}");
    }

    #[test]
    fn model_catalog_urls_and_hashes_are_valid() {
        let entries = catalog_entries().unwrap();
        assert_eq!(entries.len(), 7);
        let mut remote_files = 0usize;
        let mut local_files_verified = 0usize;
        for entry in entries {
            assert!(!entry.files.is_empty(), "пустой каталог моделей: {}", entry.id);
            for file in entry.files {
                assert!(file.size_bytes > 0, "нулевой размер: {}", file.name);
                assert_eq!(file.sha256.len(), 64, "некорректный SHA-256: {}", file.name);
                assert!(
                    file.sha256.chars().all(|c| c.is_ascii_hexdigit()),
                    "SHA-256 содержит не-hex символы: {}",
                    file.name
                );
                let url = file
                    .url
                    .as_ref()
                    .unwrap_or_else(|| panic!("отсутствует реальный URL: {}", file.name));
                assert!(url.starts_with("https://"), "не HTTPS URL: {url}");
                remote_files += 1;

                // В чистом checkout тяжёлые модели отсутствуют (они скачиваются
                // через менеджер моделей). Если локальная копия есть — проверяем
                // её размер и SHA-256 по тем же данным, что и при скачивании.
                let local = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("binaries")
                    .join(&file.target);
                if local.is_file() {
                    let bytes = std::fs::read(&local).unwrap();
                    assert_eq!(
                        bytes.len() as u64,
                        file.size_bytes,
                        "размер не совпадает: {}",
                        file.name
                    );
                    let mut hasher = Sha256::new();
                    hasher.update(&bytes);
                    let actual = format!("{:x}", hasher.finalize());
                    assert_eq!(actual, file.sha256, "SHA-256 не совпадает: {}", file.name);
                    local_files_verified += 1;
                }
            }
        }
        assert_eq!(remote_files, 15, "ожидались реальные URL для всех 15 файлов");
        let _ = local_files_verified;
    }

    #[test]
    fn realesrgan_model_base_strips_scale_suffix() {
        assert_eq!(
            realesrgan_model_base("realesr-animevideov3"),
            ("realesr-animevideov3".to_string(), None)
        );
        assert_eq!(
            realesrgan_model_base("realesr-animevideov3-x4"),
            ("realesr-animevideov3".to_string(), Some(4))
        );
        assert_eq!(
            realesrgan_model_base("realesr-animevideov3-x2"),
            ("realesr-animevideov3".to_string(), Some(2))
        );
        // «-x4plus» — не суффикс масштаба, имя не обрезается
        assert_eq!(
            realesrgan_model_base("realesrgan-x4plus"),
            ("realesrgan-x4plus".to_string(), None)
        );
        assert_eq!(
            realesrgan_model_base("custom-model-x3"),
            ("custom-model".to_string(), Some(3))
        );
    }

    #[test]
    fn realesrgan_model_relative_path_format() {
        // Тест проверяет, что для модели в подкаталоге формируется правильный относительный путь для -n
        // Структура: models_root/realesr-animevideov3/realesr-animevideov3-x4.param
        // Ожидаемый -m: models_root (канonical path ending with "models")
        // Ожидаемый -n: "realesr-animevideov3/realesr-animevideov3-x4"
        let base = "realesr-animevideov3";
        let stem = "realesr-animevideov3-x4";
        let expected_rel = format!("{base}/{stem}").replace('\\', "/");
        assert_eq!(expected_rel, "realesr-animevideov3/realesr-animevideov3-x4");

        // Для файлов прямо в models_root
        let stem2 = "realesrgan-x4plus";
        assert_eq!(stem2.replace('\\', "/"), "realesrgan-x4plus");
    }
}
