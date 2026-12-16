/**
 * API Studio 服务层：所有 Tauri 命令的 invoke 封装统一放这里，
 * 页面不直接写 invoke 字符串，便于维护命名契约。
 */
import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import type {
    ApiCollection,
    ApiEnvironment,
    ApiExecutePayload,
    ApiExecutionResult,
    ApiFolder,
    ApiHistoryEntry,
    ApiRequestConfig,
    ApiResolvePreview,
    ApiSavedRequest,
    ApiVariable,
    ApiVarScope,
} from '../types/apiStudio';

export interface ApiExecuteAck { requestId: string }

const isDesktop = () => '__TAURI_INTERNALS__' in window;

/* ---------- 集合 ---------- */
export const listCollections = () => invoke<ApiCollection[]>('api_list_collections');
export const createCollection = (name: string, description = '', parentId: string | null = null) =>
    invoke<ApiCollection>('api_create_collection', {name, description, parentId});
export const updateCollection = (collection: ApiCollection) =>
    invoke<void>('api_update_collection', {collection});
export const deleteCollection = (id: string) =>
    invoke<void>('api_delete_collection', {id});

/* ---------- 文件夹 ---------- */
export const listFolders = () => invoke<ApiFolder[]>('api_list_folders');
export const createFolder = (collectionId: string, parentId: string | null, name: string) =>
    invoke<ApiFolder>('api_create_folder', {collectionId, parentId, name});
export const updateFolder = (folder: ApiFolder) =>
    invoke<void>('api_update_folder', {folder});
export const deleteFolder = (id: string) =>
    invoke<void>('api_delete_folder', {id});

/* ---------- 请求 ---------- */
export const listRequests = () => invoke<ApiSavedRequest[]>('api_list_requests');
export const getRequest = (id: string) => invoke<ApiSavedRequest | null>('api_get_request', {id});
export const createRequest = (
    collectionId: string, folderId: string | null, name: string,
    method = 'GET', url = '', config?: ApiRequestConfig,
) => invoke<ApiSavedRequest>('api_create_request', {collectionId, folderId, name, method, url, config});
export const updateRequest = (request: ApiSavedRequest) =>
    invoke<void>('api_update_request', {request});
export const deleteRequest = (id: string) =>
    invoke<void>('api_delete_request', {id});

/* ---------- 环境 ---------- */
export const listEnvironments = () => invoke<ApiEnvironment[]>('api_list_environments');
export const createEnvironment = (name: string, description = '') =>
    invoke<ApiEnvironment>('api_create_environment', {name, description});
export const updateEnvironment = (environment: ApiEnvironment) =>
    invoke<void>('api_update_environment', {environment});
export const activateEnvironment = (id: string) =>
    invoke<void>('api_activate_environment', {id});
export const deleteEnvironment = (id: string) =>
    invoke<void>('api_delete_environment', {id});

/* ---------- 变量 ---------- */
export const listVariables = () => invoke<ApiVariable[]>('api_list_variables');
export const listVariablesForScope = (scopeType: ApiVarScope, scopeId: string) =>
    invoke<ApiVariable[]>('api_list_variables_for_scope', {scopeType, scopeId});
export const createVariable = (
    scopeType: ApiVarScope, scopeId: string, key: string, value: string, isSecret = false,
) => invoke<ApiVariable>('api_create_variable', {scopeType, scopeId, key, value, isSecret});
export const updateVariable = (variable: ApiVariable) =>
    invoke<void>('api_update_variable', {variable});
export const deleteVariable = (id: string) =>
    invoke<void>('api_delete_variable', {id});

/* ---------- 变量预览 / 执行 / 取消 ---------- */
export const resolveRequest = (url: string, config: ApiRequestConfig, collectionId: string | null) =>
    invoke<ApiResolvePreview>('api_resolve_request', {url, config, collectionId});
export const executeRequest = (payload: ApiExecutePayload) =>
    invoke<ApiExecuteAck>('api_execute_request', {payload});
/** 监听请求完成事件；返回取消监听的函数。 */
export const onRequestResult = (handler: (result: ApiExecutionResult) => void) =>
    listen<ApiExecutionResult>('api:request-result', event => handler(event.payload));
export const cancelRequest = (requestId: string) =>
    invoke<boolean>('api_cancel_request', {requestId});
export const activeRequests = () => invoke<number>('api_active_requests');
export const probeNetwork = () => invoke<boolean>('api_probe_network');

/* ---------- 历史 ---------- */
export const listHistory = (limit = 100) => invoke<ApiHistoryEntry[]>('api_list_history', {limit});
export const clearHistory = () => invoke<void>('api_clear_history');

export {isDesktop};
