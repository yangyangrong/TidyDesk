//! 图片压缩：Rust 本地图像库实现，源文件只读，输出写入独立目录。
//! V1 支持 JPEG / PNG / WebP，动画与 RAW 不在范围内。
use crate::contract::{
    Progress, TaskResult, TaskStatus, EVENT_TASK_PROGRESS, EVENT_TASK_RESULT,
};
use base64::Engine;
use image::{
    codecs::{jpeg::JpegEncoder, png::PngEncoder},
    imageops::{overlay, FilterType},
    metadata::Orientation, DynamicImage, GenericImageView, ImageDecoder, ImageEncoder,
    ImageFormat, ImageReader,
};
use image_webp::{ColorType as WebpColorType, EncoderParams, WebPEncoder as LossyWebPEncoder};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::Duration,
};
use tauri::Emitter;

/* ==================== 请求与响应 ==================== */

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileListRequest {
    pub files: Vec<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ImageProbe {
    pub path: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub format: String,
    pub thumbnail: String,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CompressSettings {
    pub quality: u8,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub output_format: String,
    pub background: String,
    pub conflict: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressRequest {
    pub files: Vec<String>,
    pub output_dir: String,
    /// 由前端生成并传入，便于监听进度和取消；缺省时后端自行生成。
    pub task_id: Option<String>,
    #[serde(flatten)]
    pub settings: CompressSettings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressError {
    pub file: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressResult {
    pub task_id: String,
    pub output_dir: String,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub saved_bytes: i64,
    pub errors: Vec<CompressError>,
    pub outputs: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressEstimate {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    pub preview: String,
}

/* ==================== 取消注册表 ==================== */

pub(crate) static CANCELS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
pub(crate) fn cancel_map() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    CANCELS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[tauri::command]
pub fn cancel_task(task_id: String) -> Result<(), String> {
    if let Some(flag) = cancel_map().lock().map_err(|e| e.to_string())?.get(&task_id) {
        flag.store(true, Ordering::SeqCst);
    }
    Ok(())
}

/* ==================== 内部工具 ==================== */

pub(crate) fn fmt_name(fmt: ImageFormat) -> &'static str {
    match fmt {
        ImageFormat::Jpeg => "jpeg",
        ImageFormat::Png => "png",
        ImageFormat::WebP => "webp",
        _ => "unknown",
    }
}

pub(crate) fn ext_of(fmt: &str) -> &str {
    match fmt {
        "jpeg" => "jpg",
        "webp" => "webp",
        "png" => "png",
        _ => "img",
    }
}

pub(crate) fn parse_bg(s: &str) -> [u8; 3] {
    let hex = s.trim().trim_start_matches('#');
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16);
        let g = u8::from_str_radix(&hex[2..4], 16);
        let b = u8::from_str_radix(&hex[4..6], 16);
        if let (Ok(r), Ok(g), Ok(b)) = (r, g, b) {
            return [r, g, b];
        }
    }
    [255, 255, 255]
}

pub(crate) fn read_image(path: &Path) -> Result<(DynamicImage, String), String> {
    let reader = ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let fmt = reader.format().map(fmt_name).unwrap_or("unknown").to_string();
    if !matches!(fmt.as_str(), "jpeg" | "png" | "webp") {
        return Err("不支持的图片格式（仅 JPEG/PNG/WebP）".into());
    }
    let decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let mut decoder = decoder;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| format!("解码失败：{e}"))?;
    img.apply_orientation(orientation);
    Ok((img, fmt))
}

fn resize_limit(img: DynamicImage, max_w: Option<u32>, max_h: Option<u32>) -> DynamicImage {
    let (w, h) = img.dimensions();
    let target_w = max_w.map(|m| w.min(m)).unwrap_or(w);
    let target_h = max_h.map(|m| h.min(m)).unwrap_or(h);
    let scale = (target_w as f32 / w as f32).min(target_h as f32 / h as f32);
    if scale >= 1.0 {
        return img;
    }
    let tw = (w as f32 * scale).round().max(1.0) as u32;
    let th = (h as f32 * scale).round().max(1.0) as u32;
    img.resize(tw, th, FilterType::Lanczos3)
}

pub(crate) fn encode_image(img: &DynamicImage, fmt: &str, quality: u8, bg: [u8; 3]) -> Result<Vec<u8>, String> {
    let (w, h) = img.dimensions();
    let mut buf = Cursor::new(Vec::new());
    let q = quality.clamp(1, 100);
    match fmt {
        "jpeg" => {
            let mut base = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
                w,
                h,
                image::Rgba([bg[0], bg[1], bg[2], 255]),
            ));
            overlay(&mut base, img, 0, 0);
            let rgb = base.to_rgb8();
            JpegEncoder::new_with_quality(&mut buf, q)
                .encode_image(&rgb)
                .map_err(|e| format!("JPEG 编码失败：{e}"))?;
        }
        "png" => {
            PngEncoder::new(&mut buf)
                .write_image(img.as_bytes(), w, h, img.color().into())
                .map_err(|e| format!("PNG 编码失败：{e}"))?;
        }
        "webp" => {
            let rgba = img.to_rgba8();
            let mut enc = LossyWebPEncoder::new(&mut buf);
            let mut params = EncoderParams::default();
            params.use_lossy = true;
            params.lossy_quality = q;
            enc.set_params(params);
            enc.encode(rgba.as_raw(), w, h, WebpColorType::Rgba8)
                .map_err(|e| format!("WebP 编码失败：{e}"))?;
        }
        _ => return Err("不支持的输出格式".into()),
    }
    Ok(buf.into_inner())
}

pub(crate) fn data_url(bytes: &[u8], fmt: &str) -> String {
    let mime = match fmt {
        "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "image/png",
    };
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

pub(crate) fn thumbnail_url(bytes: &[u8], max: u32) -> Option<String> {
    let img = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let t = img.thumbnail(max, max);
    let mut buf = Cursor::new(Vec::new());
    PngEncoder::new(&mut buf)
        .write_image(t.as_bytes(), t.width(), t.height(), t.color().into())
        .ok()?;
    Some(data_url(&buf.into_inner(), "png"))
}

pub(crate) fn unique_dest(dir: &Path, stem: &str, ext: &str, conflict: &str) -> (PathBuf, bool) {
    let direct = dir.join(format!("{stem}.{ext}"));
    if !direct.exists() {
        return (direct, false);
    }
    if conflict == "skip" {
        return (direct, true);
    }
    let mut i = 1;
    loop {
        let candidate = dir.join(format!("{stem}-{i}.{ext}"));
        if !candidate.exists() {
            return (candidate, false);
        }
        i += 1;
    }
}

/** 先写临时文件再原子改名，避免失败时在目标目录留下损坏文件。 */
pub(crate) fn write_atomic(dest: &Path, bytes: &[u8], task_id: &str) -> Result<(), String> {
    let name = dest
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".into());
    let tmp = dest.with_file_name(format!(".{name}.{task_id}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("写入失败：{e}"))?;
    if let Err(e) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("写入失败：{e}"));
    }
    Ok(())
}

/* ==================== 命令 ==================== */

#[tauri::command]
pub async fn probe_images(req: FileListRequest) -> Result<Vec<ImageProbe>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::with_capacity(req.files.len());
        for p in req.files {
            let path = PathBuf::from(&p);
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| p.clone());
            let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            match read_image(&path) {
                Ok((img, fmt)) => {
                    let (w, h) = img.dimensions();
                    let thumb = thumbnail_url(
                        &encode_image(&img.thumbnail(160, 160), "png", 82, [255, 255, 255])
                            .unwrap_or_default(),
                        160,
                    )
                    .unwrap_or_default();
                    out.push(ImageProbe {
                        path: p,
                        name,
                        width: w,
                        height: h,
                        bytes,
                        format: fmt,
                        thumbnail: thumb,
                        error: None,
                    });
                }
                Err(e) => out.push(ImageProbe {
                    path: p,
                    name,
                    width: 0,
                    height: 0,
                    bytes,
                    format: "unknown".into(),
                    thumbnail: String::new(),
                    error: Some(e),
                }),
            }
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn estimate_compress(
    file: String,
    settings: CompressSettings,
) -> Result<CompressEstimate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(&file);
        let (img, fmt) = read_image(&path)?;
        let out_fmt = if settings.output_format == "webp" {
            "webp"
        } else {
            fmt.as_str()
        };
        let prepared = resize_limit(img, settings.max_width, settings.max_height);
        let (w, h) = prepared.dimensions();
        let bytes = encode_image(&prepared, out_fmt, settings.quality, parse_bg(&settings.background))?;
        let preview = thumbnail_url(&bytes, 360).unwrap_or_default();
        Ok(CompressEstimate {
            bytes: bytes.len() as u64,
            width: w,
            height: h,
            preview,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn compress_images(
    app: tauri::AppHandle,
    req: CompressRequest,
) -> Result<CompressResult, String> {
    if req.files.is_empty() {
        return Err("请先选择图片".into());
    }
    let output_dir = PathBuf::from(&req.output_dir);
    fs::create_dir_all(&output_dir).map_err(|e| format!("无法创建输出目录：{e}"))?;

    let task_id = req
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("task-{}", chrono::Utc::now().timestamp_millis()));
    let cleanup_id = task_id.clone();
    let flag = Arc::new(AtomicBool::new(false));
    cancel_map()
        .lock()
        .map_err(|e| e.to_string())?
        .insert(task_id.clone(), flag.clone());

    let emit_task = task_id.clone();
    let emit_dir = output_dir.clone();
    let total = req.files.len();

    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut skipped = 0usize;
        let mut saved_bytes: i64 = 0;
        let mut errors = Vec::new();
        let mut outputs = Vec::new();
        let bg = parse_bg(&req.settings.background);

        for (i, src) in req.files.iter().enumerate() {
            if flag.load(Ordering::SeqCst) {
                skipped += total - i;
                break;
            }
            let source = PathBuf::from(src);
            let name = source
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| src.clone());
            let original_bytes = fs::metadata(&source).map(|m| m.len()).unwrap_or(0);

            let single: Result<(), (String, String)> = (|| {
                let (img, fmt) = read_image(&source).map_err(|e| ("DECODE_FAILED".into(), e))?;
                let out_fmt = if req.settings.output_format == "webp" {
                    "webp"
                } else {
                    fmt.as_str()
                };
                let prepared = resize_limit(
                    img,
                    req.settings.max_width,
                    req.settings.max_height,
                );
                let encoded =
                    encode_image(&prepared, out_fmt, req.settings.quality, bg)
                        .map_err(|e| ("ENCODE_FAILED".into(), e))?;
                let stem = source
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "image".into());
                let (dest, exists) =
                    unique_dest(&output_dir, &stem, ext_of(out_fmt), &req.settings.conflict);
                if exists {
                    return Err(("TARGET_EXISTS".into(), "目标同名文件已存在，已跳过".into()));
                }
                write_atomic(&dest, &encoded, &task_id)
                    .map_err(|e| ("WRITE_FAILED".into(), e))?;
                saved_bytes += original_bytes as i64 - encoded.len() as i64;
                outputs.push(dest.to_string_lossy().to_string());
                Ok(())
            })();

            match single {
                Ok(()) => succeeded += 1,
                Err((code, message)) => {
                    failed += 1;
                    errors.push(CompressError {
                        file: name.clone(),
                        code,
                        message,
                    });
                }
            }

            let _ = app.emit(
                EVENT_TASK_PROGRESS,
                Progress {
                    task_id: emit_task.clone(),
                    completed: i + 1,
                    total,
                    current: name,
                    status: TaskStatus::Running,
                    succeeded,
                    failed,
                },
            );
            std::thread::sleep(Duration::from_millis(8));
        }

        let status = if failed == 0 && skipped == 0 {
            TaskStatus::Succeeded
        } else if succeeded > 0 {
            TaskStatus::Partial
        } else if skipped > 0 && succeeded == 0 && failed == 0 {
            TaskStatus::Cancelled
        } else {
            TaskStatus::Failed
        };
        let _ = app.emit(
            EVENT_TASK_RESULT,
            TaskResult {
                task_id: emit_task.clone(),
                status: status.clone(),
                outputs: outputs.clone(),
                failed: errors
                    .iter()
                    .map(|e| crate::contract::AppError {
                        code: crate::contract::ErrorCode::Unknown,
                        message: e.message.clone(),
                        file: Some(e.file.clone()),
                        detail: Some(e.code.clone()),
                    })
                    .collect(),
            },
        );

        CompressResult {
            task_id: emit_task,
            output_dir: emit_dir.to_string_lossy().to_string(),
            total,
            succeeded,
            failed,
            skipped,
            saved_bytes,
            errors,
            outputs,
        }
    })
    .await
    .map_err(|e| e.to_string());

    cancel_map().lock().map_err(|e| e.to_string())?.remove(&cleanup_id);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> DynamicImage {
        DynamicImage::ImageRgba8(image::RgbaImage::from_fn(120, 90, |x, y| {
            image::Rgba([((x * 2) % 256) as u8, ((y * 3) % 256) as u8, 128, 255])
        }))
    }

    #[test]
    fn three_formats_encode_and_decode() {
        let img = sample();
        for fmt in ["jpeg", "png", "webp"] {
            let bytes = encode_image(&img, fmt, 82, [255, 255, 255]).unwrap();
            assert!(!bytes.is_empty(), "{fmt} 输出为空");
            let decoded = ImageReader::new(Cursor::new(bytes))
                .with_guessed_format()
                .unwrap()
                .decode()
                .unwrap();
            assert_eq!(decoded.dimensions(), (120, 90), "{fmt} 解码尺寸异常");
        }
    }

    #[test]
    fn quality_changes_jpeg_size() {
        let img = sample();
        let low = encode_image(&img, "jpeg", 30, [255, 255, 255]).unwrap().len();
        let high = encode_image(&img, "jpeg", 95, [255, 255, 255]).unwrap().len();
        assert!(low < high, "JPEG 质量参数未生效：{low} vs {high}");
    }

    #[test]
    fn resize_limits_dimensions() {
        let out = resize_limit(sample(), Some(60), Some(60));
        let (w, h) = out.dimensions();
        assert!(w <= 60 && h <= 60, "缩放越界：{w}x{h}");
        assert!(w > 0 && h > 0);
    }

    #[test]
    fn safe_output_and_conflict_strategy() {
        let dir = std::env::temp_dir().join("tidydesk-compress-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bytes = encode_image(&sample(), "webp", 82, [255, 255, 255]).unwrap();
        let (dest, exists) = unique_dest(&dir, "sample", "webp", "number");
        assert!(!exists);
        write_atomic(&dest, &bytes, "t1").unwrap();
        assert!(dest.exists());
        let decoded = ImageReader::open(&dest)
            .unwrap()
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!(decoded.dimensions(), (120, 90));
        let (numbered, exists2) = unique_dest(&dir, "sample", "webp", "number");
        assert!(!exists2);
        assert_ne!(dest, numbered, "同名应自动编号");
        let (_, should_skip) = unique_dest(&dir, "sample", "webp", "skip");
        assert!(should_skip, "skip 策略应标记冲突");
        let tmp_left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(tmp_left.is_empty(), "不应残留临时文件");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn transparent_png_gets_background_on_jpeg() {
        let img = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(20, 20, image::Rgba([0, 0, 0, 0])));
        let bytes = encode_image(&img, "jpeg", 82, [255, 0, 0]).unwrap();
        let decoded = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap()
            .to_rgb8();
        let p = decoded.get_pixel(0, 0);
        assert!(p[0] > 200, "透明背景未被填充为红色：{p:?}");
    }
}
