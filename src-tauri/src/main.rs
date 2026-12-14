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
mod watermark;
mod watermark_remove;
mod portrait_bg;
mod markdown;
mod text_compare;
mod text_dedupe;
mod text_json;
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
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(){
 // 原生菜单：macOS 屏顶菜单栏的「TidyDesk → 设置…」(⌘,) 与侧栏齿轮共用同一个设置弹框
 let builder=tauri::Builder::default().plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_fs::init())
  .setup(|app| {
   let db_path = app.path().app_data_dir()?.join("tidydesk.sqlite3");
   let store = storage::TaskStore::open(&db_path).map_err(std::io::Error::other)?;
   app.manage(store);
   Ok(())
  })
  /* 对外只暴露：统一任务入口 + 只读查询 + 系统动作。
   * 会改动文件的执行命令一律不再注册，避免绕过任务中心形成旁路。 */
  .invoke_handler(tauri::generate_handler![
   task::get_tool_registry,task::submit_task,task::cancel_managed_task,task::list_tasks,task::get_task,task::clear_tasks,
   reveal_directory,
   image_compress::probe_images,image_compress::estimate_compress,
   image_convert::estimate_convert,
   watermark::estimate_watermark,
   watermark_remove::estimate_remove_watermark,
   portrait_bg::estimate_portrait,
   organize::scan_organize,organize::preview_organize,
   duplicates::scan_duplicates,duplicates::restore_files,duplicates::export_duplicates_csv,
   pdf_merge::probe_pdfs,pdf_merge::open_path,
   text_dedupe::preview_dedupe_text,text_dedupe::preview_dedupe_file,
   text_json::preview_json_text,text_json::preview_json_file,text_json::export_json_text,
   text_compare::compare_texts,text_compare::compare_files,text_compare::export_compare_report,
   markdown::read_markdown,markdown::save_markdown,
   markdown::save_markdown_image,markdown::read_image_data_url
  ]);
 #[cfg(desktop)]
 let builder=builder.menu(|app| build_app_menu(app)).on_menu_event(|app,event|{
  if event.id().0=="app-settings" { let _=app.emit("open-settings",()); }
 });
 builder.run(tauri::generate_context!()).expect("error while running TidyDesk");
}

#[cfg(desktop)]
fn build_app_menu<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<tauri::menu::Menu<R>> {
 use tauri::menu::{Menu,MenuItem,PredefinedMenuItem,Submenu};
 let settings=MenuItem::with_id(app,"app-settings","设置…",true,Some("CmdOrCtrl+,"))?;

 #[cfg(target_os = "macos")]
 let app_menu=Submenu::with_items(app,"TidyDesk",true,&[
  &PredefinedMenuItem::about(app,None,None)?,
  &PredefinedMenuItem::separator(app)?,
  &settings,
  &PredefinedMenuItem::separator(app)?,
  &PredefinedMenuItem::services(app,None)?,
  &PredefinedMenuItem::separator(app)?,
  &PredefinedMenuItem::hide(app,None)?,
  &PredefinedMenuItem::hide_others(app,None)?,
  &PredefinedMenuItem::show_all(app,None)?,
  &PredefinedMenuItem::separator(app)?,
  &PredefinedMenuItem::quit(app,None)?,
 ])?;
 #[cfg(not(target_os = "macos"))]
 let app_menu=Submenu::with_items(app,"TidyDesk",true,&[
  &settings,
  &PredefinedMenuItem::separator(app)?,
  &PredefinedMenuItem::quit(app,None)?,
 ])?;

 let edit_menu=Submenu::with_items(app,"编辑",true,&[
  &PredefinedMenuItem::undo(app,None)?,
  &PredefinedMenuItem::redo(app,None)?,
  &PredefinedMenuItem::separator(app)?,
  &PredefinedMenuItem::cut(app,None)?,
  &PredefinedMenuItem::copy(app,None)?,
  &PredefinedMenuItem::paste(app,None)?,
  &PredefinedMenuItem::select_all(app,None)?,
 ])?;

 let window_menu=Submenu::with_items(app,"窗口",true,&[
  &PredefinedMenuItem::minimize(app,None)?,
  &PredefinedMenuItem::maximize(app,None)?,
  &PredefinedMenuItem::separator(app)?,
  &PredefinedMenuItem::close_window(app,None)?,
 ])?;

 Menu::with_items(app,&[&app_menu,&edit_menu,&window_menu])
}
fn main(){run()}
