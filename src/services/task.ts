/**
 * 统一任务入口（前端唯一出口）
 *
 * 所有会改动文件的操作都必须经 submit_task 提交到 Rust Host，
 * 由任务中心负责持久化、进度、取消与结果事件。
 * 页面不直接调用工具原生命令，避免出现「任务中心看不到」的旁路。
 */
import {invoke} from '@tauri-apps/api/core';
import type {Task, TaskItem, TaskRequest, TaskStatus} from '../types';

/** 已接入统一执行器的工具 id（与 registry.rs 的 task_runner 一一对应） */
export type ManagedToolId =
    | 'rename' | 'organize' | 'duplicates'
    | 'image-compress' | 'image-convert' | 'image-watermark' | 'image-watermark-remove' | 'image-portrait-bg'
    | 'pdf-merge' | 'excel-merge' | 'text-dedupe' | 'text-json' | 'text-compare';

export interface ManagedTaskResult {
    taskId: string;
    status: TaskStatus;
    outputs: string[];
    failed: Array<{ code: string; message: string; file?: string }>;
    metrics?: Record<string, unknown>;
    managed?: boolean;
}

/** 提交任务，返回已入库的任务摘要 */
export async function submitTask(req: TaskRequest): Promise<Task> {
    return invoke<Task>('submit_task', {req});
}

/** 取消运行中的任务（走任务中心，不直接操作工具内部标志） */
export async function cancelManagedTask(taskId: string): Promise<void> {
    return invoke('cancel_managed_task', {taskId});
}

/** 读取任务详情：终态计数以数据库为准，避免与事件竞态 */
export async function fetchTask(taskId: string): Promise<{ task: Task; items: TaskItem[] } | null> {
    return invoke<{ task: Task; items: TaskItem[] } | null>('get_task', {taskId});
}
