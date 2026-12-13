export type RuleType='prefix'|'suffix'|'replace'|'sequence';
export interface RenameRule { type:RuleType; value:string; find?:string; replacement?:string; start?:number; digits?:number; }
export interface RenameItem { source:string; original:string; proposed:string; status:'ready'|'conflict'|'done'|'failed'; error?:string; }
export interface TaskRecord { id:string; name:string; createdAt:string; status:'已完成'|'部分失败'|'已取消'|'处理中'; total:number; succeeded:number; failed:number; outputDir:string; }
export interface ToolInfo { id:string; name:string; category:string; description:string; icon:string; status:'ready'|'coming'; aliases:string[]; }
