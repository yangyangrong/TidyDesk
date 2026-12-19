/**
 * TidyDesk 共享契约（Phase 0 冻结版）
 *
 * 这是前端唯一的类型真源。后续所有页面、Store、Rust Host 与 Python Worker
 * 都按这里的字段和命名对接，不得各自发明字段。
 *
 * 命名约定：
 * - Tauri command/event 名字用 snake_case / kebab-case（见 TAURI_COMMANDS / TAURI_EVENTS）。
 * - Tauri payload 字段用 camelCase（与 Rust 侧 serde rename_all="camelCase" 对齐）。
 * - Python Sidecar 的 JSON Lines 消息字段用 snake_case（见 Worker* 类型，与文档示例一致）。
 * - 稳定错误码用 ErrorCode 联合类型，UI 文案可另配，但底层 code 不随意改。
 */

/* ============================ 工具 ============================ */

export type RuleType = 'prefix' | 'suffix' | 'replace' | 'sequence';

export interface RenameRule {
    type: RuleType;
    value: string;
    find?: string;
    replacement?: string;
    start?: number;
    digits?: number;
}

/** 工具目录中每个工具的稳定 ID（对应文档「菜单清单和执行器」）。 */
export type ToolId =
    | 'home' | 'rename' | 'organize' | 'duplicates'
    | 'image-compress' | 'image-convert' | 'image-watermark' | 'image-watermark-remove' | 'image-portrait-bg'
    | 'pdf-merge' | 'pdf-split'
    | 'excel-merge' | 'csv-clean'
    | 'text-dedupe' | 'text-replace'
    | 'api-studio'
    | 'tasks' | 'about';

/** 第一版执行器：Rust 直接处理 / Python Sidecar 处理。 */
export type ExecutorKind = 'rust' | 'python';

export interface ToolInfo {
    id: string;
    /** 当前语言下的工具名（由 i18n 字典提供，见 stores/app.ts） */
    name: string;
    /** 当前语言下的分类名 */
    category: string;
    /** 稳定的分类 key（如 file/image/pdf），用于分组匹配与持久化 */
    categoryKey: string;
    description: string;
    icon: string;
    status: 'ready' | 'coming';
    aliases: string[];
    /** 规划字段：标记工具由哪种执行器承载，未标注的沿用现状。 */
    executor?: ExecutorKind;
    /** 是否支持 TidyDesk 全局专注模式（入口由主布局统一渲染）。 */
    supportsFocusMode?: boolean;
}

/* ============================ 文件项 ============================ */

/** 共用文件状态机：未添加 → 已添加 → 已校验 → 可执行/有冲突 → 执行中 → 结果。 */
export type FileState =
    | 'none' | 'added' | 'validated' | 'ready' | 'conflict'
    | 'running' | 'succeeded' | 'partial' | 'failed' | 'cancelled';

export interface RenameItem {
    source: string;
    original: string;
    proposed: string;
    status: 'ready' | 'conflict' | 'done' | 'failed';
    error?: string;
}

/* ============================ 错误码 ============================ */

/**
 * 稳定错误码：Rust / Python 返回 code，前端按 code 映射文案。
 * 新增错误码要先加到这里，不要在页面里写裸字符串。
 */
export type ErrorCode =
    | 'INVALID_INPUT'
    | 'SOURCE_NOT_FOUND'
    | 'TARGET_EXISTS'
    | 'INVALID_NAME'
    | 'OUTPUT_UNWRITABLE'
    | 'PERMISSION_DENIED'
    | 'DISK_FULL'
    | 'UNSUPPORTED_FORMAT'
    | 'TIMEOUT'
    | 'WORKER_CRASH'
    | 'PROTOCOL_MISMATCH'
    | 'CANCELLED'
    | 'UNKNOWN';

export interface AppError {
    code: ErrorCode;
    message: string;
    /** 出错文件名（不含完整路径，避免任务记录里塞长路径）。 */
    file?: string;
    detail?: string;
}

/* ============================ 任务 ============================ */

/** 统一任务状态；TaskRecord 里的中文 status 是旧 UI 展示类型，见下方兼容说明。 */
export type TaskStatus = 'pending' | 'running' | 'succeeded' | 'partial' | 'failed' | 'cancelled';
export type TaskItemStatus = 'pending' | 'running' | 'succeeded' | 'failed' | 'skipped' | 'cancelled';

/** 提交任务的统一入口参数（对应 Rust Host 的 submit_task）。 */
export interface TaskRequest {
    taskId?: string;
    toolId: string;
    inputs: string[];
    outputDir: string;
    options: Record<string, unknown>;
}

/** 任务摘要：存 SQLite，Pinia 只保留运行时副本。 */
export interface Task {
    id: string;
    toolId: string;
    status: TaskStatus;
    createdAt: string;
    startedAt?: string;
    finishedAt?: string;
    total: number;
    succeeded: number;
    failed: number;
    skipped: number;
    outputDir: string;
    /** 失败摘要，不存文件全文。 */
    errorSummary?: string;
}

/** 逐文件结果：失败项必须带稳定错误码和用户可读信息。 */
export interface TaskItem {
    taskId: string;
    inputName: string;
    outputName?: string;
    status: TaskItemStatus;
    code?: ErrorCode;
    message?: string;
}

/** 进度事件统一载荷（文档规格：task_id、completed、total、current、status）。 */
export interface Progress {
    taskId: string;
    completed: number;
    total: number;
    current: string;
    status: TaskStatus;
    succeeded: number;
    failed: number;
}

/** 任务结束事件载荷。 */
export interface TaskResult {
    taskId: string;
    status: TaskStatus;
    outputs: string[];
    failed: AppError[];
    metrics?: Record<string, number>;
    managed?: boolean;
}

/** 旧版任务记录：当前 TasksView 仍在用，Phase 3 迁移到 Task 后移除。 */
export interface TaskRecord {
    id: string;
    name: string;
    createdAt: string;
    status: '已完成' | '部分失败' | '已取消' | '处理中';
    total: number;
    succeeded: number;
    failed: number;
    outputDir: string;
}

/* ============================ 设置 ============================ */

/** 设置 schema：每一项都要真实生效并持久化。 */
export interface Settings {
    theme: 'light' | 'dark' | 'system';
    defaultOutputStrategy: 'copy' | 'inPlace';
    keepHistory: boolean;
    workerConcurrency: number;
}

/* ============================ 命名契约 ============================ */

/** Tauri 命令名：Rust invoke_handler 与前端 invoke 都按此表。 */
export const TAURI_COMMANDS = {
    SUBMIT_TASK: 'submit_task',
    /** 统一取消入口（任务中心持有取消标志，工具内部共享同一标志表）。 */
    CANCEL_TASK: 'cancel_managed_task',
    LIST_TASKS: 'list_tasks',
    GET_TASK: 'get_task',
    CLEAR_TASKS: 'clear_tasks',
    REVEAL_DIRECTORY: 'reveal_directory',
} as const;

/** Tauri 事件名：emit / listen 都按此表。 */
export const TAURI_EVENTS = {
    TASK_PROGRESS: 'task-progress',
    TASK_RESULT: 'task-result',
    /** 现有重命名进度事件，Phase 2 统一到 TASK_PROGRESS 前保持兼容。 */
    RENAME_PROGRESS: 'rename-progress',
} as const;

/* ============================ Python Sidecar 协议 ============================ */

/** 协议版本；Rust 与 Worker 握手不一致时明确失败，不静默降级。 */
export const PROTOCOL_VERSION = 1;

/** Rust → Sidecar stdin，每行一个 JSON 请求（snake_case 字段）。 */
export interface WorkerRunRequest {
    type: 'run';
    protocol_version: number;
    task_id: string;
    tool_id: string;
    inputs: string[];
    output_dir: string;
    options: Record<string, unknown>;
}

export interface WorkerCancelRequest {
    type: 'cancel';
    protocol_version: number;
    task_id: string;
}

export type WorkerRequest = WorkerRunRequest | WorkerCancelRequest;

/** Sidecar → Rust stdout，每行一个 JSON 事件（snake_case 字段）。 */
export interface WorkerAcceptedEvent {
    type: 'accepted';
    protocol_version: number;
    task_id: string;
}

export interface WorkerProgressEvent {
    type: 'progress';
    protocol_version: number;
    task_id: string;
    completed: number;
    total: number;
    current: string;
}

export interface WorkerResultEvent {
    type: 'result';
    protocol_version: number;
    task_id: string;
    status: 'succeeded' | 'partial' | 'failed' | 'cancelled';
    outputs: string[];
    failed: Array<{ code: ErrorCode; message: string; file?: string }>;
}

export interface WorkerErrorEvent {
    type: 'error';
    protocol_version: number;
    task_id: string;
    code: ErrorCode;
    message: string;
}

export type WorkerEvent =
    | WorkerAcceptedEvent | WorkerProgressEvent | WorkerResultEvent | WorkerErrorEvent;

/* ============================ 图片压缩 ============================ */

export interface ImageProbe {
    path: string;
    name: string;
    width: number;
    height: number;
    bytes: number;
    format: string;
    /** data URL 缩略图，不含大文件内容。 */
    thumbnail: string;
    error?: string | null;
}

export interface CompressSettings {
    quality: number;
    maxWidth?: number | null;
    maxHeight?: number | null;
    /** keep：保持原格式；webp：转 WebP。 */
    outputFormat: 'keep' | 'webp';
    /** #RRGGBB，JPEG 输出时透明区域填充色。 */
    background: string;
    /** number：编号避免同名；skip：跳过同名。 */
    conflict: 'number' | 'skip';
}

export interface CompressEstimate {
    bytes: number;
    width: number;
    height: number;
    /** 压缩后样例预览（data URL）。 */
    preview: string;
}

export interface CompressErrorItem {
    file: string;
    code: string;
    message: string;
}

export interface CompressResult {
    taskId: string;
    outputDir: string;
    total: number;
    succeeded: number;
    failed: number;
    skipped: number;
    savedBytes: number;
    errors: CompressErrorItem[];
    outputs: string[];
}

/* ============================ 图片格式转换 ============================ */

export interface ConvertSettings {
    /** png / jpeg / webp。 */
    targetFormat: 'png' | 'jpeg' | 'webp';
    /** JPEG / WebP 质量，PNG 忽略。 */
    quality: number;
    /** #RRGGBB，JPEG 输出时透明区域填充色。 */
    background: string;
    /** keep：保持主文件名仅换扩展名；suffix：追加 -<格式> 后缀。 */
    naming: 'keep' | 'suffix';
    /** number：编号避免同名；skip：跳过同名。 */
    conflict: 'number' | 'skip';
    /** 是否启用颜色调整；false 时下面三项保持默认不改变原图。 */
    adjust: boolean;
    /** -100..100，0 不变。 */
    brightness: number;
    /** 0.5..2.0，1.0 不变。 */
    contrast: number;
    /** 0.0..2.0，1.0 不变。 */
    saturation: number;
}

export interface ConvertEstimate {
    bytes: number;
    width: number;
    height: number;
    /** 转换后样例预览（data URL）。 */
    preview: string;
    /** 目标与输入格式相同（无需转换）。 */
    sameFormat: boolean;
    /** 输入是否带透明通道。 */
    hasAlpha: boolean;
}

export interface ConvertErrorItem {
    file: string;
    code: string;
    message: string;
}

export interface ConvertResult {
    taskId: string;
    outputDir: string;
    total: number;
    succeeded: number;
    failed: number;
    skipped: number;
    errors: ConvertErrorItem[];
    outputs: string[];
}

/* ============================ 文件分类整理 ============================ */

export interface OrganizeCustomRule {
    /** 文件名包含此文本时归入 folder。 */
    contains: string;
    folder: string;
}

export interface OrganizeSettings {
    /** type / date / custom。 */
    rule: 'type' | 'date' | 'custom';
    /** year-month / year-quarter（rule=date 时生效）。 */
    dateStyle: 'year-month' | 'year-quarter';
    /** rule=custom 时的归类规则列表。 */
    customRules: OrganizeCustomRule[];
    /** number / skip / stop。 */
    conflict: 'number' | 'skip' | 'stop';
}

export interface ScannedFile {
    path: string;
    name: string;
    size: number;
    /** 修改时间（Unix 毫秒）。 */
    modified: number;
    isDir: boolean;
}

export interface ScanResult {
    files: ScannedFile[];
    errors: string[];
    skipped: number;
}

export interface OrganizePreviewItem {
    source: string;
    name: string;
    folder: string;
    targetRel: string;
    /** ready / conflict。 */
    status: 'ready' | 'conflict';
}

export interface OrganizePreview {
    items: OrganizePreviewItem[];
    total: number;
    folders: number;
    conflicts: number;
    unclassified: number;
}

export interface OrganizeErrorItem {
    file: string;
    code: string;
    message: string;
}

export interface OrganizeResult {
    taskId: string;
    outputDir: string;
    total: number;
    succeeded: number;
    failed: number;
    skipped: number;
    reportPath: string;
    errors: OrganizeErrorItem[];
}

/* ============================ 重复文件查找 ============================ */

export interface DuplicateFile {
    path: string;
    name: string;
    size: number;
    /** 修改时间（Unix 毫秒）。 */
    modified: number;
    hash: string;
}

export interface DuplicateGroup {
    hash: string;
    size: number;
    files: DuplicateFile[];
    /** 建议保留项的索引。 */
    keepIndex: number;
}

export interface DuplicateScanResult {
    taskId: string;
    groups: DuplicateGroup[];
    totalFiles: number;
    duplicateGroups: number;
    /** 可释放空间（不含建议保留项）。 */
    wastedBytes: number;
    scanned: number;
    skipped: number;
    errors: string[];
}

export interface QuarantineRecord {
    original: string;
    quarantined: string;
    name: string;
}

export interface QuarantineResult {
    taskId: string;
    moved: number;
    failed: number;
    manifestPath: string;
    errors: OrganizeErrorItem[];
}

export interface RestoreResult {
    restored: number;
    failed: number;
    errors: OrganizeErrorItem[];
}

/* ============================ PDF 合并 ============================ */

export interface PdfProbe {
    path: string;
    name: string;
    bytes: number;
    /** 页数；解析失败或加密时为 0。 */
    pages: number;
    /** 是否需要密码（V1 不支持）。 */
    encrypted: boolean;
    /** 探测错误信息（可为空）。 */
    error: string;
}

export interface MergePdfRequest {
    /** 按用户排序后的输入文件路径。 */
    files: string[];
    /** 输出文件名（可含或不含 .pdf 后缀）。为空时用默认名。 */
    outputName: string;
    /** 输出文件夹。为空时取第一个输入文件的所在目录。 */
    outputDir: string;
    /** 是否为每个输入文件首页生成书签。 */
    keepBookmarks: boolean;
}

export interface PageSegment {
    name: string;
    /** 起始页（1 基，合并后文档中的页号）。 */
    from: number;
    /** 结束页（含）。 */
    to: number;
}

export interface MergePdfResult {
    taskId: string;
    outputPath: string;
    outputDir: string;
    filesCount: number;
    totalPages: number;
    bytes: number;
    segments: PageSegment[];
}

/* ============================ Excel 合并 ============================ */

export interface ExcelSheetProbe {
    name: string;
    /** 数据行数（不含表头）。 */
    rows: number;
    cols: number;
    /** 首行表头（最多前 50 列）。 */
    headers: string[];
}

export interface ExcelProbe {
    path: string;
    name: string;
    bytes: number;
    sheets: ExcelSheetProbe[];
    error: string;
}

/* ============================ 文本去重 ============================ */

/** 去重选项：预览与任务提交共用同一份配置。 */
export interface DedupeSettings {
    trim: boolean;
    ignoreCase: boolean;
    keepEmpty: boolean;
    strategy: 'first' | 'last';
}

/** 预览里的一行引用（行号为原文件 1 基行号）。 */
export interface DedupeLineRef {
    line: number;
    text: string;
}

/** 只读预览结果：不写文件、不进任务中心。 */
export interface DedupePreview {
    sourceName: string;
    originalLines: number;
    resultLines: number;
    removedLines: number;
    strategy: string;
    kept: DedupeLineRef[];
    removed: DedupeLineRef[];
    truncated: boolean;
}

/* ============================ JSON 工具 ============================ */

/** JSON 格式化选项：粘贴预览、保存、任务提交共用同一份配置。 */
export interface JsonSettings {
    mode: 'pretty' | 'minify';
    /** 缩进空格数（仅美化生效）。 */
    indent: number;
    /** 用制表符缩进（优先于 indent）。 */
    tabs: boolean;
    trailingNewline: boolean;
}

/** 校验失败的位置与原因。 */
export interface JsonErrorInfo {
    message: string;
    line: number;
    column: number;
    detail: string;
}

export interface JsonStats {
    inputBytes: number;
    outputBytes: number;
    lines: number;
    keys: number;
    depth: number;
    topType: string;
}

/** 只读预览结果：不写文件、不进任务中心。 */
export interface JsonPreview {
    valid: boolean;
    error: JsonErrorInfo | null;
    output: string;
    truncated: boolean;
    mode: string;
    stats: JsonStats;
}

/* ============================ 图片加水印 ============================ */

/** 水印位置：九宫格或平铺。 */
export type WatermarkPosition =
    | 'top-left' | 'top' | 'top-right'
    | 'left' | 'center' | 'right'
    | 'bottom-left' | 'bottom' | 'bottom-right'
    | 'tile';

export interface WatermarkSettings {
    /** 水印文字内容。 */
    text: string;
    /** 字号：相对图片短边的百分比（如 4 表示短边的 4%）。 */
    fontScale: number;
    /** #RRGGBB 文字颜色。 */
    color: string;
    /** 不透明度 0..100。 */
    opacity: number;
    /** 位置：九宫格或平铺。 */
    position: WatermarkPosition;
    /** 水印文字旋转角度（度），-90..90。 */
    rotation: number;
    /** 图片本身旋转：0 / 90 / 180 / 270（顺时针）。 */
    imageRotation: number;
    /** 平铺间距：相对字号的比例（position=tile 时生效）。 */
    gapScale: number;
    /** 非平铺时的边距：相对短边百分比。 */
    marginScale: number;
    /** 重新编码质量 1..100。 */
    quality: number;
    /** number：编号避免同名；skip：跳过同名。 */
    conflict: 'number' | 'skip';
}

export interface WatermarkEstimate {
    bytes: number;
    width: number;
    height: number;
    /** 加过水印的样例预览（data URL）。 */
    preview: string;
}

export interface WatermarkErrorItem {
    file: string;
    code: string;
    message: string;
}

export interface WatermarkResult {
    taskId: string;
    outputDir: string;
    total: number;
    succeeded: number;
    failed: number;
    skipped: number;
    errors: WatermarkErrorItem[];
    outputs: string[];
}

/* ============================ 图片去水印 ============================ */

/** 选区坐标统一用 0..1 归一化值，同一选区可按比例套用到整批图片。 */
export interface RemoveMaskRect {
    x: number;
    y: number;
    w: number;
    h: number;
}

export interface RemoveMaskPoint {
    x: number;
    y: number;
}

export interface RemoveMaskStroke {
    points: RemoveMaskPoint[];
    /** 相对图片短边的半径，0.01 = 短边 1%。 */
    radius: number;
}

export interface RemoveMask {
    rects: RemoveMaskRect[];
    strokes: RemoveMaskStroke[];
}

export interface RemoveEstimate {
    bytes: number;
    width: number;
    height: number;
    /** 修复后的样例预览（data URL）。 */
    preview: string;
    /** 被选中的像素占比 0..1。 */
    maskRatio: number;
}

export interface RemoveErrorItem {
    file: string;
    code: string;
    message: string;
}

export interface RemoveResult {
    taskId: string;
    outputDir: string;
    total: number;
    succeeded: number;
    failed: number;
    skipped: number;
    errors: RemoveErrorItem[];
    outputs: string[];
}

/* ============================ 证件照换背景 ============================ */

export interface PortraitSettings {
    /** 目标背景色 #RRGGBB。 */
    background: string;
    /** 颜色容差 0..100（越大抠掉越多）。 */
    tolerance: number;
    /** 边缘羽化半径 0..5。 */
    feather: number;
    /** 重新编码质量 1..100。 */
    quality: number;
    /** number：编号避免同名；skip：跳过同名。 */
    conflict: 'number' | 'skip';
}

export interface PortraitEstimate {
    bytes: number;
    width: number;
    height: number;
    /** 换背景后的样例预览（data URL）。 */
    preview: string;
    /** 检测到的背景色 #RRGGBB。 */
    detectedBg: string;
    /** 被判定为背景的像素占比 0..1。 */
    backgroundRatio: number;
}

export interface PortraitErrorItem {
    file: string;
    code: string;
    message: string;
}

export interface PortraitResult {
    taskId: string;
    outputDir: string;
    total: number;
    succeeded: number;
    failed: number;
    skipped: number;
    errors: PortraitErrorItem[];
    outputs: string[];
}

/* ============================ 文本比较 ============================ */

export interface CompareSettings {
    /** 忽略大小写。 */
    ignoreCase: boolean;
    /** none 按原样 / trailing 忽略行尾空白 / all 忽略全部空白。 */
    whitespace: 'none' | 'trailing' | 'all';
    /** 相同行上下文行数。 */
    context: number;
    /** 行内词级高亮。 */
    wordDiff: boolean;
}

export interface CompareRow {
    kind: 'equal' | 'del' | 'add' | 'mod' | 'gap';
    leftNo: number | null;
    rightNo: number | null;
    left: string;
    right: string;
    /** 行内变化的 UTF-16 区间 */
    leftSpans: [number, number][];
    rightSpans: [number, number][];
    gap: number;
    hunk: number;
}

export interface ComparePreview {
    leftName: string;
    rightName: string;
    identical: boolean;
    added: number;
    removed: number;
    modified: number;
    equal: number;
    hunks: number;
    totalLeft: number;
    totalRight: number;
    leftBytes: number;
    rightBytes: number;
    rows: CompareRow[];
    truncated: boolean;
    maxRows: number;
}
