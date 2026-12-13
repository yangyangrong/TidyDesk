//! 证件照换背景：纯色背景连通域抠图 + 换色（不含 AI 模型）。
//!
//! 适用范围：白/蓝/红等单色背景的标准证件照。原理：
//! 1) 采样四角与边缘中段像素，取各通道中位数作为背景色估计；
//! 2) 计算每个像素与背景色的 RGB 距离，从图片四条边出发做 BFS，
//!    只把「与边缘连通且颜色接近背景」的像素标记为背景；这样人物身上
//!    与背景同色但不连通边缘的区域（如白衬衫）不会被误抠；
//! 3) 对人物 alpha 做盒式模糊羽化软边；
//! 4) 按 alpha 把人物合成到目标背景色上。
//!
//! 局限：复杂/渐变背景、发丝边缘效果一般；本模块不承诺智能抠图效果。

use crate::contract::{
    Progress, TaskResult, TaskStatus, EVENT_TASK_PROGRESS, EVENT_TASK_RESULT,
};
use crate::image_compress::{
    cancel_map, encode_image, ext_of, parse_bg, read_image, thumbnail_url, unique_dest, write_atomic,
};
use image::{DynamicImage, GrayImage, Luma, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::Duration,
};
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use tauri::{Emitter, Manager};

/* ==================== 请求与响应 ==================== */

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PortraitSettings {
    /// 目标背景色 #RRGGBB。
    pub background: String,
    /// 颜色容差 0..100（越大抠掉越多）。
    pub tolerance: u8,
    /// 边缘羽化半径 0..5（像素）。
    pub feather: u8,
    /// 重新编码质量 1..100。
    pub quality: u8,
    /// number：编号避免同名；skip：跳过同名。
    pub conflict: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortraitRequest {
    pub files: Vec<String>,
    pub output_dir: String,
    pub task_id: Option<String>,
    #[serde(flatten)]
    pub settings: PortraitSettings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortraitEstimate {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    /// 换背景后的样例预览（data URL）。
    pub preview: String,
    /// 检测到的背景色 #RRGGBB。
    pub detected_bg: String,
    /// 被判定为背景的像素占比 0..1。
    pub background_ratio: f32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortraitError {
    pub file: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortraitResult {
    pub task_id: String,
    pub output_dir: String,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub errors: Vec<PortraitError>,
    pub outputs: Vec<String>,
}

/* ==================== 抠图与合成 ==================== */

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// 采样四角 + 四边中段的像素，逐通道取中位数作为背景色估计。
fn sample_bg_color(img: &RgbaImage) -> [u8; 3] {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return [255, 255, 255];
    }
    let block = 8u32.min(w).min(h);
    let regions = [
        (0u32, 0u32),
        (w.saturating_sub(block), 0),
        (0, h.saturating_sub(block)),
        (w.saturating_sub(block), h.saturating_sub(block)),
        (w.saturating_sub(block) / 2, 0),
        (w.saturating_sub(block) / 2, h.saturating_sub(block)),
        (0, h.saturating_sub(block) / 2),
        (w.saturating_sub(block), h.saturating_sub(block) / 2),
    ];
    let mut rs = Vec::new();
    let mut gs = Vec::new();
    let mut bs = Vec::new();
    let step = 2u32;
    for (rx, ry) in regions {
        let mut y = ry;
        while y < (ry + block).min(h) {
            let mut x = rx;
            while x < (rx + block).min(w) {
                let p = img.get_pixel(x, y);
                rs.push(p[0]);
                gs.push(p[1]);
                bs.push(p[2]);
                x += step;
            }
            y += step;
        }
    }
    if rs.is_empty() {
        return [255, 255, 255];
    }
    rs.sort_unstable();
    gs.sort_unstable();
    bs.sort_unstable();
    let m = rs.len() / 2;
    [rs[m], gs[m], bs[m]]
}

/// 盒式模糊（可分离），用于羽化 alpha 软边。
fn box_blur(alpha: &mut [u8], w: u32, h: u32, radius: u32) {
    if radius == 0 || w == 0 || h == 0 {
        return;
    }
    let r = radius as i32;
    let mut tmp = alpha.to_vec();
    // 水平
    for y in 0..h {
        let row = (y * w) as usize;
        for x in 0..w {
            let mut sum = 0u32;
            let mut cnt = 0u32;
            for dx in -r..=r {
                let nx = x as i32 + dx;
                if nx >= 0 && nx < w as i32 {
                    sum += alpha[row + nx as usize] as u32;
                    cnt += 1;
                }
            }
            tmp[row + x as usize] = (sum / cnt.max(1)) as u8;
        }
    }
    // 垂直
    for x in 0..w {
        for y in 0..h {
            let mut sum = 0u32;
            let mut cnt = 0u32;
            for dy in -r..=r {
                let ny = y as i32 + dy;
                if ny >= 0 && ny < h as i32 {
                    sum += tmp[(ny as u32 * w + x) as usize] as u32;
                    cnt += 1;
                }
            }
            alpha[(y * w + x) as usize] = (sum / cnt.max(1)) as u8;
        }
    }
}

/// 纯色背景连通域抠图（MODNet 不可用时的回退方案）。
fn pure_color_replace_bg(img: RgbaImage, s: &PortraitSettings) -> (RgbaImage, [u8; 3], f32) {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return (img, [255, 255, 255], 0.0);
    }
    let n = (w * h) as usize;
    let bg = sample_bg_color(&img);
    // tolerance 0..100 映射为 RGB 距离阈值 0..150。
    let thr = s.tolerance.min(100) as f32 * 1.5;
    let thr2 = thr * thr;

    // 人物 alpha：255=人物，0=背景。
    let mut alpha = vec![255u8; n];
    let mut visited = vec![false; n];
    let mut stack: Vec<u32> = Vec::new();

    let dist2 = |x: u32, y: u32| -> f32 {
        let p = img.get_pixel(x, y);
        let dr = p[0] as f32 - bg[0] as f32;
        let dg = p[1] as f32 - bg[1] as f32;
        let db = p[2] as f32 - bg[2] as f32;
        dr * dr + dg * dg + db * db
    };

    // 从四条边初始化 BFS 种子（只收接近背景色的像素）。
    for x in 0..w {
        for y in [0u32, h - 1] {
            let i = (y * w + x) as usize;
            if !visited[i] && dist2(x, y) <= thr2 {
                visited[i] = true;
                stack.push(i as u32);
            }
        }
    }
    for y in 0..h {
        for x in [0u32, w - 1] {
            let i = (y * w + x) as usize;
            if !visited[i] && dist2(x, y) <= thr2 {
                visited[i] = true;
                stack.push(i as u32);
            }
        }
    }

    // 连通域扩散，标记背景为 alpha=0。
    let mut bg_count = 0usize;
    while let Some(iu) = stack.pop() {
        let i = iu as usize;
        if alpha[i] == 0 {
            continue;
        }
        alpha[i] = 0;
        bg_count += 1;
        let x = (i % w as usize) as u32;
        let y = (i / w as usize) as u32;
        let neighbors = [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ];
        for (nx, ny) in neighbors {
            if nx < w && ny < h {
                let ni = (ny * w + nx) as usize;
                if !visited[ni] && dist2(nx, ny) <= thr2 {
                    visited[ni] = true;
                    stack.push(ni as u32);
                }
            }
        }
    }

    let ratio = bg_count as f32 / n as f32;

    // 羽化软边。
    box_blur(&mut alpha, w, h, s.feather.min(5) as u32);

    // 合成到目标背景色。
    let target = parse_bg(&s.background);
    let mut out = RgbaImage::new(w, h);
    for i in 0..n {
        let a = alpha[i] as f32 / 255.0;
        let p = img.get_pixel((i % w as usize) as u32, (i / w as usize) as u32);
        let r = (p[0] as f32 * a + target[0] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
        let g = (p[1] as f32 * a + target[1] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
        let b = (p[2] as f32 * a + target[2] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
        out.put_pixel(
            (i % w as usize) as u32,
            (i / w as usize) as u32,
            Rgba([r, g, b, 255]),
        );
    }
    (out, bg, ratio)
}

/* ==================== MODNet 人像分割 ==================== */

/// ONNX Runtime 会话（推理引擎来自预编译 dylib，不参与本项目编译）。
/// `run` 需要 `&mut self`，因此外面套 Mutex 串行化推理。
struct MatteEngine {
    _env: ort::environment::Environment,
    session: Session,
}
static MATTE_MODEL: OnceLock<Option<Mutex<MatteEngine>>> = OnceLock::new();
const MATTE_SIZE: u32 = 512;

/// 定位 onnxruntime 动态库：装包后 resource 优先，开发时走源码目录。
fn runtime_lib(app: &tauri::AppHandle) -> Option<PathBuf> {
    let name = if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(v) = std::env::var("ORT_DYLIB_PATH") {
        if !v.trim().is_empty() {
            cands.push(PathBuf::from(v));
        }
    }
    if let Ok(dir) = app.path().resource_dir() {
        cands.push(dir.join("libs").join(name));
        cands.push(dir.join("_up_/libs").join(name));
    }
    cands.push(PathBuf::from("libs").join(name));
    cands.push(PathBuf::from("../libs").join(name));
    cands.push(PathBuf::from("src-tauri/libs").join(name));
    cands.into_iter().find(|p| p.exists())
}

/// 定位模型文件：优先安装包内 resource，其次开发目录。
fn model_file(app: &tauri::AppHandle) -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = app.path().resource_dir() {
        cands.push(dir.join("models/modnet.onnx"));
        cands.push(dir.join("_up_/models/modnet.onnx"));
    }
    cands.push(PathBuf::from("models/modnet.onnx"));
    cands.push(PathBuf::from("../models/modnet.onnx"));
    cands.push(PathBuf::from("src-tauri/models/modnet.onnx"));
    cands.into_iter().find(|p| p.exists())
}

/// 懒加载并缓存推理会话（首次 dlopen 运行时 + 建图，约 1~2 秒）。
fn get_matte_model(app: &tauri::AppHandle) -> Option<&'static Mutex<MatteEngine>> {
    MATTE_MODEL
        .get_or_init(|| {
            let lib = runtime_lib(app)?;
            let env = ort::init_from(&lib).ok()?.build().ok()?;
            let p = model_file(app)?;
            let session = Session::builder(&env)
                .ok()?
                .with_optimization_level(GraphOptimizationLevel::Level3)
                .ok()?
                .with_intra_threads(2)
                .ok()?
                .commit_from_file(&p)
                .ok()?;
            Some(Mutex::new(MatteEngine {
                _env: env,
                session,
            }))
        })
        .as_ref()
}

/// 用 MODNet 推理人像 alpha（0..1，已 resize 回原尺寸）。
fn infer_matte(img: &RgbaImage, engine: &Mutex<MatteEngine>) -> Option<Vec<f32>> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let s = MATTE_SIZE as usize;
    let small = image::imageops::resize(
        img,
        MATTE_SIZE,
        MATTE_SIZE,
        image::imageops::FilterType::Triangle,
    );
    // NCHW, 归一化到 [-1,1]
    let mut data = vec![0f32; 3 * s * s];
    for y in 0..s {
        for x in 0..s {
            let px = small.get_pixel(x as u32, y as u32);
            for c in 0..3 {
                data[(c * s + y) * s + x] = px[c] as f32 / 255.0 * 2.0 - 1.0;
            }
        }
    }
    let input =
        ort::value::Tensor::from_array(([1usize, 3, s, s], data.into_boxed_slice())).ok()?;
    let mut guard = engine.lock().ok()?;
    let outputs = guard.session.run(ort::inputs![input]).ok()?;
    let (_shape, values) = outputs[0].try_extract_tensor::<f32>().ok()?;
    if values.len() < s * s {
        return None;
    }
    let mut mask = GrayImage::new(MATTE_SIZE, MATTE_SIZE);
    for (i, v) in values.iter().take(s * s).enumerate() {
        mask.put_pixel(
            (i % s) as u32,
            (i / s) as u32,
            Luma([(v.clamp(0.0, 1.0) * 255.0) as u8]),
        );
    }
    let resized = image::imageops::resize(&mask, w, h, image::imageops::FilterType::Triangle);
    let mut alpha = vec![0f32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            alpha[(y * w + x) as usize] = resized.get_pixel(x, y)[0] as f32 / 255.0;
        }
    }
    Some(alpha)
}

fn compose_with_alpha(img: &RgbaImage, alpha: &[f32], target: [u8; 3]) -> RgbaImage {
    let (w, h) = (img.width(), img.height());
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let a = alpha.get(i).copied().unwrap_or(0.0);
            let p = img.get_pixel(x, y);
            let r = (p[0] as f32 * a + target[0] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let g = (p[1] as f32 * a + target[1] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let b = (p[2] as f32 * a + target[2] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            out.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    out
}

/// 统一入口：优先 MODNet 人像分割；模型不可用时回退纯色抠图。
fn replace_bg(
    img: RgbaImage,
    s: &PortraitSettings,
    model: Option<&Mutex<MatteEngine>>,
) -> (RgbaImage, [u8; 3], f32) {
    if let Some(model) = model {
        if let Some(alpha) = infer_matte(&img, model) {
            let n = alpha.len().max(1);
            let fg = alpha.iter().filter(|&&a| a >= 0.5).count() as f32;
            let bg = sample_bg_color(&img);
            let out = compose_with_alpha(&img, &alpha, parse_bg(&s.background));
            return (out, bg, 1.0 - fg / n as f32);
        }
    }
    pure_color_replace_bg(img, s)
}

/* ==================== 命令 ==================== */

#[tauri::command]
pub async fn estimate_portrait(
    app: tauri::AppHandle,
    file: String,
    settings: PortraitSettings,
) -> Result<PortraitEstimate, String> {
    let model = get_matte_model(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(&file);
        let (img, _fmt) = read_image(&path)?;
        let (ow, oh) = (img.width(), img.height());
        let small = img.thumbnail(720, 720).to_rgba8();
        let (out, bg, ratio) = replace_bg(small, &settings, model);
        let png = encode_image(&DynamicImage::ImageRgba8(out), "png", 100, [255, 255, 255])?;
        let preview = thumbnail_url(&png, 360).unwrap_or_default();
        Ok(PortraitEstimate {
            bytes: png.len() as u64,
            width: ow,
            height: oh,
            preview,
            detected_bg: hex(bg),
            background_ratio: ratio,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn change_portrait_bg(
    app: tauri::AppHandle,
    req: PortraitRequest,
) -> Result<PortraitResult, String> {
    if req.files.is_empty() {
        return Err("请先选择图片".into());
    }
    let output_dir = PathBuf::from(&req.output_dir);
    fs::create_dir_all(&output_dir).map_err(|e| format!("无法创建输出目录：{e}"))?;

    let task_id = req
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("portrait-{}", chrono::Utc::now().timestamp_millis()));
    let flag = Arc::new(AtomicBool::new(false));
    cancel_map()
        .lock()
        .map_err(|e| e.to_string())?
        .insert(task_id.clone(), flag.clone());

    let model = get_matte_model(&app);
    let emit_task = task_id.clone();
    let total = req.files.len();

    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut skipped = 0usize;
        let mut errors = Vec::new();
        let mut outputs = Vec::new();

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
                let rgba = img.to_rgba8();
                let (out, _bg, _ratio) = replace_bg(rgba, &req.settings, model);
                let encoded = encode_image(
                    &DynamicImage::ImageRgba8(out),
                    &fmt,
                    req.settings.quality.clamp(1, 100),
                    parse_bg(&req.settings.background),
                )
                .map_err(|e| ("ENCODE_FAILED".into(), e))?;
                let stem = source
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "image".into());
                let (dest, exists) =
                    unique_dest(&output_dir, &stem, ext_of(&fmt), &req.settings.conflict);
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
                    errors.push(PortraitError {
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

        PortraitResult {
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




