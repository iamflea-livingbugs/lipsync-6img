use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// 存档位置：优先 exe 同目录的 lipsync-data/（便携，连数据一起拷走就能换电脑），
/// 写不进去（比如装在 Program Files）再退到 %APPDATA%\lipsync-app。
fn save_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let d = dir.join("lipsync-data");
            if fs::create_dir_all(&d).is_ok() {
                let probe = d.join(".write-probe");
                if fs::write(&probe, b"1").is_ok() {
                    let _ = fs::remove_file(&probe);
                    return d;
                }
            }
        }
    }
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    let d = PathBuf::from(base).join("lipsync-app");
    let _ = fs::create_dir_all(&d);
    d
}

fn save_path() -> PathBuf {
    save_dir().join("workspace.json")
}

#[tauri::command]
fn save_path_info() -> String {
    save_path().to_string_lossy().to_string()
}

/// 读存档。文件不存在返回空串，前端按"还没有存档"处理。
#[tauri::command]
fn read_save() -> Result<String, String> {
    match fs::read_to_string(save_path()) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("读取存档失败：{}", e)),
    }
}

/// 写存档。先写 .tmp 再改名，写到一半断电不会把旧存档毁掉。
#[tauri::command]
fn write_save(data: String) -> Result<(), String> {
    let p = save_path();
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| format!("建目录失败：{}", e))?;
    }
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, data.as_bytes()).map_err(|e| format!("写临时文件失败：{}", e))?;
    fs::rename(&tmp, &p).map_err(|e| format!("替换存档失败：{}", e))?;
    Ok(())
}

/// 在资源管理器里定位存档文件，方便备份
#[tauri::command]
fn reveal_save() -> Result<(), String> {
    let p = save_path();
    std::process::Command::new("explorer")
        .arg(format!("/select,{}", p.to_string_lossy()))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/* ---------------- 导出位置 ---------------- */

/// 前端把 blob 转成 base64 分块传过来，这里逐块解码写盘。
/// 手写解码，避免为一个小功能拉新的 crate。
fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for c in s.bytes() {
        let v: u32 = match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return Err("导出数据不是有效的 base64".to_string()),
        };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

/// 弹系统自带的选择文件夹对话框，返回真实路径；取消返回 null。
/// 走 PowerShell 的 WinForms 对话框，零额外依赖；CREATE_NO_WINDOW 不闪控制台。
#[tauri::command]
fn pick_folder() -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = r#"[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = 'Select output folder'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { [Console]::Out.Write($d.SelectedPath) }"#;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("无法启动文件夹选择器：{}", e))?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(if s.is_empty() { None } else { Some(s) })
}

/// 追加写一块导出数据。append=false 时先清空文件，true 时接在后面。
/// name 只取文件名部分，防止拼出目录穿越。
#[tauri::command]
fn write_export_chunk(dir: String, name: String, data: String, append: bool) -> Result<(), String> {
    let bytes = b64_decode(&data)?;
    let dir_p = PathBuf::from(&dir);
    fs::create_dir_all(&dir_p).map_err(|e| format!("建目录失败：{}", e))?;
    let safe = Path::new(&name)
        .file_name()
        .ok_or_else(|| "文件名不合法".to_string())?;
    let p = dir_p.join(safe);

    let mut opt = fs::OpenOptions::new();
    opt.create(true).write(true);
    if append {
        opt.append(true);
    } else {
        opt.truncate(true);
    }
    let mut f = opt.open(&p).map_err(|e| format!("打开输出文件失败：{}", e))?;
    f.write_all(&bytes).map_err(|e| format!("写入失败：{}", e))?;
    Ok(())
}

/// 导出目录里是否已有这个文件名，导出前用来判断重名
#[tauri::command]
fn path_exists(dir: String, name: String) -> bool {
    let safe = match Path::new(&name).file_name() {
        Some(s) => s,
        None => return false,
    };
    PathBuf::from(&dir).join(safe).is_file()
}

/// 在资源管理器里打开导出目录
#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.is_dir() {
        return Err(format!("目录不存在：{}", path));
    }
    std::process::Command::new("explorer")
        .arg(p.to_string_lossy().to_string())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            read_save,
            write_save,
            save_path_info,
            reveal_save,
            pick_folder,
            write_export_chunk,
            path_exists,
            open_folder
        ])
        .run(tauri::generate_context!())
        .expect("启动失败");
}
