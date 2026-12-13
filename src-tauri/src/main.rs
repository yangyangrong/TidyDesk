mod contract;
mod image_compress;
mod image_convert;
mod organize;
mod duplicates;
mod pdf_merge;
mod watermark;
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}, time::Duration};
use tauri::Emitter;

#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct RenameRequest { files: Vec<String>, output_dir: String, rule: String, value: String, find: Option<String>, replacement: Option<String>, start: Option<u32>, digits: Option<usize> }
#[derive(Serialize, Clone)]
#[serde(rename_all="camelCase")]
struct RenameProgress { task_id: String, completed: usize, total: usize, current: String, succeeded: usize, failed: usize }
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
struct RenameResult { task_id: String, output_dir: String, total: usize, succeeded: usize, failed: usize, errors: Vec<String> }
fn next_name(file: &Path, req: &RenameRequest, index: usize) -> String {
 let name=file.file_stem().unwrap_or_default().to_string_lossy(); let ext=file.extension().map(|s|s.to_string_lossy().to_string());
 let base=match req.rule.as_str(){"prefix"=>format!("{}{}",req.value,name),"suffix"=>format!("{}{}",name,req.value),"replace"=>name.replace(req.find.as_deref().unwrap_or(""),req.replacement.as_deref().unwrap_or("")),"sequence"=>format!("{}{:0width$}",req.value,req.start.unwrap_or(1)+index as u32,width=req.digits.unwrap_or(2)),_=>name.to_string()};
 match ext {Some(ext) if !base.ends_with(&format!(".{ext}"))=>format!("{base}.{ext}"),_=>base}
}
#[tauri::command]
async fn run_rename(app: tauri::AppHandle, req: RenameRequest) -> Result<RenameResult,String> {
 tauri::async_runtime::spawn_blocking(move || {
  if req.files.is_empty(){return Err("请先选择文件".into())}
  let task_id=format!("task-{}",chrono::Utc::now().timestamp_millis()); let output=PathBuf::from(&req.output_dir); fs::create_dir_all(&output).map_err(|e|e.to_string())?;
  let mut succeeded=0;let mut failed=0;let mut errors=Vec::new();let total=req.files.len();
  for (i,src) in req.files.iter().enumerate(){let source=PathBuf::from(src);let name=next_name(&source,&req,i);let dest=output.join(name);let result=if !source.exists(){Err("源文件不存在".to_string())}else if dest.exists(){Err("目标文件已存在".to_string())}else{fs::copy(&source,&dest).map(|_|()).map_err(|e|e.to_string())};
   match result {Ok(())=>succeeded+=1,Err(e)=>{failed+=1;errors.push(format!("{}：{}",source.file_name().unwrap_or_default().to_string_lossy(),e));}}
   let _=app.emit("rename-progress",RenameProgress{task_id:task_id.clone(),completed:i+1,total,current:source.file_name().unwrap_or_default().to_string_lossy().to_string(),succeeded,failed});
   std::thread::sleep(Duration::from_millis(8));
  }
  Ok(RenameResult{task_id,output_dir:output.to_string_lossy().to_string(),total,succeeded,failed,errors})
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
fn reveal_directory(path:String)->Result<(),String>{
 #[cfg(target_os="macos")] let status=std::process::Command::new("open").arg(&path).status();
 #[cfg(target_os="windows")] let status=std::process::Command::new("explorer").arg(&path).status();
 #[cfg(target_os="linux")] let status=std::process::Command::new("xdg-open").arg(&path).status();
 status.map(|_|()).map_err(|e|e.to_string())
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(){tauri::Builder::default().plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_fs::init()).invoke_handler(tauri::generate_handler![run_rename,reveal_directory,image_compress::probe_images,image_compress::estimate_compress,image_compress::compress_images,image_compress::cancel_task,image_convert::estimate_convert,image_convert::convert_images,organize::scan_organize,organize::preview_organize,organize::run_organize,duplicates::scan_duplicates,duplicates::quarantine_files,duplicates::restore_files,duplicates::export_duplicates_csv,pdf_merge::probe_pdfs,pdf_merge::merge_pdfs,pdf_merge::open_path,watermark::estimate_watermark,watermark::watermark_images]).run(tauri::generate_context!()).expect("error while running TidyDesk");}
fn main(){run()}
