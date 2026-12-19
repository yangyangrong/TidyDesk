#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod contract;
mod registry;
mod storage;
mod task;
mod image_compress;
mod image_convert;
mod organize;
mod duplicates;
mod pdf_merge;
mod excel_merge;
mod watermark;
mod watermark_remove;
mod portrait_bg;
mod markdown;
mod text_compare;
mod text_dedupe;
mod text_json;
mod api_studio;
use tauri::{Emitter, Manager};

/* 说明：批量重命名等会改动文件的操作已全部迁入 task.rs 的统一执行器，
 * 这里不再保留任何「绕过任务中心」的工具命令（旧 run_rename 已删除）。
 * 保留在本文件里的只有：目录打开这类无副作用的系统动作。 */

#[tauri::command]
fn reveal_directory(path:String)->Result<(),String>{
 #[cfg(target_os="macos")] let status=std::process::Command::new("open").arg(&path).status();
 #[cfg(target_os="windows")] let status=std::process::Command::new("explorer").arg(&path).status();
 #[cfg(target_os="linux")] let status=std::process::Command::new("xdg-open").arg(&path).status();
 status.map(|_|()).map_err(|e|e.to_string())
}

/* ============================ 文件关联 / 系统唤起打开 ============================ */

/// 系统通过文件关联 / 双击 / 最近文档要求打开的 Markdown 路径，等待前端取走。
#[derive(Default)]
struct OpenPaths(std::sync::Mutex<Vec<String>>);

fn is_markdown_path(path: &str) -> bool {
    match std::path::Path::new(path).extension().and_then(|e| e.to_str()) {
        Some(ext) => matches!(ext.to_ascii_lowercase().as_str(), "md" | "markdown" | "mdx"),
        None => false,
    }
}

#[tauri::command]
fn take_open_paths(state: tauri::State<'_, OpenPaths>) -> Vec<String> {
    let mut guard = match state.0.lock() {
        Ok(g) => g,
        Err(_) => return Vec::new(),
    };
    std::mem::take(&mut *guard)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(){
 // 原生菜单：macOS 屏顶菜单栏的「TidyDesk → 设置…」(⌘,) 与侧栏齿轮共用同一个设置弹框
 let builder=tauri::Builder::default().plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_fs::init())
  .manage(OpenPaths::default())
  .setup(|app| {
   let db_path = app.path().app_data_dir()?.join("tidydesk.sqlite3");
   let store = storage::TaskStore::open(&db_path).map_err(std::io::Error::other)?;
   // API Studio 与任务中心共用同一 SQLite 连接；api_studio 迁移在建表时幂等执行。
   let api_store = api_studio::store::ApiStore::new(store.shared_connection()).map_err(std::io::Error::other)?;
   app.manage(store);
   app.manage(api_store);
   app.manage(api_studio::commands::ApiRuntime::new());
   // 启动参数里的 .md 文件（Windows / Linux 文件关联双击）
   let mut initial: Vec<String> = Vec::new();
   for arg in std::env::args().skip(1) {
    let path = arg.trim_matches('"');
    if !path.is_empty() && !path.starts_with('-') && is_markdown_path(path) && std::path::Path::new(path).is_file() {
     initial.push(path.to_string());
    }
   }
   if !initial.is_empty() {
    if let Ok(mut guard) = app.state::<OpenPaths>().0.lock() {
     *guard = initial;
    }
   }
   Ok(())
  })
  /* 对外只暴露：统一任务入口 + 只读查询 + 系统动作。
   * 会改动文件的执行命令一律不再注册，避免绕过任务中心形成旁路。 */
  .invoke_handler(tauri::generate_handler![
   task::get_tool_registry,task::submit_task,task::cancel_managed_task,task::list_tasks,task::get_task,task::clear_tasks,
   reveal_directory,take_open_paths,
   image_compress::probe_images,image_compress::estimate_compress,
   image_convert::estimate_convert,
   watermark::estimate_watermark,
   watermark_remove::estimate_remove_watermark,
   portrait_bg::estimate_portrait,
   organize::scan_organize,organize::preview_organize,
   duplicates::scan_duplicates,duplicates::restore_files,duplicates::export_duplicates_csv,
   pdf_merge::probe_pdfs,pdf_merge::open_path,
   excel_merge::probe_excel,
   text_dedupe::preview_dedupe_text,text_dedupe::preview_dedupe_file,
   text_json::preview_json_text,text_json::preview_json_file,text_json::export_json_text,
   text_compare::compare_texts,text_compare::compare_files,text_compare::export_compare_report,
   api_studio::commands::api_list_collections,api_studio::commands::api_create_collection,api_studio::commands::api_update_collection,api_studio::commands::api_delete_collection,
   api_studio::commands::api_list_folders,api_studio::commands::api_create_folder,api_studio::commands::api_update_folder,api_studio::commands::api_delete_folder,
   api_studio::commands::api_list_requests,api_studio::commands::api_get_request,api_studio::commands::api_create_request,api_studio::commands::api_update_request,api_studio::commands::api_delete_request,
   api_studio::commands::api_list_environments,api_studio::commands::api_create_environment,api_studio::commands::api_update_environment,api_studio::commands::api_activate_environment,api_studio::commands::api_delete_environment,
   api_studio::commands::api_list_variables,api_studio::commands::api_list_variables_for_scope,api_studio::commands::api_create_variable,api_studio::commands::api_update_variable,api_studio::commands::api_delete_variable,
   api_studio::commands::api_resolve_request,api_studio::commands::api_execute_request,api_studio::commands::api_cancel_request,api_studio::commands::api_active_requests,
   api_studio::commands::api_list_history,api_studio::commands::api_clear_history,api_studio::commands::api_probe_network,
   markdown::read_markdown,markdown::save_markdown,
   markdown::save_markdown_image,markdown::read_image_data_url,markdown::markdown_stamp
  ]);
 #[cfg(desktop)]
 let builder=builder.menu(|app| build_app_menu(app)).on_menu_event(|app,event|{
  let id = event.id().0.as_str();
  if id == "app-settings" {
   let _=app.emit("open-settings",());
  } else {
   // 其余菜单项统一以 menu-action 事件交给前端路由（编辑器命令 / 主题切换等）
   let _=app.emit("menu-action", id.to_string());
  }
 });
 let app = builder.build(tauri::generate_context!()).expect("error while building TidyDesk");
 app.run(|app_handle, event| {
  #[cfg(any(target_os = "macos", target_os = "ios"))]
  {
   if let tauri::RunEvent::Opened { urls } = event {
    let mut paths: Vec<String> = Vec::new();
    for url in urls {
     if let Ok(path) = url.to_file_path() {
      let text = path.to_string_lossy().to_string();
      if is_markdown_path(&text) {
       paths.push(text);
      }
     }
    }
    if !paths.is_empty() {
     let state = app_handle.state::<OpenPaths>();
     let mut first = None;
     if let Ok(mut guard) = state.0.lock() {
      for path in &paths {
       guard.push(path.clone());
       if first.is_none() {
        first = Some(path.clone());
       }
      }
     }
     // 只提示第一条（前端当前只打开单文档），其余暂存在队列里由 take_open_paths 兜底
     if let Some(path) = first {
      let _ = app_handle.emit("open-markdown-path", path);
     }
    }
   }
  }
  #[cfg(not(any(target_os = "macos", target_os = "ios")))]
  {
   let _ = (app_handle, event);
  }
 });
}

#[cfg(desktop)]
fn build_app_menu<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<tauri::menu::Menu<R>> {
 use tauri::menu::{Menu,MenuItem,PredefinedMenuItem,Submenu};
 let item = |id: &str, label: &str, accel: Option<&str>| MenuItem::with_id(app, id, label, true, accel);
 let sep = || PredefinedMenuItem::separator(app);

 let settings=item("app-settings","设置…",Some("CmdOrCtrl+,"))?;

 #[cfg(target_os = "macos")]
 let app_menu=Submenu::with_items(app,"TidyDesk",true,&[
  &PredefinedMenuItem::about(app,None,None)?,
  &sep()?,
  &settings,
  &sep()?,
  &PredefinedMenuItem::services(app,None)?,
  &sep()?,
  &PredefinedMenuItem::hide(app,None)?,
  &PredefinedMenuItem::hide_others(app,None)?,
  &PredefinedMenuItem::show_all(app,None)?,
  &sep()?,
  &PredefinedMenuItem::quit(app,None)?,
 ])?;
 #[cfg(not(target_os = "macos"))]
 let app_menu=Submenu::with_items(app,"TidyDesk",true,&[
  &settings,
  &sep()?,
  &PredefinedMenuItem::quit(app,None)?,
 ])?;

 /* ---------- 文件 ---------- */
 let file_menu=Submenu::with_items(app,"文件",true,&[
  &item("md:new","新建",Some("CmdOrCtrl+N"))?,
  &item("md:open","打开…",Some("CmdOrCtrl+O"))?,
  &sep()?,
  &item("md:save","保存",Some("CmdOrCtrl+S"))?,
  &item("md:save-as","另存为…",Some("CmdOrCtrl+Shift+S"))?,
  &sep()?,
  &item("md:export-html","导出独立 HTML…",None)?,
  &item("md:export-pdf","打印 / 导出 PDF…",None)?,
  &sep()?,
  &item("md:prefs","编辑器偏好设置…",Some("CmdOrCtrl+Alt+P"))?,
  &sep()?,
  &PredefinedMenuItem::close_window(app,Some("关闭窗口"))?,
 ])?;

 /* ---------- 编辑 ---------- */
 let edit_menu=Submenu::with_items(app,"编辑",true,&[
  &item("edit:undo","撤销",Some("CmdOrCtrl+Z"))?,
  &item("edit:redo","重做",Some("CmdOrCtrl+Shift+Z"))?,
  &sep()?,
  &PredefinedMenuItem::cut(app,Some("剪切"))?,
  &PredefinedMenuItem::copy(app,Some("复制"))?,
  &PredefinedMenuItem::paste(app,Some("粘贴"))?,
  &PredefinedMenuItem::select_all(app,Some("全选"))?,
  &sep()?,
  &item("md:find","查找与替换…",Some("CmdOrCtrl+F"))?,
 ])?;

 /* ---------- 段落 ---------- */
 let paragraph_menu=Submenu::with_items(app,"段落",true,&[
  &item("md:h0","正文",Some("CmdOrCtrl+0"))?,
  &item("md:h1","一级标题",Some("CmdOrCtrl+1"))?,
  &item("md:h2","二级标题",Some("CmdOrCtrl+2"))?,
  &item("md:h3","三级标题",Some("CmdOrCtrl+3"))?,
  &item("md:h4","四级标题",Some("CmdOrCtrl+4"))?,
  &item("md:h5","五级标题",Some("CmdOrCtrl+5"))?,
  &item("md:h6","六级标题",Some("CmdOrCtrl+6"))?,
  &sep()?,
  &item("md:quote","引用",Some("CmdOrCtrl+Shift+Q"))?,
  &item("md:ul","无序列表",Some("CmdOrCtrl+Shift+8"))?,
  &item("md:ol","有序列表",Some("CmdOrCtrl+Shift+7"))?,
  &item("md:task","任务列表",Some("CmdOrCtrl+Shift+9"))?,
  &sep()?,
  &item("md:table","表格",None)?,
  &item("md:code-block","代码块",None)?,
  &item("md:hr","分隔线",None)?,
 ])?;

 /* ---------- 格式 ---------- */
 let format_menu=Submenu::with_items(app,"格式",true,&[
  &item("md:bold","加粗",Some("CmdOrCtrl+B"))?,
  &item("md:italic","斜体",Some("CmdOrCtrl+I"))?,
  &item("md:strike","删除线",Some("CmdOrCtrl+Shift+X"))?,
  &item("md:mark","高亮",Some("CmdOrCtrl+Shift+H"))?,
  &item("md:inline-code","行内代码",Some("CmdOrCtrl+E"))?,
  &sep()?,
  // 不绑 ⌘K：外壳全局用 ⌘K 打开搜索，编辑器内仍可由 keydown 处理
  &item("md:link","链接",None)?,
 ])?;

 /* ---------- 视图 ---------- */
 let view_menu=Submenu::with_items(app,"视图",true,&[
  &item("md:toggle-mode","切换可视化 / 源码",Some("CmdOrCtrl+Shift+M"))?,
  &item("md:focus","专注模式",Some("CmdOrCtrl+Shift+P"))?,
  &sep()?,
  &PredefinedMenuItem::fullscreen(app,Some("切换全屏"))?,
 ])?;

 /* ---------- 主题 ---------- */
 let theme_menu=Submenu::with_items(app,"主题",true,&[
  &item("theme:light","浅色",None)?,
  &item("theme:dark","深色",None)?,
  &item("theme:system","跟随系统",None)?,
 ])?;

 /* ---------- 帮助 ---------- */
 let help_menu=Submenu::with_items(app,"帮助",true,&[
  &item("help:prefs","快捷键与设置…",None)?,
  &PredefinedMenuItem::about(app,None,None)?,
 ])?;

 Menu::with_items(app,&[
  &app_menu,&file_menu,&edit_menu,&paragraph_menu,&format_menu,&view_menu,&theme_menu,&help_menu,
 ])
}
fn main(){run()}
