//! Excel 合并模块（本地执行，纯 Rust：calamine 只读解析，rust_xlsxwriter 写出）。
//!
//! - probe_excel：只读探测每个工作簿的 sheet 列表、每个 sheet 的行列数与表头。
//! - merge：两种模式——append（按表头对齐追加到同一工作表）、sheets（每个文件独立 sheet）。
//! - 不修改输入文件；目标文件已存在时自动编号，避免覆盖。
//! - 公式按缓存值写出（calamine 读到的计算值），不解析公式本身。

use calamine::{open_workbook_auto, Data, Range, Reader};
use rust_xlsxwriter::{Workbook, Worksheet};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/* ============================ 契约类型 ============================ */

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetProbe {
    pub name: String,
    /// 数据行数（不含表头行）。
    pub rows: usize,
    /// 列数。
    pub cols: usize,
    /// 首行按字符串取出的表头（最多保留前 50 列）。
    pub headers: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcelProbe {
    pub path: String,
    pub name: String,
    pub bytes: u64,
    pub sheets: Vec<SheetProbe>,
    /// 探测错误信息（可为空）。
    pub error: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeExcelRequest {
    pub files: Vec<String>,
    /// 输出文件名（可含或不含 .xlsx 后缀）。为空时用默认名。
    pub output_name: String,
    /// 输出文件夹。为空时取第一个输入文件所在目录。
    pub output_dir: String,
    /// append：按表头对齐追加到同一工作表；sheets：每个文件独立 sheet。
    pub mode: String,
    /// 要合并的 sheet 名；为空表示取每个文件的第一个 sheet。
    pub sheet: String,
    /// 首行是否为表头（append 模式用于列对齐）。
    pub has_header: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetSegment {
    pub name: String,
    pub sheet: String,
    pub rows: usize,
    pub cols: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeExcelResult {
    pub task_id: String,
    pub output_path: String,
    pub output_dir: String,
    pub files_count: usize,
    pub total_rows: usize,
    pub total_cols: usize,
    pub bytes: u64,
    pub mode: String,
    pub segments: Vec<SheetSegment>,
}

/* ============================ 工具函数 ============================ */

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().to_string()
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().to_string()
}

/// 把 calamine 单元格值转成字符串（表头探测与列对齐键使用）。
/// 字符串去掉首尾空白；其余用 Data 的 Display（数值/日期均为可读值）。
fn data_to_key(d: &Data) -> String {
    match d {
        Data::String(s) => s.trim().to_string(),
        Data::Empty => String::new(),
        _ => d.to_string(),
    }
}

/// 读取一个工作簿里指定 sheet 的数据区域；sheet 为空取第一个。
fn read_sheet(path: &Path, sheet: &str) -> Result<(String, Range<Data>), String> {
    let mut book = open_workbook_auto(path)
        .map_err(|e| format!("无法读取工作簿：{e}"))?;
    let names = book.sheet_names().to_vec();
    if names.is_empty() {
        return Err("工作簿中没有工作表".into());
    }
    let picked = if sheet.trim().is_empty() {
        names[0].clone()
    } else if names.iter().any(|n| n == sheet) {
        sheet.to_string()
    } else {
        return Err(format!("找不到工作表「{}」（可选：{}）", sheet, names.join("、")));
    };
    let range = book.worksheet_range(&picked)
        .map_err(|e| format!("读取工作表「{picked}」失败：{e}"))?;
    Ok((picked, range))
}

/// 探测单个工作簿（只读）。
fn probe_one(path: &Path) -> ExcelProbe {
    let name = file_name(path);
    let bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let base = || ExcelProbe {
        path: path.to_string_lossy().to_string(),
        name: name.clone(), bytes, sheets: Vec::new(), error: String::new(),
    };
    if !path.exists() {
        let mut p = base();
        p.error = "文件不存在".into();
        return p;
    }
    let mut book = match open_workbook_auto(path) {
        Ok(b) => b,
        Err(e) => {
            let mut p = base();
            p.error = format!("无法读取工作簿：{e}");
            return p;
        }
    };
    let names = book.sheet_names().to_vec();
    let mut sheets = Vec::with_capacity(names.len());
    for n in &names {
        match book.worksheet_range(n) {
            Ok(range) => {
                let width = range.width();
                let headers = range.rows().next()
                    .map(|row| row.iter().take(50).map(data_to_key).collect())
                    .unwrap_or_default();
                // 数据行数：总高度扣掉可能的表头行，并去掉尾部全空行。
                let mut data_rows = range.height().saturating_sub(1);
                if !range.rows().next().map(|r| r.iter().any(|d| !matches!(d, Data::Empty))).unwrap_or(false) {
                    data_rows = range.height();
                }
                while data_rows > 0 {
                    let last = range.rows().nth(data_rows - 1);
                    if last.map(|r| r.iter().any(|d| !matches!(d, Data::Empty))).unwrap_or(false) {
                        break;
                    }
                    data_rows -= 1;
                }
                sheets.push(SheetProbe { name: n.clone(), rows: data_rows, cols: width, headers });
            }
            Err(e) => {
                let mut p = base();
                p.error = format!("读取工作表「{n}」失败：{e}");
                p.sheets = sheets;
                return p;
            }
        }
    }
    let mut p = base();
    p.sheets = sheets;
    p
}

/// 若目标文件已存在，追加 -1、-2 ... 后缀避免覆盖。
fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let candidate = if name.trim().is_empty() {
        dir.join("合并工作簿.xlsx")
    } else if name.to_ascii_lowercase().ends_with(".xlsx") {
        dir.join(name)
    } else {
        dir.join(format!("{name}.xlsx"))
    };
    if !candidate.exists() {
        return candidate;
    }
    let stem = candidate.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let parent = candidate.parent().unwrap_or(Path::new("."));
    let mut i = 1u32;
    loop {
        let candidate = parent.join(format!("{stem}_{i}.xlsx"));
        if !candidate.exists() {
            return candidate;
        }
        i += 1;
    }
}

/// 把单元格值写到目标 worksheet；数值保持数值类型，空值留空。
/// 日期/时长按 Excel 序列号写出（保留数值语义），错误值按文本写出。
fn write_cell(ws: &mut Worksheet, row: u32, col: u16, d: &Data) -> Result<(), String> {
    let r = match d {
        Data::Float(f) => ws.write_number(row, col, *f),
        Data::Int(i) => ws.write_number(row, col, *i as f64),
        Data::Bool(b) => ws.write_boolean(row, col, *b),
        Data::String(s) => ws.write_string(row, col, s),
        Data::DateTime(dt) => ws.write_number(row, col, dt.as_f64()),
        Data::Empty => return Ok(()),
        // DateTimeIso / DurationIso / Error：按可读文本写出，避免丢值。
        _ => ws.write_string(row, col, &d.to_string()),
    };
    r.map(|_| ()).map_err(|e| format!("写入单元格失败：{e}"))
}

/// 清洗 sheet 名以符合 Excel 限制（≤31 字符，不含特殊字符，不重名）。
fn safe_sheet_name(raw: &str, used: &mut Vec<String>) -> String {
    let mut s: String = raw.chars()
        .map(|c| if matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') { '_' } else { c })
        .collect();
    s.truncate(31);
    if s.is_empty() {
        s = "Sheet".into();
    }
    let base = s.clone();
    let mut i = 1u32;
    while used.contains(&s) {
        let suffix = format!("_{i}");
        let keep = 31usize.saturating_sub(suffix.len());
        s = format!("{}{}", base.chars().take(keep).collect::<String>(), suffix);
        i += 1;
    }
    used.push(s.clone());
    s
}

/* ============================ 命令 ============================ */

/// 探测多个工作簿（只读，不修改文件）。
#[tauri::command]
pub async fn probe_excel(paths: Vec<String>) -> Result<Vec<ExcelProbe>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if paths.is_empty() {
            return Err("请先选择 Excel 文件".into());
        }
        let mut out = Vec::with_capacity(paths.len());
        for p in &paths {
            out.push(probe_one(Path::new(p)));
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 合并 Excel。返回输出信息与每个文件的行列数。
#[tauri::command]
pub async fn merge_excel(req: MergeExcelRequest) -> Result<MergeExcelResult, String> {
    tauri::async_runtime::spawn_blocking(move || merge_inner(req))
        .await
        .map_err(|e| e.to_string())?
}

fn merge_inner(req: MergeExcelRequest) -> Result<MergeExcelResult, String> {
    if req.files.len() < 2 {
        return Err("至少需要 2 个 Excel 文件才能合并".into());
    }
    let mode = if req.mode == "sheets" { "sheets" } else { "append" };

    // 先读取全部输入，任一失败即整体失败，不生成伪成功输出。
    let mut loaded: Vec<(String, String, Range<Data>)> = Vec::new(); // (文件名, sheet 名, 数据)
    for f in &req.files {
        let path = Path::new(f);
        if !path.exists() {
            return Err(format!("文件不存在：{}", file_name(path)));
        }
        let (sheet, range) = read_sheet(path, &req.sheet)
            .map_err(|e| format!("{}：{e}", file_name(path)))?;
        loaded.push((file_name(path), sheet, range));
    }

    let output_dir = if req.output_dir.trim().is_empty() {
        Path::new(&req.files[0]).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
    } else {
        PathBuf::from(&req.output_dir)
    };
    fs::create_dir_all(&output_dir).map_err(|e| format!("无法创建输出文件夹：{e}"))?;
    let dest = unique_dest(&output_dir, &req.output_name);

    let mut workbook = Workbook::new();
    let mut segments: Vec<SheetSegment> = Vec::new();
    let mut total_rows = 0usize;
    let mut total_cols = 0usize;

    if mode == "append" {
        let mut ws = workbook.add_worksheet();
        ws.set_name("合并结果").map_err(|e| format!("设置工作表名失败：{e}"))?;
        append_merge(&mut ws, &loaded, req.has_header, &mut total_rows, &mut total_cols)?;
        for (name, sheet, range) in &loaded {
            let rows = data_row_count(range, req.has_header);
            segments.push(SheetSegment {
                name: name.clone(), sheet: sheet.clone(), rows, cols: range.width(),
            });
        }
    } else {
        let mut used: Vec<String> = Vec::new();
        for (name, sheet, range) in &loaded {
            let label = format!("{}_{}", stem(Path::new(name)), sheet);
            let safe = safe_sheet_name(&label, &mut used);
            let mut ws = workbook.add_worksheet();
            ws.set_name(&safe).map_err(|e| format!("设置工作表名失败：{e}"))?;
            copy_range(&mut ws, range)?;
            let rows = range.height();
            total_rows += rows;
            total_cols = total_cols.max(range.width());
            segments.push(SheetSegment { name: name.clone(), sheet: sheet.clone(), rows, cols: range.width() });
        }
    }

    workbook.save(&dest).map_err(|e| format!("保存合并结果失败：{e}"))?;

    let bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    let task_id = format!("task-{}", chrono::Utc::now().timestamp_millis());
    Ok(MergeExcelResult {
        task_id,
        output_path: dest.to_string_lossy().to_string(),
        output_dir: output_dir.to_string_lossy().to_string(),
        files_count: loaded.len(),
        total_rows, total_cols, bytes,
        mode: mode.into(),
        segments,
    })
}

/// 数据行数：有表头扣 1 行，并去掉尾部全空行。
fn data_row_count(range: &Range<Data>, has_header: bool) -> usize {
    let mut n = range.height().saturating_sub(if has_header { 1 } else { 0 });
    while n > 0 {
        let idx = n - 1 + if has_header { 1 } else { 0 };
        if range.rows().nth(idx).map(|r| r.iter().any(|d| !matches!(d, Data::Empty))).unwrap_or(false) {
            break;
        }
        n -= 1;
    }
    n
}

/// 追加模式：按表头名对齐列，逐文件追加数据行。
fn append_merge(
    ws: &mut Worksheet,
    loaded: &[(String, String, Range<Data>)],
    has_header: bool,
    total_rows: &mut usize,
    total_cols: &mut usize,
) -> Result<(), String> {
    if has_header {
        // 建立全局列：按文件顺序收集表头，首次出现即加入。
        let mut headers: Vec<String> = Vec::new();
        for (_, _, range) in loaded {
            if let Some(first) = range.rows().next() {
                for d in first {
                    let k = data_to_key(d);
                    if !k.is_empty() && !headers.contains(&k) {
                        headers.push(k);
                    }
                }
            }
        }
        for (c, h) in headers.iter().enumerate() {
            ws.write_string(0, c as u16, h).map_err(|e| format!("写入表头失败：{e}"))?;
        }
        let mut out_row = 1u32;
        for (name, _, range) in loaded {
            let first = range.rows().next().map(|r| r.iter().map(data_to_key).collect::<Vec<_>>()).unwrap_or_default();
            // 本文件每列 → 全局列下标。
            let mapping: Vec<Option<u16>> = first.iter().map(|k| {
                if k.is_empty() { None } else { headers.iter().position(|h| h == k).map(|i| i as u16) }
            }).collect();
            let n = data_row_count(range, true);
            for r in 0..n {
                let src = range.rows().nth(r + 1);
                if let Some(cells) = src {
                    for (c, d) in cells.iter().enumerate() {
                        if let Some(Some(target)) = mapping.get(c) {
                            write_cell(ws, out_row, *target, d)?;
                        }
                    }
                }
                out_row += 1;
            }
            *total_rows += n;
            let _ = name;
        }
        *total_cols = headers.len();
    } else {
        // 无表头：按列位置直接堆叠，列宽取最大值。
        let max_cols = loaded.iter().map(|(_, _, r)| r.width()).max().unwrap_or(0);
        *total_cols = max_cols;
        let mut out_row = 0u32;
        for (_, _, range) in loaded {
            let n = data_row_count(range, false);
            for r in 0..n {
                if let Some(cells) = range.rows().nth(r) {
                    for (c, d) in cells.iter().enumerate().take(max_cols) {
                        write_cell(ws, out_row, c as u16, d)?;
                    }
                }
                out_row += 1;
            }
            *total_rows += n;
        }
    }
    Ok(())
}

/// 原样复制区域到目标 sheet（独立 sheet 模式）。
fn copy_range(ws: &mut Worksheet, range: &Range<Data>) -> Result<(), String> {
    for (r, row) in range.rows().enumerate() {
        for (c, d) in row.iter().enumerate() {
            write_cell(ws, r as u32, c as u16, d)?;
        }
    }
    Ok(())
}

/* ============================ 测试 ============================ */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_dest_avoids_overwrite() {
        let dir = std::env::temp_dir().join(format!("tidydesk-xlsx-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p1 = unique_dest(&dir, "汇总.xlsx");
        assert_eq!(p1.file_name().unwrap(), "汇总.xlsx");
        fs::write(&p1, b"x").unwrap();
        let p2 = unique_dest(&dir, "汇总.xlsx");
        assert_eq!(p2.file_name().unwrap(), "汇总_1.xlsx");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn safe_sheet_name_sanitizes_and_dedupes() {
        let mut used = Vec::new();
        assert_eq!(safe_sheet_name("销售/明细", &mut used), "销售_明细");
        let a = safe_sheet_name("明细", &mut used);
        let b = safe_sheet_name("明细", &mut used);
        assert_ne!(a, b);
        let long = "x".repeat(40);
        assert!(safe_sheet_name(&long, &mut used).len() <= 31);
    }

    #[test]
    fn data_to_key_formats_numbers() {
        assert_eq!(data_to_key(&Data::Float(3.0)), "3");
        assert_eq!(data_to_key(&Data::Float(3.5)), "3.5");
        assert_eq!(data_to_key(&Data::String(" 地区 ".into())), "地区");
    }

    /// 端到端：两个表头不同的工作簿按列名对齐追加，读回验证联合表头与行映射。
    #[test]
    fn append_merge_aligns_headers_and_rows() {
        use calamine::Cell;
        // 文件 A：表头 [姓名, 金额]，一行数据 [张三, 100]
        let a = Range::from_sparse(vec![
            Cell::new((0, 0), Data::String("姓名".into())),
            Cell::new((0, 1), Data::String("金额".into())),
            Cell::new((1, 0), Data::String("张三".into())),
            Cell::new((1, 1), Data::Int(100)),
        ]).unwrap();
        // 文件 B：表头 [姓名, 地区]，一行数据 [李四, 上海]
        let b = Range::from_sparse(vec![
            Cell::new((0, 0), Data::String("姓名".into())),
            Cell::new((0, 1), Data::String("地区".into())),
            Cell::new((1, 0), Data::String("李四".into())),
            Cell::new((1, 1), Data::String("上海".into())),
        ]).unwrap();
        let loaded = vec![
            ("A.xlsx".into(), "Sheet1".into(), a),
            ("B.xlsx".into(), "Sheet1".into(), b),
        ];
        let dir = std::env::temp_dir().join(format!("tidydesk-merge-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("out.xlsx");

        let mut wb = Workbook::new();
        let mut ws = wb.add_worksheet();
        let mut rows = 0usize;
        let mut cols = 0usize;
        append_merge(&mut ws, &loaded, true, &mut rows, &mut cols).unwrap();
        wb.save(&dest).unwrap();

        assert_eq!(rows, 2);
        assert_eq!(cols, 3);
        let mut book = open_workbook_auto(&dest).unwrap();
        let range = book.worksheet_range("Sheet1").unwrap();
        let get = |r: usize, c: usize| range.get((r, c)).map(data_to_key).unwrap_or_default();
        // 联合表头顺序：姓名、金额、地区
        assert_eq!(get(0, 0), "姓名");
        assert_eq!(get(0, 1), "金额");
        assert_eq!(get(0, 2), "地区");
        // A 行：张三 / 100 / 空
        assert_eq!(get(1, 0), "张三");
        assert_eq!(get(1, 1), "100");
        assert_eq!(get(1, 2), "");
        // B 行：李四 / 空 / 上海
        assert_eq!(get(2, 0), "李四");
        assert_eq!(get(2, 1), "");
        assert_eq!(get(2, 2), "上海");
        fs::remove_dir_all(&dir).ok();
    }
}
