//! 图片加水印：Rust 本地实现（ab_glyph + imageproc），源文件只读，输出独立目录。
//!
//! 文字水印支持：字号（相对短边百分比）、颜色、不透明度、九宫格位置、平铺、旋转、边距。
//! 字体使用系统 CJK 字体（macOS/Windows/Linux 常见路径），找不到则明确报错。
//!
//! 绘制策略：先把文字渲染到一层「目标色 + 抗锯齿 alpha」的图上（RGB 统一为目标色，
//! alpha 为字形覆盖率），再做旋转/平铺叠加。这样绕开了 draw_text 对透明背景做
//! 预乘导致的颜色偏暗问题，旋转插值也只混合 alpha，边缘干净。

use crate::contract::{
    Progress, TaskResult, TaskStatus, EVENT_TASK_PROGRESS, EVENT_TASK_RESULT,
};
use crate::image_compress::{
    cancel_map, encode_image, ext_of, parse_bg, read_image, thumbnail_url, unique_dest, write_atomic,
};
use ab_glyph::{FontVec, PxScale};
use image::{DynamicImage, Rgba, RgbaImage};
use imageproc::drawing::{draw_text_mut, text_size};
use imageproc::geometric_transformations::{rotate_about_center, Interpolation};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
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
pub struct WatermarkSettings {
    /// 水印文字。
    pub text: String,
    /// 字号：相对图片短边的百分比（如 4 表示 4%）。
    pub font_scale: f32,
    /// #RRGGBB 文字颜色。
    pub color: String,
    /// 不透明度 0..100。
    pub opacity: u8,
    /// 位置：九宫格或 tile。
    pub position: String,
    /// 水印文字旋转角度（度），-90..90。
    pub rotation: i32,
    /// 图片本身旋转：0 / 90 / 180 / 270（顺时针）。
    pub image_rotation: i32,
    /// 平铺间距：相对字号倍数（position=tile 时生效）。
    pub gap_scale: f32,
    /// 非平铺时的边距：相对短边百分比。
    pub margin_scale: f32,
    /// 重新编码质量 1..100。
    pub quality: u8,
    /// number：编号避免同名；skip：跳过同名。
    pub conflict: String,
}

/// 单个输入文件及其独立旋转角度（每张图可不同）。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkFileItem {
    pub path: String,
    /// 该图片的旋转角度：0 / 90 / 180 / 270。
    pub rotation: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkRequest {
    pub files: Vec<WatermarkFileItem>,
    pub output_dir: String,
    pub task_id: Option<String>,
    #[serde(flatten)]
    pub settings: WatermarkSettings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkEstimate {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    /// 加水印后的样例预览（data URL）。
    pub preview: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkError {
    pub file: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkResult {
    pub task_id: String,
    pub output_dir: String,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub errors: Vec<WatermarkError>,
    pub outputs: Vec<String>,
}

/* ==================== 字体 ==================== */

/// 加载系统 CJK 字体（优先单文件 ttf，再尝试 ttc 第 0 个 face）。
fn load_font() -> Result<FontVec, String> {
    // 常见系统字体候选路径，按优先级排列。
    let candidates: &[&str] = &[
        // macOS
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "/System/Library/Fonts/Supplemental/Songti.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        // Windows
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
        // Linux
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    for p in candidates {
        if let Ok(data) = fs::read(p) {
            if let Ok(font) = FontVec::try_from_vec_and_index(data, 0) {
                return Ok(font);
            }
        }
    }
    Err("未找到可用的系统中文字体，暂无法生成文字水印".into())
}

/* ==================== 绘制 ==================== */

/// 标准 over 合成（非预乘）：把 layer 半透明叠加到 dst 的 (ox,oy)。
fn blend_over(dst: &mut RgbaImage, layer: &RgbaImage, ox: i32, oy: i32, opacity: f32) {
    let (dw, dh) = (dst.width() as i32, dst.height() as i32);
    for (x, y, p) in layer.enumerate_pixels() {
        let sa = (p[3] as f32 / 255.0) * opacity;
        if sa <= 0.0 {
            continue;
        }
        let tx = ox + x as i32;
        let ty = oy + y as i32;
        if tx < 0 || ty < 0 || tx >= dw || ty >= dh {
            continue;
        }
        let d = dst.get_pixel_mut(tx as u32, ty as u32);
        let da = d[3] as f32 / 255.0;
        let oa = sa + da * (1.0 - sa);
        for c in 0..3 {
            let v = if oa > 0.0 {
                (p[c] as f32 * sa + d[c] as f32 * da * (1.0 - sa)) / oa
            } else {
                0.0
            };
            d[c] = v.round().clamp(0.0, 255.0) as u8;
        }
        d[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

/// 九宫格定位：返回水印图层左上角坐标。
fn position_xy(pos: &str, w: u32, h: u32, bu: i32, margin: i32) -> (i32, i32) {
    let wi = w as i32;
    let hi = h as i32;
    let cx = (wi - bu) / 2;
    let cy = (hi - bu) / 2;
    match pos {
        "top-left" => (margin, margin),
        "top" => (cx, margin),
        "top-right" => (wi - bu - margin, margin),
        "left" => (margin, cy),
        "center" => (cx, cy),
        "right" => (wi - bu - margin, cy),
        "bottom-left" => (margin, hi - bu - margin),
        "bottom" => (cx, hi - bu - margin),
        _ => (wi - bu - margin, hi - bu - margin),
    }
}

/// 在 RGBA 图上叠加文字水印。
fn apply_watermark(img: RgbaImage, s: &WatermarkSettings, font: &FontVec) -> RgbaImage {
    let text = s.text.trim();
    let opacity = (s.opacity.min(100) as f32) / 100.0;
    if text.is_empty() || opacity <= 0.0 {
        return img;
    }
    // 先按用户设置旋转图片本身（90° 步进，无损、不产生空白边）。
    let mut img = match s.image_rotation.rem_euclid(360) {
        90 => image::imageops::rotate90(&img),
        180 => image::imageops::rotate180(&img),
        270 => image::imageops::rotate270(&img),
        _ => img,
    };
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return img;
    }
    let short = w.min(h) as f32;
    let px = (short * s.font_scale.max(0.1) / 100.0).clamp(8.0, 8192.0);
    let scale = PxScale::from(px);
    let (tw, th) = text_size(scale, font, text);
    if tw == 0 || th == 0 {
        return img;
    }
    let color = parse_bg(&s.color);

    // 图层需容纳旋转后的完整文字（对角线），再加少量 padding。
    let diag = (tw as f32).hypot(th as f32);
    let bu = (diag.ceil() as u32 + 8).max(tw.max(th) + 4);
    let transparent = Rgba([color[0], color[1], color[2], 0]);

    let mut layer = RgbaImage::from_pixel(bu, bu, transparent);
    let x0 = ((bu as f32 - tw as f32) / 2.0).round() as i32;
    let y0 = ((bu as f32 - th as f32) / 2.0).round() as i32;
    // 用白色绘制，之后把 RGB 统一改为目标色，只保留 alpha（覆盖率）。
    draw_text_mut(&mut layer, Rgba([255, 255, 255, 255]), x0, y0, scale, font, text);
    for p in layer.pixels_mut() {
        p[0] = color[0];
        p[1] = color[1];
        p[2] = color[2];
    }

    let layer = if s.rotation.abs() >= 1 {
        let theta = (s.rotation as f32).to_radians();
        rotate_about_center(&layer, theta, Interpolation::Bilinear, transparent)
    } else {
        layer
    };

    if s.position == "tile" {
        let gap = (px * s.gap_scale.max(1.0)).max(4.0) as i32;
        let step = bu as i32 + gap;
        let start = -(bu as i32) / 2;
        let mut y = start;
        while y < h as i32 + step {
            let mut x = start;
            while x < w as i32 + step {
                blend_over(&mut img, &layer, x, y, opacity);
                x += step;
            }
            y += step;
        }
    } else {
        let margin = (short * s.margin_scale.max(0.0) / 100.0) as i32;
        let (lx, ly) = position_xy(&s.position, w, h, bu as i32, margin);
        blend_over(&mut img, &layer, lx, ly, opacity);
    }
    img
}

/* ==================== 命令 ==================== */

#[tauri::command]
pub async fn estimate_watermark(
    file: String,
    settings: WatermarkSettings,
) -> Result<WatermarkEstimate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let font = load_font()?;
        let path = PathBuf::from(&file);
        let (img, _fmt) = read_image(&path)?;
        let (ow, oh) = (img.width(), img.height());
        // 返回旋转后的显示尺寸（90°/270° 交换宽高）。
        let rot = settings.image_rotation.rem_euclid(360);
        let (rw, rh) = if rot % 180 == 90 { (oh, ow) } else { (ow, oh) };
        // 缩略后加印，预览更快且相对尺寸一致。
        let small = img.thumbnail(720, 720).to_rgba8();
        let out = apply_watermark(small, &settings, &font);
        let png = encode_image(&DynamicImage::ImageRgba8(out), "png", 100, [255, 255, 255])?;
        let preview = thumbnail_url(&png, 360).unwrap_or_default();
        Ok(WatermarkEstimate {
            bytes: png.len() as u64,
            width: rw,
            height: rh,
            preview,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn watermark_images(
    app: tauri::AppHandle,
    req: WatermarkRequest,
) -> Result<WatermarkResult, String> {
    if req.files.is_empty() {
        return Err("请先选择图片".into());
    }
    if req.settings.text.trim().is_empty() {
        return Err("请先输入水印文字".into());
    }
    let font = load_font()?;
    let output_dir = PathBuf::from(&req.output_dir);
    fs::create_dir_all(&output_dir).map_err(|e| format!("无法创建输出目录：{e}"))?;

    let task_id = req
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("watermark-{}", chrono::Utc::now().timestamp_millis()));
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

        for (i, item) in req.files.iter().enumerate() {
            if flag.load(Ordering::SeqCst) {
                skipped += total - i;
                break;
            }
            let source = PathBuf::from(&item.path);
            let name = source
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| item.path.clone());

            let single: Result<bool, (String, String)> = (|| {
                let (img, fmt) = read_image(&source).map_err(|e| ("DECODE_FAILED".into(), e))?;
                let rgba = img.to_rgba8();
                // 每张图使用各自的旋转角度，其余水印设置共用。
                let mut st = req.settings.clone();
                st.image_rotation = item.rotation;
                let stamped = apply_watermark(rgba, &st, &font);
                let encoded = encode_image(
                    &DynamicImage::ImageRgba8(stamped),
                    &fmt,
                    req.settings.quality.clamp(1, 100),
                    parse_bg(&req.settings.color),
                )
                .map_err(|e| ("ENCODE_FAILED".into(), e))?;
                let stem = source
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "image".into());
                let ext = ext_of(&fmt);
                let (dest, exists) =
                    unique_dest(&output_dir, &stem, ext, &req.settings.conflict);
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
                    errors.push(WatermarkError {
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
                status,
                outputs: outputs.clone(),
                failed: Vec::new(),
            },
        );

        if let Ok(mut map) = cancel_map().lock() {
            map.remove(&task_id);
        }

        WatermarkResult {
            task_id,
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
    .map_err(|e| e.to_string())?;

    Ok(result)
}


