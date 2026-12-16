/**
 * API Studio 前端契约（与 Rust src-tauri/src/api_studio/models.rs 一一对应）。
 * 所有字段 camelCase，由 Tauri serde rename_all="camelCase" 对齐。
 */

/* ============================ 请求配置 ============================ */

export interface ApiKeyValue {
    key: string;
    value: string;
    description: string;
    enabled: boolean;
}

export type ApiAuthType = 'none' | 'basic' | 'bearer' | 'api-key';

export interface ApiAuthConfig {
    authType: ApiAuthType;
    username: string;
    password: string;
    token: string;
    /** header | query */
    keyIn: string;
    keyName: string;
    keyValue: string;
}

export type ApiBodyType = 'none' | 'json' | 'text' | 'xml' | 'form-urlencoded' | 'form-data' | 'binary';

export interface ApiFormField {
    key: string;
    value: string;
    enabled: boolean;
    isFile: boolean;
    fileName: string;
}

export interface ApiBodyConfig {
    bodyType: ApiBodyType;
    content: string;
    formData: ApiFormField[];
}

export interface ApiSettingsConfig {
    /** 毫秒，默认 30000 */
    timeoutMs: number;
    followRedirects: boolean;
    verifyTls: boolean;
}

export interface ApiRequestConfig {
    params: ApiKeyValue[];
    headers: ApiKeyValue[];
    body: ApiBodyConfig;
    auth: ApiAuthConfig;
    settings: ApiSettingsConfig;
}

export function defaultApiConfig(): ApiRequestConfig {
    return {
        params: [],
        headers: [],
        body: {bodyType: 'none', content: '', formData: []},
        auth: {authType: 'none', username: '', password: '', token: '', keyIn: 'header', keyName: '', keyValue: ''},
        settings: {timeoutMs: 30000, followRedirects: true, verifyTls: true},
    };
}

/* ============================ 持久化实体 ============================ */

export interface ApiCollection {
    id: string;
    name: string;
    description: string;
    parentId: string | null;
    sortOrder: number;
    createdAt: number;
    updatedAt: number;
}

export interface ApiFolder {
    id: string;
    collectionId: string;
    parentId: string | null;
    name: string;
    sortOrder: number;
    createdAt: number;
    updatedAt: number;
}

export interface ApiSavedRequest {
    id: string;
    collectionId: string;
    folderId: string | null;
    name: string;
    method: string;
    url: string;
    config: ApiRequestConfig;
    sortOrder: number;
    createdAt: number;
    updatedAt: number;
}

export interface ApiEnvironment {
    id: string;
    name: string;
    description: string;
    isActive: boolean;
    createdAt: number;
    updatedAt: number;
}

export type ApiVarScope = 'global' | 'collection' | 'environment' | 'local';

export interface ApiVariable {
    id: string;
    scopeType: ApiVarScope;
    scopeId: string;
    key: string;
    value: string;
    isSecret: boolean;
    enabled: boolean;
    createdAt: number;
    updatedAt: number;
}

export interface ApiHistoryEntry {
    id: string;
    requestId: string;
    name: string;
    method: string;
    url: string;
    statusCode: number;
    statusText: string;
    durationMs: number;
    responseSize: number;
    success: boolean;
    errorMessage: string;
    /** JSON 字符串：ApiRequestConfig 快照 */
    requestSnapshot: string;
    responsePreview: string;
    createdAt: number;
}

/* ============================ 执行结果 ============================ */

export interface ApiResponseHeader {
    name: string;
    value: string;
}

export interface ApiCookie {
    name: string;
    value: string;
    domain: string;
    path: string;
}

export interface ApiExecutionResult {
    requestId: string;
    status: number;
    statusText: string;
    headers: ApiResponseHeader[];
    cookies: ApiCookie[];
    body: string;
    sizeBytes: number;
    elapsedMs: number;
    finalUrl: string;
    redirected: boolean;
    binary: boolean;
    success: boolean;
    errorMessage: string;
    startedAt: number;
    resolvedUrl: string;
}

export interface ApiResolvePreview {
    resolvedUrl: string;
    config: ApiRequestConfig;
    missingVariables: string[];
    availableKeys: string[];
}

export interface ApiExecutePayload {
    name?: string;
    method: string;
    url: string;
    config: ApiRequestConfig;
    collectionId?: string;
}

/* ============================ 编辑器标签页 ============================ */

/** 顶部多标签里的一个请求编辑态。 */
export interface ApiTab {
    /** 标签唯一 id（本地生成） */
    tabId: string;
    /** 已保存请求的 id；新建但没保存时为 null */
    requestId: string | null;
    name: string;
    method: string;
    url: string;
    config: ApiRequestConfig;
    /** 与上次保存相比是否有改动 */
    dirty: boolean;
    /** 是否正在发送 */
    sending: boolean;
    /** 本次执行 id，用于取消 */
    activeRequestId: string | null;
}
