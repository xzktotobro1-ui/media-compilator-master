use notify::{Config, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use sysinfo::System;
use tauri::{AppHandle, Emitter};
use tokio::task;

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

/// Каталог исполняемого файла — единственный источник путей к sidecar-бинарникам.
fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn first_existing(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.exists()).cloned()
}

fn tool_path(name: &str) -> PathBuf {
    let root = app_dir();
    first_existing(&[
        root.join("bin").join(format!("{name}.exe")),
        root.join(format!("{name}.exe")),
        root.join(format!("{name}-x86_64-pc-windows-msvc.exe")),
    ])
    .unwrap_or_else(|| PathBuf::from(format!("{name}.exe")))
}

fn engine_path() -> PathBuf {
    let root = app_dir();
    first_existing(&[
        root.join("engine").join("rtx_engine.exe"),
        root.join("rtx_engine-x86_64-pc-windows-msvc.exe"),
        root.join("rtx_engine.exe"),
    ])
    .unwrap_or_else(|| root.join("engine").join("rtx_engine.exe"))
}

fn bin_dir() -> PathBuf {
    let dir = app_dir().join("bin");
    if dir.exists() {
        dir
    } else {
        app_dir()
    }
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
    let models = root.join("models");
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
        ("rife-v4.6", vec![models.join("rife-v4.6"), root.join("models").join("rife-v4.6")]),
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

#[tauri::command]
async fn run_engine(app: AppHandle, args: Vec<String>) -> Result<u32, String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("уже выполняется задача".to_string());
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
    let models_dir = app_dir().join("models");

    let mut full_args = Vec::new();
    full_args.extend_from_slice(&cleaned);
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

    if let Some(stdout) = child.stdout.take() {
        let app_out = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = app_out.emit("engine-log", line);
            }
        });
    }
    if let Some(stderr) = child.stderr.take() {
        let app_err = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = app_err.emit("engine-log", line);
            }
        });
    }

    thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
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
    match pid {
        Some(pid) => {
            let _ = hidden_command("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .output();
            BUSY.store(false, Ordering::SeqCst);
            cleanup_temp_clip();
            Ok(())
        }
        None => Err("нет активной задачи".to_string()),
    }
}

#[derive(Serialize, Clone)]
pub struct QualityMetrics {
    pub ssim: String,
    pub psnr: String,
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
        models: app_dir().join("models").to_string_lossy().to_string(),
        engine: engine_path().to_string_lossy().to_string(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            get_gpu_info,
            probe_media,
            calculate_target_bitrate,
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
            tool_paths
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
