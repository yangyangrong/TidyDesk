//! 图片格式转换：Rust 本地图像库实现，源文件只读，输出写入独立目录。
//! 目标格式 PNG / JPEG / WebP；首版不动画图像、RAW。
use crate::contract::{
    AppError, ErrorCode, Progress, TaskResult, TaskStatus, EVENT_TASK_PROGRESS, EVENT_TASK_RESULT,
};
use crate::image_compress::{
    cancel_map, encode_image, ext_of, parse_bg, read_image, thumbnail_url, unique_dest, write_atomic,
};
use image::{DynamicImage, GenericImageView};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri::Emitter;

/* ==================== 请求与响应 ==================== */

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ConvertSettings {
    /// 目标格式：png / jpeg / webp。
    pub target_format: String,
    /// JPEG / WebP 质量，PNG 忽略。
    pub quality: u8,
    /// #RRGGBB，JPEG 输出时透明区域填充色。
    pub background: String,
    /// 输出命名：keep 保持主文件名仅换扩展名；suffix 追加目标格式后缀。
    pub naming: String,
    /// number：编号避免同名；skip：跳过同名。
    pub conflict: String,
    /// 是否启用颜色调整；false 时下面三项保持默认不改变原图。
    pub adjust: bool,
    /// -100..100，0 不变。
    pub brightness: i32,
    /// 0.5..2.0，1.0 不变。
    pub contrast: f32,
    /// 0.0..2.0，1.0 不变。
    pub saturation: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertRequest {
    pub files: Vec<String>,
    pub output_dir: String,
    pub task_id: Option<String>,
    #[serde(flatten)]
    pub settings: ConvertSettings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertError {
    pub file: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertResult {
    pub task_id: String,
    pub output_dir: String,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    /// 目标格式与输入相同、或冲突跳过、或无法读取而未输出的数量。
    pub skipped: usize,
    pub errors: Vec<ConvertError>,
    pub outputs: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertEstimate {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    /// 转换后样例预览（data URL）。
    pub preview: String,
    /// 目标与输入格式相同（无需转换）时为真。
    pub same_format: bool,
    /// 输入是否带透明通道（JPEG 时需提示填色）。
    pub has_alpha: bool,
}

/* ==================== 内部工具 ==================== */

fn clamp_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// 颜色调整：只处理 RGB 通道，保留 alpha；所有值为默认时原样返回。
fn adjust_colors(img: DynamicImage, s: &ConvertSettings) -> DynamicImage {
    let brightness = s.brightness.clamp(-100, 100);
    let contrast = s.contrast.clamp(0.5, 2.0);
    let saturation = s.saturation.clamp(0.0, 2.0);
    if !s.adjust
        || (brightness == 0 && (contrast - 1.0).abs() < f32::EPSILON && (saturation - 1.0).abs() < f32::EPSILON)
    {
        return img;
    }
    let mut rgba = img.to_rgba8();
    for px in rgba.pixels_mut() {
        let mut r = px[0] as f32;
        let mut g = px[1] as f32;
        let mut b = px[2] as f32;
        // 亮度：-100..100 线性映射到 -255..255。
        if brightness != 0 {
            let d = brightness as f32 * 2.55;
            r += d;
            g += d;
            b += d;
        }
        // 对比度：围绕中灰 127.5 缩放。
        if (contrast - 1.0).abs() >= f32::EPSILON {
            r = (r - 127.5) * contrast + 127.5;
            g = (g - 127.5) * contrast + 127.5;
            b = (b - 127.5) * contrast + 127.5;
        }
        // 饱和度：按感知亮度 luma 在灰与彩色之间插值。
        if (saturation - 1.0).abs() >= f32::EPSILON {
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            r = luma + saturation * (r - luma);
            g = luma + saturation * (g - luma);
            b = luma + saturation * (b - luma);
        }
        px[0] = clamp_u8(r);
        px[1] = clamp_u8(g);
        px[2] = clamp_u8(b);
    }
    DynamicImage::ImageRgba8(rgba)
}

fn target_ext(fmt: &str) -> &str {
    ext_of(fmt)
}

/// 输出主文件名：keep 保持原名；suffix 追加 `-<目标格式>`。
fn output_stem(source: &Path, naming: &str, target: &str) -> String {
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "image".into());
    if naming == "suffix" {
        format!("{stem}-{target}")
    } else {
        stem
    }
}

fn preview_url(bytes: &[u8], max: u32) -> String {
    thumbnail_url(bytes, max).unwrap_or_default()
}

/* ==================== 命令 ==================== */

#[tauri::command]
pub async fn estimate_convert(
    file: String,
    settings: ConvertSettings,
) -> Result<ConvertEstimate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(&file);
        let (img, fmt) = read_image(&path)?;
        let has_alpha = img.color().has_alpha();
        let target = settings.target_format.as_str();
        let same_format = fmt == target;
        let adjusted = adjust_colors(img, &settings);
        let (w, h) = adjusted.dimensions();
        let bytes = encode_image(&adjusted, target, settings.quality, parse_bg(&settings.background))?;
        let preview = preview_url(&bytes, 360);
        Ok(ConvertEstimate {
            bytes: bytes.len() as u64,
            width: w,
            height: h,
            preview,
            same_format,
            has_alpha,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn convert_images(
    app: tauri::AppHandle,
    req: ConvertRequest,
) -> Result<ConvertResult, String> {
    if req.files.is_empty() {
        return Err("请先选择图片".into());
    }
    if !matches!(req.settings.target_format.as_str(), "png" | "jpeg" | "webp") {
        return Err("目标格式仅支持 PNG / JPEG / WebP".into());
    }
    let output_dir = PathBuf::from(&req.output_dir);
    fs::create_dir_all(&output_dir).map_err(|e| format!("无法创建输出目录：{e}"))?;

    let task_id = req
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("convert-{}", chrono::Utc::now().timestamp_millis()));
    let cleanup_id = task_id.clone();
    let flag = Arc::new(AtomicBool::new(false));
    cancel_map()
        .lock()
        .map_err(|e| e.to_string())?
        .insert(task_id.clone(), flag.clone());

    let emit_task = task_id.clone();
    let total = req.files.len();

    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut skipped = 0usize;
        let mut errors = Vec::new();
        let mut outputs = Vec::new();
        let bg = parse_bg(&req.settings.background);
        let target = req.settings.target_format.as_str();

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

            let single: Result<bool, (String, String)> = (|| {
                let (img, fmt) = read_image(&source).map_err(|e| ("DECODE_FAILED".into(), e))?;
                // 目标与输入相同且未启用颜色调整 -> 无需转换，跳过不重复输出。
                if fmt == target && !req.settings.adjust {
                    return Ok(true);
                }
                let adjusted = adjust_colors(img, &req.settings);
                let encoded = encode_image(&adjusted, target, req.settings.quality, bg)
                    .map_err(|e| ("ENCODE_FAILED".into(), e))?;
                let stem = output_stem(&source, &req.settings.naming, target);
                let (dest, exists) =
                    unique_dest(&output_dir, &stem, target_ext(target), &req.settings.conflict);
                if exists {
                    return Err(("TARGET_EXISTS".into(), "目标同名文件已存在，已跳过".into()));
                }
                write_atomic(&dest, &encoded, &task_id)
                    .map_err(|e| ("WRITE_FAILED".into(), e))?;
                outputs.push(dest.to_string_lossy().to_string());
                Ok(false)
            })();

            match single {
                Ok(true) => skipped += 1,
                Ok(false) => succeeded += 1,
                Err((code, message)) => {
                    failed += 1;
                    errors.push(ConvertError {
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

        let status = if failed == 0 {
            TaskStatus::Succeeded
        } else if succeeded > 0 {
            TaskStatus::Partial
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
                    .map(|e| AppError {
                        code: match e.code.as_str() {
                            "TARGET_EXISTS" => ErrorCode::TargetExists,
                            "DECODE_FAILED" => ErrorCode::UnsupportedFormat,
                            "WRITE_FAILED" => ErrorCode::OutputUnwritable,
                            _ => ErrorCode::Unknown,
                        },
                        message: e.message.clone(),
                        file: Some(e.file.clone()),
                        detail: Some(e.code.clone()),
                    })
                    .collect(),
            },
        );

        ConvertResult {
            task_id: emit_task,
            output_dir: output_dir.to_string_lossy().to_string(),
            total,
            succeeded,
            failed,
            skipped,
            errors,
            outputs,
        }
    })
    .await
    .map_err(|e| e.to_string());

    cancel_map().lock().map_err(|e| e.to_string())?.remove(&cleanup_id);
    result
}

/* ==================== 测试 ==================== */

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageReader;
    use std::io::Cursor;

    fn settings() -> ConvertSettings {
        ConvertSettings {
            target_format: "png".into(),
            quality: 82,
            background: "#ffffff".into(),
            naming: "keep".into(),
            conflict: "number".into(),
            adjust: false,
            brightness: 0,
            contrast: 1.0,
            saturation: 1.0,
        }
    }

    fn sample() -> DynamicImage {
        DynamicImage::ImageRgba8(image::RgbaImage::from_fn(60, 40, |x, y| {
            image::Rgba([((x * 4) % 256) as u8, ((y * 6) % 256) as u8, 100, 255])
        }))
    }

    #[test]
    fn default_adjust_keeps_image_unchanged() {
        let img = sample();
        let before = img.to_rgba8().into_raw();
        let out = adjust_colors(img, &settings());
        assert_eq!(out.to_rgba8().into_raw(), before, "默认参数不应改变原图");
    }

    #[test]
    fn brightness_contrast_saturation_take_effect() {
        let mut s = settings();
        s.adjust = true;
        s.brightness = 20;
        let bright = adjust_colors(sample(), &s).to_rgba8().into_raw();
        assert_ne!(bright, sample().to_rgba8().into_raw(), "亮度应生效");

        let mut s2 = settings();
        s2.adjust = true;
        s2.saturation = 0.0;
        let gray = adjust_colors(sample(), &s2).to_rgba8().into_raw();
        let original = sample().to_rgba8().into_raw();
        // 饱和度 0 时 R=G=B（灰度），alpha 不变。
        for p in gray.chunks_exact(4) {
            assert_eq!(p[0], p[1]);
            assert_eq!(p[1], p[2]);
        }
        assert_ne!(gray, original, "饱和度应生效");
    }

    #[test]
    fn adjust_preserves_alpha() {
        let mut s = settings();
        s.adjust = true;
        s.brightness = 30;
        s.saturation = 1.5;
        let img = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(20, 20, |x, y| {
            image::Rgba([200, 100, 50, (x + y) as u8])
        }));
        let before_alpha: Vec<u8> = img.to_rgba8().pixels().map(|p| p[3]).collect();
        let out = adjust_colors(img, &s).to_rgba8();
        let after_alpha: Vec<u8> = out.pixels().map(|p| p[3]).collect();
        assert_eq!(before_alpha, after_alpha, "颜色调整不应改动 alpha");
    }

    #[test]
    fn naming_rules() {
        let src = Path::new("/tmp/photo.jpg");
        assert_eq!(output_stem(src, "keep", "png"), "photo");
        assert_eq!(output_stem(src, "suffix", "png"), "photo-png");
    }

    #[test]
    fn all_targets_encode_after_adjust() {
        let mut s = settings();
        s.adjust = true;
        s.brightness = 10;
        let adjusted = adjust_colors(sample(), &s);
        for target in ["png", "jpeg", "webp"] {
            let bytes = encode_image(&adjusted, target, 82, [255, 255, 255]).unwrap();
            assert!(!bytes.is_empty(), "{target} 输出为空");
            let decoded = ImageReader::new(Cursor::new(bytes))
                .with_guessed_format()
                .unwrap()
                .decode()
                .unwrap();
            assert_eq!(decoded.dimensions(), (60, 40), "{target} 尺寸异常");
        }
    }

    #[test]
    fn target_extension_is_lowercase() {
        assert_eq!(target_ext("png"), "png");
        assert_eq!(target_ext("jpeg"), "jpg");
        assert_eq!(target_ext("webp"), "webp");
        // 过滤输入大小写由命令层校验；这里保证输出恒为小写。
        assert_eq!(target_ext("JPEG"), "img");
    }
}
