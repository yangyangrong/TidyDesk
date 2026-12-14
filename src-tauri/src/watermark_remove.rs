//! 图片去水印：用户在画布上框选/涂抹水印区域，本地做像素修复。
//!
//! 设计边界：
//! - 不使用 AI 模型，不联网，不引入新的动态库；修复算法为纯 Rust 实现。
//! - 掩码用 0..1 归一化坐标保存，因此同一处框选可以按比例套用到整批图片。
//! - 只能“猜”被遮挡处的背景：小面积、纯色或重复纹理效果好；大面积复杂纹理会有拖影，
//!   界面需要明确提示，不能宣传为无损还原。
//! - 输出走独立目录 + 唯一文件名 + 原子写入，源文件始终不动。

use crate::contract::{Progress, TaskResult, TaskStatus, EVENT_TASK_PROGRESS, EVENT_TASK_RESULT};
use crate::image_compress::{
    encode_image, ext_of, parse_bg, read_image, thumbnail_url, unique_dest, write_atomic,
};
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering as CmpOrdering,
    collections::BinaryHeap,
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
pub struct MaskRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MaskPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MaskStroke {
    pub points: Vec<MaskPoint>,
    /// 相对图片短边的半径（0.01 = 短边 1%）。
    pub radius: f32,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct RemoveMask {
    pub rects: Vec<MaskRect>,
    pub strokes: Vec<MaskStroke>,
}

impl RemoveMask {
    fn is_empty(&self) -> bool {
        self.rects.is_empty() && self.strokes.is_empty()
    }
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RemoveSettings {
    pub mask: RemoveMask,
    /// 重新编码质量 1..100。
    pub quality: u8,
    /// number：编号避免同名；skip：跳过同名。
    pub conflict: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveRequest {
    pub files: Vec<String>,
    pub output_dir: String,
    pub task_id: Option<String>,
    #[serde(flatten)]
    pub settings: RemoveSettings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveEstimate {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    /// 修复后的样例预览（data URL）。
    pub preview: String,
    /// 被选中的像素占比 0..1。
    pub mask_ratio: f32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveError {
    pub file: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveResult {
    pub task_id: String,
    pub output_dir: String,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub errors: Vec<RemoveError>,
    pub outputs: Vec<String>,
}

/* ==================== 掩码栅格化 ==================== */

fn fill_disk(mask: &mut [bool], w: u32, h: u32, cx: f32, cy: f32, r: f32) {
    if r <= 0.0 {
        return;
    }
    let r2 = r * r;
    let x0 = (cx - r).floor().max(0.0) as u32;
    let x1 = (cx + r).ceil().min(w as f32 - 1.0) as u32;
    let y0 = (cy - r).floor().max(0.0) as u32;
    let y1 = (cy + r).ceil().min(h as f32 - 1.0) as u32;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            if dx * dx + dy * dy <= r2 {
                mask[(y as usize) * w as usize + x as usize] = true;
            }
        }
    }
}

/// 归一化坐标 → 像素掩码。画笔按短边换算半径，沿线段密集采样成圆。
fn rasterize_mask(w: u32, h: u32, spec: &RemoveMask) -> Vec<bool> {
    let n = (w as usize).saturating_mul(h as usize);
    let mut mask = vec![false; n];
    if n == 0 || spec.is_empty() {
        return mask;
    }
    let short = w.min(h) as f32;

    for r in &spec.rects {
        let x0 = (r.x.min(1.0).max(0.0) * w as f32).floor().max(0.0) as u32;
        let y0 = (r.y.min(1.0).max(0.0) * h as f32).floor().max(0.0) as u32;
        let x1 = ((r.x + r.w).min(1.0).max(0.0) * w as f32)
            .ceil()
            .min(w as f32) as u32;
        let y1 = ((r.y + r.h).min(1.0).max(0.0) * h as f32)
            .ceil()
            .min(h as f32) as u32;
        for y in y0..y1 {
            let row = y as usize * w as usize;
            for x in x0..x1 {
                mask[row + x as usize] = true;
            }
        }
    }

    for stroke in &spec.strokes {
        let radius = (stroke.radius * short).max(0.5);
        let pts = &stroke.points;
        if pts.len() == 1 {
            fill_disk(
                &mut mask,
                w,
                h,
                pts[0].x * w as f32,
                pts[0].y * h as f32,
                radius,
            );
            continue;
        }
        for pair in pts.windows(2) {
            let ax = pair[0].x * w as f32;
            let ay = pair[0].y * h as f32;
            let bx = pair[1].x * w as f32;
            let by = pair[1].y * h as f32;
            let steps = (((bx - ax).hypot(by - ay) / (radius * 0.5)).ceil() as usize).max(1);
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                fill_disk(
                    &mut mask,
                    w,
                    h,
                    ax + (bx - ax) * t,
                    ay + (by - ay) * t,
                    radius,
                );
            }
        }
    }
    mask
}

/* ==================== 像素修复 ==================== */

/// 二叉堆节点：按距离从小到大弹出，模拟从选区边界向内推进的波前。
#[derive(Copy, Clone, Debug)]
struct Node {
    d: f32,
    i: usize,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.i == other.i
    }
}

impl Eq for Node {}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrdering> {
        Some(self.cmp(other))
    }
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> CmpOrdering {
        other
            .d
            .total_cmp(&self.d)
            .then_with(|| other.i.cmp(&self.i))
    }
}

const NEIGHBORS: [(i32, i32, f32); 8] = [
    (-1, 0, 1.0),
    (1, 0, 1.0),
    (0, -1, 1.0),
    (0, 1, 1.0),
    (-1, -1, std::f32::consts::SQRT_2),
    (1, -1, std::f32::consts::SQRT_2),
    (-1, 1, std::f32::consts::SQRT_2),
    (1, 1, std::f32::consts::SQRT_2),
];

const FILL_RADIUS: i32 = 4;

/// 修复半径内的加权采样：越靠近波前来向、距离越近的像素权重越高。
/// 这样纯色/平滑区域会被自然延续，而不是简单地把边界颜色硬涂进去。
fn fill_pixel(out: &mut RgbaImage, dist: &[f32], filled: &[bool], w: u32, h: u32, x: u32, y: u32) {
    let i = y as usize * w as usize + x as usize;
    let d = dist[i];
    let at = |dx: i32, dy: i32| -> f32 {
        let nx = x as i32 + dx;
        let ny = y as i32 + dy;
        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
            return d + 10.0;
        }
        let v = dist[ny as usize * w as usize + nx as usize];
        if v.is_finite() {
            v
        } else {
            d + 10.0
        }
    };
    let gx = at(1, 0) - at(-1, 0);
    let gy = at(0, 1) - at(0, -1);
    let glen = gx.hypot(gy);

    let mut sr = 0f32;
    let mut sg = 0f32;
    let mut sb = 0f32;
    let mut total = 0f32;
    let mut nearest = None;
    let mut nearest_len = f32::MAX;

    for dy in -FILL_RADIUS..=FILL_RADIUS {
        for dx in -FILL_RADIUS..=FILL_RADIUS {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                continue;
            }
            let ni = ny as usize * w as usize + nx as usize;
            if !filled[ni] {
                continue;
            }
            let len = (dx * dx + dy * dy) as f32;
            if len > (FILL_RADIUS * FILL_RADIUS) as f32 {
                continue;
            }
            if len < nearest_len {
                nearest_len = len;
                nearest = Some(ni);
            }
            let dir = if glen > 1e-6 {
                // 距离场朝选区内部递增，所以“波前来向”与梯度方向相反。
                (-(dx as f32 * gx + dy as f32 * gy) / (len.sqrt() * glen)).max(0.0)
            } else {
                0.0
            };
            let weight = (0.25 + 0.75 * dir) / len;
            let p = out.get_pixel(nx as u32, ny as u32);
            sr += p[0] as f32 * weight;
            sg += p[1] as f32 * weight;
            sb += p[2] as f32 * weight;
            total += weight;
        }
    }

    let px = if total > 1e-6 {
        Rgba([
            (sr / total).round().clamp(0.0, 255.0) as u8,
            (sg / total).round().clamp(0.0, 255.0) as u8,
            (sb / total).round().clamp(0.0, 255.0) as u8,
            out.get_pixel(x, y)[3],
        ])
    } else if let Some(ni) = nearest {
        let p = out.get_pixel((ni % w as usize) as u32, (ni / w as usize) as u32);
        Rgba([p[0], p[1], p[2], out.get_pixel(x, y)[3]])
    } else {
        return;
    };
    out.put_pixel(x, y, px);
}

/// 从选区边界向内推进，逐像素填充。返回被修复像素占比。
fn inpaint(img: &mut RgbaImage, mask: &[bool]) -> f32 {
    let (w, h) = (img.width(), img.height());
    let n = (w as usize).saturating_mul(h as usize);
    if n == 0 || mask.len() != n {
        return 0.0;
    }
    let mut filled: Vec<bool> = mask.iter().map(|&m| !m).collect();
    let mut dist: Vec<f32> = vec![f32::MAX; n];
    let mut queued = vec![false; n];
    let mut heap = BinaryHeap::new();
    let mut count = 0usize;

    for (i, &m) in mask.iter().enumerate() {
        if !m {
            dist[i] = 0.0;
            continue;
        }
        count += 1;
        let x = (i % w as usize) as u32;
        let y = (i / w as usize) as u32;
        for (dx, dy, step) in NEIGHBORS {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                continue;
            }
            let ni = ny as usize * w as usize + nx as usize;
            if !mask[ni] && step < dist[i] {
                dist[i] = step;
            }
        }
        if dist[i].is_finite() {
            heap.push(Node { d: dist[i], i });
            queued[i] = true;
        }
    }

    // 整张图都被选中时没有可参考的背景，保持原样，不返回虚假的修复结果。
    if heap.is_empty() {
        return 0.0;
    }

    while let Some(node) = heap.pop() {
        let i = node.i;
        if !queued[i] || filled[i] {
            continue;
        }
        queued[i] = false;
        filled[i] = true;
        let x = (i % w as usize) as u32;
        let y = (i / w as usize) as u32;
        fill_pixel(img, &dist, &filled, w, h, x, y);

        for (dx, dy, step) in NEIGHBORS {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                continue;
            }
            let ni = ny as usize * w as usize + nx as usize;
            if filled[ni] || !mask[ni] {
                continue;
            }
            let nd = node.d + step;
            if nd < dist[ni] {
                dist[ni] = nd;
                heap.push(Node { d: nd, i: ni });
                queued[ni] = true;
            }
        }
    }

    count as f32 / n.max(1) as f32
}

/* ==================== 命令 ==================== */

#[tauri::command]
pub async fn estimate_remove_watermark(
    file: String,
    mask: RemoveMask,
) -> Result<RemoveEstimate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (img, _fmt) = read_image(&PathBuf::from(&file))?;
        let (ow, oh) = img.dimensions();
        let mut small = img.thumbnail(720, 720).to_rgba8();
        let m = rasterize_mask(small.width(), small.height(), &mask);
        if !m.iter().any(|&v| v) {
            return Err("请先在图片上框选或涂抹要去除的区域".into());
        }
        let ratio = inpaint(&mut small, &m);
        if ratio <= 0.0 {
            return Err("选区覆盖了整张图片，没有可用于修复的背景像素".into());
        }
        let png = encode_image(
            &DynamicImage::ImageRgba8(small),
            "png",
            100,
            [255, 255, 255],
        )?;
        let preview = thumbnail_url(&png, 360).unwrap_or_default();
        Ok(RemoveEstimate {
            bytes: png.len() as u64,
            width: ow,
            height: oh,
            preview,
            mask_ratio: ratio,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 由任务中心 adapter 调用；取消标志与 submit_task 共用同一份。
pub async fn run_remove(
    app: tauri::AppHandle,
    task_id: String,
    req: RemoveRequest,
    cancel: Arc<AtomicBool>,
) -> Result<RemoveResult, String> {
    if req.files.is_empty() {
        return Err("请先选择图片".into());
    }
    if req.settings.mask.is_empty() {
        return Err("请先框选或涂抹要去除的区域".into());
    }
    let output_dir = PathBuf::from(&req.output_dir);
    fs::create_dir_all(&output_dir).map_err(|e| format!("无法创建输出目录：{e}"))?;

    let tid = req
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| task_id.clone());
    let total = req.files.len();
    let emit_task = tid.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut skipped = 0usize;
        let mut errors = Vec::new();
        let mut outputs = Vec::new();

        for (i, src) in req.files.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                skipped += total - i;
                break;
            }
            let source = PathBuf::from(src);
            let name = source
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| src.clone());

            let single: Result<(), (String, String)> = (|| {
                let (img, fmt) = read_image(&source).map_err(|e| ("DECODE_FAILED".into(), e))?;
                let mut rgba = img.to_rgba8();
                let m = rasterize_mask(rgba.width(), rgba.height(), &req.settings.mask);
                if !m.iter().any(|&v| v) {
                    return Err(("EMPTY_MASK".into(), "选区超出图片范围".into()));
                }
                inpaint(&mut rgba, &m);
                let encoded = encode_image(
                    &DynamicImage::ImageRgba8(rgba),
                    &fmt,
                    req.settings.quality.clamp(1, 100),
                    parse_bg("#ffffff"),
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
                write_atomic(&dest, &encoded, &tid).map_err(|e| ("WRITE_FAILED".into(), e))?;
                outputs.push(dest.to_string_lossy().to_string());
                Ok(())
            })();

            match single {
                Ok(()) => succeeded += 1,
                Err((code, message)) => {
                    failed += 1;
                    errors.push(RemoveError {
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

        let status = if cancel.load(Ordering::SeqCst) {
            TaskStatus::Cancelled
        } else if failed == 0 {
            TaskStatus::Succeeded
        } else if succeeded > 0 {
            TaskStatus::Partial
        } else {
            TaskStatus::Failed
        };
        let _ = app.emit(
            EVENT_TASK_RESULT,
            TaskResult {
                task_id: emit_task,
                status,
                outputs: outputs.clone(),
                failed: Vec::new(),
            },
        );

        RemoveResult {
            task_id: tid,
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
    .map_err(|e| e.to_string())
}

/* ==================== 测试 ==================== */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_mask_is_normalized_and_clamped() {
        let mask = RemoveMask {
            rects: vec![MaskRect {
                x: 0.25,
                y: 0.25,
                w: 0.5,
                h: 0.5,
            }],
            strokes: Vec::new(),
        };
        let m = rasterize_mask(100, 100, &mask);
        assert!(!m[10 * 100 + 10]);
        assert!(m[50 * 100 + 50]);
        assert!(m[74 * 100 + 74]);
        assert!(!m[80 * 100 + 80]);
    }

    #[test]
    fn stroke_mask_draws_continuous_line() {
        let mask = RemoveMask {
            rects: Vec::new(),
            strokes: vec![MaskStroke {
                points: vec![MaskPoint { x: 0.1, y: 0.5 }, MaskPoint { x: 0.9, y: 0.5 }],
                radius: 0.02,
            }],
        };
        let m = rasterize_mask(100, 100, &mask);
        assert!(m[50 * 100 + 10]);
        assert!(m[50 * 100 + 50]);
        assert!(m[50 * 100 + 90]);
    }

    #[test]
    fn inpaint_fills_with_neighboring_color() {
        let mut img = RgbaImage::from_pixel(32, 32, Rgba([200, 100, 50, 255]));
        let mut mask = vec![false; 32 * 32];
        for y in 12..20 {
            for x in 12..20 {
                mask[y * 32 + x] = true;
                img.put_pixel(x as u32, y as u32, Rgba([0, 0, 0, 255]));
            }
        }
        let ratio = inpaint(&mut img, &mask);
        assert!((ratio - 64.0 / 1024.0).abs() < 1e-5);
        let p = img.get_pixel(16, 16);
        assert!(p[0] > 180 && p[1] > 80 && p[1] < 120);
    }
}
