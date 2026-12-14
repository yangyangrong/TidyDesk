//! 文本比较（类 Compare 软件的左右对照）
//!
//! 架构约定（与 `text_dedupe` / `text_json` 一致）：
//! - 只读预览（`compare_texts` / `compare_files`）只算不写，不产生任何文件、不进任务中心。
//! - 导出报告（`export_compare_report`）是单文件导出例外，沿用 `export_json_text` /
//!   `export_duplicates_csv` 的既有约定：走保存对话框，不产生输出目录。
//! - 文件模式批量生成报告走任务中心：`write_report` 由 `task.rs` 的 runner 适配器调用。
//!
//! 算法说明：
//! - 行级：先裁掉公共前后缀，中间段做 LCS 动态规划（单元格超限则整段视为替换）。
//! - 行内：只在「成对修改」的行里做 token 级比较，CJK 按字切分，偏移一律输出 UTF-16
//!   （与 JS 字符串下标一致），前端可以直接 `slice`。
//! - 保真：不规范化内容、不做编码转换，只按行切分，`\r\n` 与 `\n` 视为同行。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// 参与计算的最大行数（左右合计），超过只返回差异区 + 上下文。
const MAX_ROWS: usize = 20_000;
/// 单行字符超过这个长度就不做行内词级比较，避免超长行拖慢。
const MAX_LINE_CHARS: usize = 4_000;
/// 单行 token 上限，超过则整行不算词级。
const MAX_TOKENS: usize = 1_500;
/// 中间段 LCS 单元格上限（n*m），超限退化为整段替换。
const LCS_CAP: usize = 4_000_000;

/* ============================ 契约类型 ============================ */

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareOptions {
    /// 忽略大小写。
    #[serde(default)]
    pub ignore_case: bool,
    /// 空白处理：`none` 按原样 / `trailing` 忽略行尾空白 / `all` 忽略全部空白。
    #[serde(default = "default_whitespace")]
    pub whitespace: String,
    /// 相同行的上下文行数（折叠与导出报告共用）。
    #[serde(default = "default_context")]
    pub context: usize,
    /// 行内词级高亮。
    #[serde(default = "default_true")]
    pub word_diff: bool,
}

fn default_whitespace() -> String {
    "none".into()
}
fn default_context() -> usize {
    3
}
fn default_true() -> bool {
    true
}

impl Default for CompareOptions {
    fn default() -> Self {
        Self { ignore_case: false, whitespace: default_whitespace(), context: 3, word_diff: true }
    }
}

/** 一行对照。`left`/`right` 为空串表示该侧没有这一行。 */
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareRow {
    /// `equal` 相同 / `del` 仅左侧有 / `add` 仅右侧有 / `mod` 成对修改 / `gap` 折叠的相同行
    pub kind: String,
    pub left_no: Option<usize>,
    pub right_no: Option<usize>,
    pub left: String,
    pub right: String,
    /// 行内变化的 UTF-16 区间（左/右各自）
    pub left_spans: Vec<(usize, usize)>,
    pub right_spans: Vec<(usize, usize)>,
    /// `gap` 行折叠掉的相同行数
    pub gap: usize,
    /// 所属差异块序号（1 起，0 表示不在差异块内）
    pub hunk: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RowStats {
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
    pub equal: usize,
    pub hunks: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparePreview {
    pub left_name: String,
    pub right_name: String,
    pub identical: bool,
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
    pub equal: usize,
    pub hunks: usize,
    pub total_left: usize,
    pub total_right: usize,
    pub left_bytes: usize,
    pub right_bytes: usize,
    pub rows: Vec<CompareRow>,
    /// 行数超过上限：`rows` 只保留差异区，`gap` 行不可展开
    pub truncated: bool,
    pub max_rows: usize,
}

/* ============================ 行级 diff ============================ */

/// 按 `\n` 切行，去掉行尾 `\r`；末尾换行不额外算一行。
pub fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines.into_iter().map(|line| line.strip_suffix('\r').unwrap_or(line)).collect()
}

fn normalize(line: &str, opts: &CompareOptions) -> String {
    let trimmed = match opts.whitespace.as_str() {
        "all" => line.chars().filter(|c| !c.is_whitespace()).collect::<String>(),
        "trailing" => line.trim_end().to_string(),
        _ => line.to_string(),
    };
    if opts.ignore_case {
        trimmed.to_lowercase()
    } else {
        trimmed
    }
}

/// 左右两侧必须共用同一张字典，否则两边的 id 互不相干，比较结果全被当成差异。
fn intern_lines(left: &[&str], right: &[&str], opts: &CompareOptions) -> (Vec<u32>, Vec<u32>) {
    let mut table: HashMap<String, u32> = HashMap::new();
    let mut assign = |lines: &[&str]| -> Vec<u32> {
        let mut ids = Vec::with_capacity(lines.len());
        for line in lines {
            let key = normalize(line, opts);
            let next = table.len() as u32;
            ids.push(*table.entry(key).or_insert(next));
        }
        ids
    };
    let ids_a = assign(left);
    let ids_b = assign(right);
    (ids_a, ids_b)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit {
    Eq(usize),
    Del(usize),
    Ins(usize),
}

fn push_edit(out: &mut Vec<Edit>, edit: Edit) {
    match (out.last_mut(), edit) {
        (Some(Edit::Eq(n)), Edit::Eq(m)) => *n += m,
        (Some(Edit::Del(n)), Edit::Del(m)) => *n += m,
        (Some(Edit::Ins(n)), Edit::Ins(m)) => *n += m,
        _ => out.push(edit),
    }
}

fn lcs_edits(a: &[u32], b: &[u32], out: &mut Vec<Edit>) {
    let (n, m) = (a.len(), b.len());
    let width = m + 1;
    let mut table = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i * width + j] = if a[i] == b[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0usize, 0usize);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            push_edit(out, Edit::Eq(1));
            i += 1;
            j += 1;
        } else if j < m && (i == n || table[i * width + j + 1] > table[(i + 1) * width + j]) {
            push_edit(out, Edit::Ins(1));
            j += 1;
        } else {
            push_edit(out, Edit::Del(1));
            i += 1;
        }
    }
}

fn diff_ids(a: &[u32], b: &[u32]) -> Vec<Edit> {
    let mut pre = 0usize;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0usize;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf] {
        suf += 1;
    }
    let mid_a = &a[pre..a.len() - suf];
    let mid_b = &b[pre..b.len() - suf];
    let mut out = Vec::new();
    if pre > 0 {
        push_edit(&mut out, Edit::Eq(pre));
    }
    let (n, m) = (mid_a.len(), mid_b.len());
    if n == 0 && m > 0 {
        push_edit(&mut out, Edit::Ins(m));
    } else if m == 0 && n > 0 {
        push_edit(&mut out, Edit::Del(n));
    } else if n > 0 && m > 0 {
        if n.saturating_mul(m) <= LCS_CAP {
            lcs_edits(mid_a, mid_b, &mut out);
        } else {
            // 两段几乎没有公共行：整段替换，避免爆内存
            push_edit(&mut out, Edit::Del(n));
            push_edit(&mut out, Edit::Ins(m));
        }
    }
    if suf > 0 {
        push_edit(&mut out, Edit::Eq(suf));
    }
    out
}

/* ============================ 行内词级 diff ============================ */

struct Token {
    start: usize,
    end: usize,
    key: String,
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF | 0xAC00..=0xD7AF | 0xFF00..=0xFFEF)
}

/// 切成 token：空白成串、ASCII 单词成串、CJK 逐字、其它符号逐个。
fn tokenize(line: &str) -> Vec<Token> {
    let chars: Vec<char> = line.chars().collect();
    let mut offsets = vec![0usize; chars.len() + 1];
    for (i, c) in chars.iter().enumerate() {
        offsets[i + 1] = offsets[i] + c.len_utf16();
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            out.push(Token { start: offsets[i], end: offsets[j], key: "\u{1f}ws".into() });
            i = j;
        } else if is_cjk(c) {
            out.push(Token { start: offsets[i], end: offsets[i + 1], key: c.to_string() });
            i += 1;
        } else if c.is_alphanumeric() || c == '_' {
            let mut j = i;
            while j < chars.len() && !is_cjk(chars[j]) && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            out.push(Token { start: offsets[i], end: offsets[j], key: chars[i..j].iter().collect() });
            i = j;
        } else {
            out.push(Token { start: offsets[i], end: offsets[i + 1], key: c.to_string() });
            i += 1;
        }
    }
    out
}

/// 同样必须左右共用一张 token 字典。
fn intern_tokens(left: &[Token], right: &[Token], opts: &CompareOptions) -> (Vec<u32>, Vec<u32>) {
    let mut table: HashMap<String, u32> = HashMap::new();
    let mut assign = |tokens: &[Token]| -> Vec<u32> {
        let mut ids = Vec::with_capacity(tokens.len());
        for token in tokens {
            let key = if opts.ignore_case { token.key.to_lowercase() } else { token.key.clone() };
            let next = table.len() as u32;
            ids.push(*table.entry(key).or_insert(next));
        }
        ids
    };
    let ids_a = assign(left);
    let ids_b = assign(right);
    (ids_a, ids_b)
}

fn merge_spans(spans: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let mut sorted = spans;
    sorted.sort_by_key(|s| s.0);
    let mut out: Vec<(usize, usize)> = Vec::new();
    for span in sorted {
        match out.last_mut() {
            Some(last) if span.0 <= last.1 => {
                if span.1 > last.1 {
                    last.1 = span.1;
                }
            }
            _ => out.push(span),
        }
    }
    out
}

fn word_spans(left: &str, right: &str, opts: &CompareOptions) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
    if left.chars().count() > MAX_LINE_CHARS || right.chars().count() > MAX_LINE_CHARS {
        return (Vec::new(), Vec::new());
    }
    let tokens_a = tokenize(left);
    let tokens_b = tokenize(right);
    if tokens_a.len() > MAX_TOKENS || tokens_b.len() > MAX_TOKENS {
        return (Vec::new(), Vec::new());
    }
    let (ids_a, ids_b) = intern_tokens(&tokens_a, &tokens_b, opts);
    let edits = diff_ids(&ids_a, &ids_b);
    let (mut ai, mut bi) = (0usize, 0usize);
    let mut spans_a = Vec::new();
    let mut spans_b = Vec::new();
    for edit in edits {
        match edit {
            Edit::Eq(n) => {
                ai += n;
                bi += n;
            }
            Edit::Del(n) => {
                for token in &tokens_a[ai..ai + n] {
                    spans_a.push((token.start, token.end));
                }
                ai += n;
            }
            Edit::Ins(n) => {
                for token in &tokens_b[bi..bi + n] {
                    spans_b.push((token.start, token.end));
                }
                bi += n;
            }
        }
    }
    (merge_spans(spans_a), merge_spans(spans_b))
}

/* ============================ 对照行组装 ============================ */

fn equal_row(left_no: usize, right_no: usize, left: &str, right: &str) -> CompareRow {
    CompareRow {
        kind: "equal".into(),
        left_no: Some(left_no),
        right_no: Some(right_no),
        left: left.to_string(),
        // 完全相同就省一份文本，前端左右共用；忽略空白/大小写时两侧可能不同，要各自保留
        right: if left == right { String::new() } else { right.to_string() },
        left_spans: Vec::new(),
        right_spans: Vec::new(),
        gap: 0,
        hunk: 0,
    }
}

fn build_rows(left: &[&str], right: &[&str], opts: &CompareOptions) -> (Vec<CompareRow>, RowStats) {
    let (ids_a, ids_b) = intern_lines(left, right, opts);
    let edits = diff_ids(&ids_a, &ids_b);
    let mut rows: Vec<CompareRow> = Vec::new();
    let mut stats = RowStats::default();
    let (mut li, mut ri, mut hunk) = (0usize, 0usize, 0usize);
    let mut index = 0usize;

    while index < edits.len() {
        match edits[index] {
            Edit::Eq(n) => {
                for _ in 0..n {
                    rows.push(equal_row(li + 1, ri + 1, left[li], right[ri]));
                    li += 1;
                    ri += 1;
                    stats.equal += 1;
                }
                index += 1;
            }
            _ => {
                let mut dels: Vec<usize> = Vec::new();
                let mut adds: Vec<usize> = Vec::new();
                while index < edits.len() {
                    match edits[index] {
                        Edit::Del(n) => {
                            for k in 0..n {
                                dels.push(li + k);
                            }
                            li += n;
                            index += 1;
                        }
                        Edit::Ins(n) => {
                            for k in 0..n {
                                adds.push(ri + k);
                            }
                            ri += n;
                            index += 1;
                        }
                        Edit::Eq(_) => break,
                    }
                }
                hunk += 1;
                let pairs = dels.len().min(adds.len());
                for k in 0..pairs {
                    let (l, r) = (dels[k], adds[k]);
                    let (left_spans, right_spans) = if opts.word_diff {
                        word_spans(left[l], right[r], opts)
                    } else {
                        (Vec::new(), Vec::new())
                    };
                    rows.push(CompareRow {
                        kind: "mod".into(),
                        left_no: Some(l + 1),
                        right_no: Some(r + 1),
                        left: left[l].to_string(),
                        right: right[r].to_string(),
                        left_spans,
                        right_spans,
                        gap: 0,
                        hunk,
                    });
                    stats.modified += 1;
                }
                for &l in &dels[pairs..] {
                    rows.push(CompareRow {
                        kind: "del".into(),
                        left_no: Some(l + 1),
                        right_no: None,
                        left: left[l].to_string(),
                        right: String::new(),
                        left_spans: Vec::new(),
                        right_spans: Vec::new(),
                        gap: 0,
                        hunk,
                    });
                    stats.removed += 1;
                }
                for &r in &adds[pairs..] {
                    rows.push(CompareRow {
                        kind: "add".into(),
                        left_no: None,
                        right_no: Some(r + 1),
                        left: String::new(),
                        right: right[r].to_string(),
                        left_spans: Vec::new(),
                        right_spans: Vec::new(),
                        gap: 0,
                        hunk,
                    });
                    stats.added += 1;
                }
            }
        }
    }
    stats.hunks = hunk;
    (rows, stats)
}

/// 行数超限时把长串相同行压成 `gap` 行，只留差异区 + 上下文。
fn collapse_rows(rows: Vec<CompareRow>, context: usize) -> Vec<CompareRow> {
    let mut keep = vec![false; rows.len()];
    for (i, row) in rows.iter().enumerate() {
        if row.kind == "equal" {
            continue;
        }
        let start = i.saturating_sub(context);
        let end = (i + context).min(rows.len().saturating_sub(1));
        for flag in keep.iter_mut().take(end + 1).skip(start) {
            *flag = true;
        }
    }
    let mut out: Vec<CompareRow> = Vec::new();
    let mut pending = 0usize;
    for (i, row) in rows.into_iter().enumerate() {
        if keep[i] {
            if pending > 0 {
                let left_start = out.last().and_then(|r| r.left_no).map(|n| n + 1).unwrap_or(1);
                let right_start = out.last().and_then(|r| r.right_no).map(|n| n + 1).unwrap_or(1);
                out.push(CompareRow {
                    kind: "gap".into(),
                    left_no: Some(left_start),
                    right_no: Some(right_start),
                    left: String::new(),
                    right: String::new(),
                    left_spans: Vec::new(),
                    right_spans: Vec::new(),
                    gap: pending,
                    hunk: 0,
                });
                pending = 0;
            }
            out.push(row);
        } else {
            pending += 1;
        }
    }
    out
}

fn build_preview(
    left_text: &str,
    right_text: &str,
    left_name: String,
    right_name: String,
    opts: &CompareOptions,
) -> ComparePreview {
    let left = split_lines(left_text);
    let right = split_lines(right_text);
    let (rows, stats) = build_rows(&left, &right, opts);
    let truncated = left.len() + right.len() > MAX_ROWS;
    let rows = if truncated { collapse_rows(rows, opts.context.max(1)) } else { rows };
    ComparePreview {
        left_name,
        right_name,
        identical: stats.added + stats.removed + stats.modified == 0,
        added: stats.added,
        removed: stats.removed,
        modified: stats.modified,
        equal: stats.equal,
        hunks: stats.hunks,
        total_left: left.len(),
        total_right: right.len(),
        left_bytes: left_text.len(),
        right_bytes: right_text.len(),
        rows,
        truncated,
        max_rows: MAX_ROWS,
    }
}

/* ============================ 报告生成 ============================ */

/// 差异块对应的行区间（含上下文，已合并重叠）。
fn hunk_ranges(rows: &[CompareRow], context: usize) -> Vec<(usize, usize)> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    if rows.is_empty() {
        return ranges;
    }
    let last_index = rows.len() - 1;
    for (i, row) in rows.iter().enumerate() {
        if row.kind == "equal" {
            continue;
        }
        let start = i.saturating_sub(context);
        let end = (i + context).min(last_index);
        match ranges.last_mut() {
            Some(tail) if start <= tail.1 + 1 => {
                if end > tail.1 {
                    tail.1 = end;
                }
            }
            _ => ranges.push((start, end)),
        }
    }
    ranges
}

fn row_side_text(row: &CompareRow, left: bool) -> &str {
    if left {
        &row.left
    } else if row.kind == "equal" && row.right.is_empty() {
        &row.left
    } else {
        &row.right
    }
}

fn unified_text(rows: &[CompareRow], ranges: &[(usize, usize)], left_name: &str, right_name: &str) -> String {
    let mut out = format!("--- {left_name}\n+++ {right_name}\n");
    for &(from, to) in ranges {
        let slice = &rows[from..=to];
        let left_count = slice.iter().filter(|r| r.left_no.is_some()).count();
        let right_count = slice.iter().filter(|r| r.right_no.is_some()).count();
        let left_start = slice.iter().find_map(|r| r.left_no).unwrap_or_else(|| rows[..from].iter().rev().find_map(|r| r.left_no).unwrap_or(0) + 1);
        let right_start = slice.iter().find_map(|r| r.right_no).unwrap_or_else(|| rows[..from].iter().rev().find_map(|r| r.right_no).unwrap_or(0) + 1);
        out.push_str(&format!("@@ -{left_start},{left_count} +{right_start},{right_count} @@\n"));
        for row in slice {
            match row.kind.as_str() {
                "mod" => {
                    out.push('-');
                    out.push_str(&row.left);
                    out.push('\n');
                    out.push('+');
                    out.push_str(&row.right);
                    out.push('\n');
                }
                "del" => {
                    out.push('-');
                    out.push_str(&row.left);
                    out.push('\n');
                }
                "add" => {
                    out.push('+');
                    out.push_str(&row.right);
                    out.push('\n');
                }
                _ => {
                    out.push(' ');
                    out.push_str(row_side_text(row, true));
                    out.push('\n');
                }
            }
        }
    }
    out
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// 按 UTF-16 区间切段并给变化段套 `<mark>`，偏移为空时整段直出。
fn html_marks(text: &str, spans: &[(usize, usize)]) -> String {
    if spans.is_empty() {
        return escape_html(text);
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let end = units.len();
    let mut out = String::new();
    let mut cursor = 0usize;
    for &(start, stop) in spans {
        let start = start.min(end);
        let stop = stop.min(end);
        if start > cursor {
            out.push_str(&escape_html(&String::from_utf16_lossy(&units[cursor..start])));
        }
        if stop > start {
            out.push_str("<mark>");
            out.push_str(&escape_html(&String::from_utf16_lossy(&units[start..stop])));
            out.push_str("</mark>");
        }
        cursor = cursor.max(stop);
    }
    if cursor < end {
        out.push_str(&escape_html(&String::from_utf16_lossy(&units[cursor..end])));
    }
    out
}

fn html_report(rows: &[CompareRow], ranges: &[(usize, usize)], left_name: &str, right_name: &str, stats: &RowStats, truncated: bool) -> String {
    let mut body = String::new();
    let mut last_left: Option<usize> = None;
    for &(from, to) in ranges {
        let slice = &rows[from..=to];
        let first_left = slice.iter().find_map(|r| r.left_no);
        if let (Some(prev), Some(next)) = (last_left, first_left) {
            if next > prev + 1 {
                body.push_str(&format!(
                    "<tr class=\"gap\"><td colspan=\"4\">⋯ 相同 {} 行</td></tr>",
                    next - prev - 1
                ));
            }
        }
        for row in slice {
            let class = match row.kind.as_str() {
                "mod" => "mod",
                "del" => "del",
                "add" => "add",
                _ => "eq",
            };
            let left_no = row.left_no.map(|n| n.to_string()).unwrap_or_default();
            let right_no = row.right_no.map(|n| n.to_string()).unwrap_or_default();
            let left_html = if row.kind == "add" { String::new() } else { html_marks(row_side_text(row, true), &row.left_spans) };
            let right_html = if row.kind == "del" { String::new() } else { html_marks(row_side_text(row, false), &row.right_spans) };
            body.push_str(&format!(
                "<tr class=\"{class}\"><td class=\"no\">{left_no}</td><td class=\"code\">{left_html}</td><td class=\"no\">{right_no}</td><td class=\"code\">{right_html}</td></tr>"
            ));
            if let Some(n) = row.left_no {
                last_left = Some(n);
            }
        }
    }
    let note = if truncated {
        "<p class=\"note\">内容较大，报告只包含差异区与上下文。</p>"
    } else {
        ""
    };
    format!(
        r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"><title>文本比较：{left} vs {right}</title>
<style>
:root{{color-scheme:light}}
body{{margin:0;padding:22px 24px 40px;font:13px/1.6 -apple-system,'Segoe UI','Noto Sans SC',sans-serif;color:#23304a;background:#f6f8fc}}
h1{{font-size:16px;margin:0 0 4px}}
.meta{{font-size:11px;color:#8792a6;margin-bottom:14px}}
.stats{{display:flex;gap:14px;margin:0 0 14px;font-size:11px;color:#23304a}}
.stats b{{font-family:ui-monospace,Menlo,monospace}}
.stats .add b{{color:#2f855a}} .stats .del b{{color:#c0563a}} .stats .mod b{{color:#b7791f}}
table{{width:100%;border-collapse:collapse;table-layout:fixed;background:#fff;border:1px solid #e3eaf6;border-radius:10px;overflow:hidden}}
td{{vertical-align:top;padding:1px 6px;font:11px/1.55 ui-monospace,SFMono-Regular,Menlo,monospace;white-space:pre-wrap;word-break:break-word}}
td.no{{width:44px;text-align:right;color:#9aa6ba;background:#f7f9fd;user-select:none;border-right:1px solid #eef2f9}}
tr.eq td.code{{color:#4a5872}}
tr.del td{{background:#fdeceb}} tr.del td.code{{color:#a13a2c}}
tr.add td{{background:#eaf7ee}} tr.add td.code{{color:#1f6b41}}
tr.mod td.code{{background:#fff8e6}}
mark{{background:#ffd9a8;color:inherit;padding:0}}
tr.gap td{{background:#f6f8fc;color:#8792a6;font-size:10px;text-align:center}}
.note{{font-size:11px;color:#b9762f}}
</style></head><body>
<h1>文本比较报告</h1>
<div class="meta">{left} → {right} · 左 {total_left} 行 / 右 {total_right} 行 · 生成于 {time}</div>
<div class="stats"><span>差异块 <b>{hunks}</b></span><span class="del">删除 <b>{removed}</b></span><span class="add">新增 <b>{added}</b></span><span class="mod">修改 <b>{modified}</b></span><span>相同 <b>{equal}</b></span></div>
{note}
<table>{body}</table>
</body></html>
"#,
        left = escape_html(left_name),
        right = escape_html(right_name),
        total_left = stats.equal + stats.removed + stats.modified,
        total_right = stats.equal + stats.added + stats.modified,
        time = chrono::Local::now().format("%Y-%m-%d %H:%M"),
        hunks = stats.hunks,
        removed = stats.removed,
        added = stats.added,
        modified = stats.modified,
        equal = stats.equal,
        note = note,
        body = body,
    )
}

/// 生成报告写盘。扩展名 `.html`/`.htm` 出可视对照报告，其余出 unified diff 文本。
pub fn write_report(
    left_text: &str,
    right_text: &str,
    left_name: &str,
    right_name: &str,
    opts: &CompareOptions,
    dest: &Path,
) -> Result<(PathBuf, RowStats), String> {
    let left = split_lines(left_text);
    let right = split_lines(right_text);
    let (rows, stats) = build_rows(&left, &right, opts);
    let ranges = hunk_ranges(&rows, opts.context.max(1));
    let is_html = matches!(
        dest.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("html") | Some("htm")
    );
    let content = if is_html {
        html_report(&rows, &ranges, left_name, right_name, &stats, false)
    } else {
        unified_text(&rows, &ranges, left_name, right_name)
    };
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("无法创建目录：{e}"))?;
        }
    }
    fs::write(dest, content).map_err(|e| format!("写入报告失败：{e}"))?;
    Ok((dest.to_path_buf(), stats))
}

fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect()
}

/// 任务中心的报告文件名：`左侧-对比-右侧.html`，自动避开同名。
pub fn report_dest(dir: &Path, left_name: &str, right_name: &str) -> PathBuf {
    let left = sanitize(left_name.trim());
    let right = sanitize(right_name.trim());
    let base = format!("{}对比{}.html", if left.is_empty() { "左侧" } else { &left }, if right.is_empty() { "右侧" } else { &right });
    let candidate = dir.join(&base);
    if !candidate.exists() {
        return candidate;
    }
    let stem = format!("{}对比{}", if left.is_empty() { "左侧" } else { &left }, if right.is_empty() { "右侧" } else { &right });
    for index in 2..1000 {
        let next = dir.join(format!("{stem}-{index}.html"));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem}-{}.html", chrono::Local::now().format("%H%M%S")))
}

pub fn options_from(value: &Value) -> Result<CompareOptions, String> {
    if value.is_null() {
        return Ok(CompareOptions::default());
    }
    serde_json::from_value(value.clone()).map_err(|e| format!("比较参数无效：{e}"))
}

/* ============================ 命令 ============================ */

/// 只读预览：两段文本比较。
#[tauri::command]
pub async fn compare_texts(
    left: String,
    right: String,
    left_name: Option<String>,
    right_name: Option<String>,
    options: Value,
) -> Result<ComparePreview, String> {
    let opts = options_from(&options)?;
    let left_name = left_name.unwrap_or_else(|| "左侧文本".into());
    let right_name = right_name.unwrap_or_else(|| "右侧文本".into());
    tauri::async_runtime::spawn_blocking(move || {
        Ok(build_preview(&left, &right, left_name, right_name, &opts))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 只读预览：两个文件比较（不写任何文件）。
#[tauri::command]
pub async fn compare_files(left_path: String, right_path: String, options: Value) -> Result<ComparePreview, String> {
    let opts = options_from(&options)?;
    tauri::async_runtime::spawn_blocking(move || {
        let left_file = PathBuf::from(&left_path);
        let right_file = PathBuf::from(&right_path);
        let read = |path: &Path| -> Result<String, String> {
            let meta = fs::metadata(path).map_err(|e| format!("无法读取 {}：{e}", path.display()))?;
            if meta.len() as usize > 20 * 1024 * 1024 {
                return Err(format!("{} 超过 20 MB，建议先切分再比较", path.display()));
            }
            let bytes = fs::read(path).map_err(|e| format!("无法读取 {}：{e}", path.display()))?;
            Ok(String::from_utf8_lossy(&bytes).to_string())
        };
        let left_text = read(&left_file)?;
        let right_text = read(&right_file)?;
        let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_string();
        Ok(build_preview(&left_text, &right_text, name(&left_file), name(&right_file), &opts))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 导出报告：单文件导出例外（保存对话框 → 直接写该路径），不进任务中心。
#[tauri::command]
pub async fn export_compare_report(
    path: String,
    left: String,
    right: String,
    left_name: Option<String>,
    right_name: Option<String>,
    options: Value,
) -> Result<String, String> {
    let opts = options_from(&options)?;
    let left_name = left_name.unwrap_or_else(|| "左侧文本".into());
    let right_name = right_name.unwrap_or_else(|| "右侧文本".into());
    tauri::async_runtime::spawn_blocking(move || {
        let (dest, _) = write_report(&left, &right, &left_name, &right_name, &opts, Path::new(&path))?;
        Ok(dest.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/* ============================ 单元测试 ============================ */

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> CompareOptions {
        CompareOptions::default()
    }

    fn preview(left: &str, right: &str) -> ComparePreview {
        build_preview(left, right, "L".into(), "R".into(), &opts())
    }

    fn kinds(rows: &[CompareRow]) -> String {
        rows.iter().map(|r| r.kind.chars().next().unwrap()).collect()
    }

    #[test]
    fn identical_texts_have_no_changes() {
        let p = preview("a\nb\nc\n", "a\nb\nc\n");
        assert!(p.identical);
        assert_eq!(p.equal, 3);
        assert_eq!(p.hunks, 0);
        assert!(p.left_bytes > 0);
    }

    #[test]
    fn added_line_is_detected() {
        let p = preview("a\nc\n", "a\nb\nc\n");
        assert!(!p.identical);
        assert_eq!(p.added, 1);
        assert_eq!(p.removed, 0);
        assert_eq!(kinds(&p.rows), "eae");
        assert_eq!(p.rows[1].right_no, Some(2));
        assert_eq!(p.rows[1].left_no, None);
    }

    #[test]
    fn removed_line_is_detected() {
        let p = preview("a\nb\nc\n", "a\nc\n");
        assert_eq!(p.removed, 1);
        assert_eq!(p.rows[1].kind, "del");
        assert_eq!(p.rows[1].left_no, Some(2));
        assert_eq!(p.rows[1].right_no, None);
    }

    #[test]
    fn modified_line_pairs_with_word_spans() {
        let p = preview("hello world\n", "hello there\n");
        assert_eq!(p.modified, 1);
        assert_eq!(p.rows[0].kind, "mod");
        assert_eq!(p.rows[0].left, "hello world");
        assert_eq!(p.rows[0].right, "hello there");
        assert!(!p.rows[0].left_spans.is_empty(), "左侧应标出 world");
        assert!(!p.rows[0].right_spans.is_empty(), "右侧应标出 there");
        // 变化只在后半段，起点应大于 0
        assert!(p.rows[0].left_spans[0].0 > 0);
    }

    #[test]
    fn cjk_spans_use_utf16_offsets() {
        let p = preview("中文测试", "中文修改");
        let span = p.rows[0].left_spans[0];
        let units: Vec<u16> = p.rows[0].left.encode_utf16().collect();
        assert_eq!(String::from_utf16_lossy(&units[span.0..span.1]), "测试");
    }

    #[test]
    fn ignore_whitespace_collapses_diff() {
        let mut o = opts();
        o.whitespace = "all".into();
        let p = build_preview("a b\nc\n", "ab\nc\n", "L".into(), "R".into(), &o);
        assert!(p.identical, "忽略全部空白后应当没有差异");
        // 两侧原文不同，equal 行两侧都要保留
        assert_eq!(p.rows[0].left, "a b");
        assert_eq!(p.rows[0].right, "ab");
    }

    #[test]
    fn ignore_case_collapses_diff() {
        let mut o = opts();
        o.ignore_case = true;
        let p = build_preview("Hello\n", "hello\n", "L".into(), "R".into(), &o);
        assert!(p.identical);
    }

    #[test]
    fn crlf_and_lf_are_same_line() {
        let p = preview("a\r\nb\r\n", "a\nb\n");
        assert!(p.identical);
        assert_eq!(p.total_left, 2);
        assert_eq!(p.rows[0].left, "a", "行尾 \\r 应被去掉");
    }

    #[test]
    fn empty_side_is_all_add_or_all_del() {
        let p = preview("", "a\nb\n");
        assert_eq!(p.added, 2);
        assert_eq!(p.removed, 0);
        let q = preview("a\nb\n", "");
        assert_eq!(q.removed, 2);
    }

    #[test]
    fn word_diff_can_be_disabled() {
        let mut o = opts();
        o.word_diff = false;
        let p = build_preview("hello world\n", "hello there\n", "L".into(), "R".into(), &o);
        assert!(p.rows[0].left_spans.is_empty());
        assert!(p.rows[0].right_spans.is_empty());
    }

    #[test]
    fn unified_report_marks_each_side() {
        let p = preview("a\nb\n", "a\nc\n");
        let ranges = hunk_ranges(&p.rows, 3);
        let text = unified_text(&p.rows, &ranges, "L", "R");
        assert!(text.starts_with("--- L\n+++ R\n"));
        assert!(text.contains("-b"));
        assert!(text.contains("+c"));
        assert!(text.contains(" a"));
    }

    #[test]
    fn html_report_escapes_markup() {
        let mut plain = opts();
        plain.word_diff = false;
        let left = ["<script>"];
        let right = ["<style>"];
        let rows = build_rows(&left, &right, &plain).0;
        let ranges = hunk_ranges(&rows, 3);
        let html = html_report(&rows, &ranges, "a<b", "c>d", &RowStats::default(), false);
        assert!(!html.contains("<script>"), "标签必须被转义");
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("a&lt;b"));
    }

    #[test]
    fn huge_input_is_truncated_with_gaps() {
        let mut left = String::new();
        for i in 0..12_000 {
            left.push_str(&format!("line {i}\n"));
        }
        let mut right = left.clone();
        right.push_str("tail-extra\n");
        let p = preview(&left, &right);
        assert!(p.truncated);
        assert!(p.rows.len() < 100, "超限时只保留差异区，实得 {}", p.rows.len());
        assert!(p.rows.iter().any(|r| r.kind == "gap"));
    }

    #[test]
    fn report_dest_avoids_existing_name() {
        let dir = std::env::temp_dir().join(format!("tidydesk-cmp-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let first = report_dest(&dir, "a", "b");
        fs::write(&first, "x").unwrap();
        let second = report_dest(&dir, "a", "b");
        assert_ne!(first, second);
        assert!(second.to_string_lossy().ends_with("-2.html"));
        let _ = fs::remove_dir_all(&dir);
    }
}
