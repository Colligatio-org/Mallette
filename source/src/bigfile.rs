// 大文件只读视图：后台格式化 + 只渲染可见行，避免 egui 布局整段文本。
use crate::core::format_json_progress;
use std::io::Read;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Instant;

pub struct BigView {
    pub text: std::sync::Arc<str>,
    pub lines: Vec<usize>, // 每行起始字节
}

/// 加载结果：原文与格式化结果各一份只读视图
pub struct Loaded {
    pub input: BigView,
    pub output: BigView,
}

pub struct Loader {
    pub rx: Receiver<Result<Loaded, String>>,
    pub started: Instant,
    pub source: String,
    /// 千分比进度：0-400 读取，400-1000 格式化
    pub permille: Arc<AtomicU32>,
}

const MAX_LINE: usize = 1024;

fn split_lines(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = Vec::with_capacity(text.len() / 40 + 1);
    starts.push(0usize);
    let mut line_start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        let too_long = i - line_start >= MAX_LINE;
        if too_long || b == b'\n' {
            let next = i + 1;
            if next < bytes.len() {
                starts.push(next);
            }
            line_start = next;
        }
    }
    starts
}

impl BigView {
    pub fn new(text: String) -> Self {
        let lines = split_lines(&text);
        Self { text: std::sync::Arc::from(text), lines }
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, index: usize) -> &str {
        let start = self.lines[index];
        let end = if index + 1 < self.lines.len() {
            self.lines[index + 1]
        } else {
            self.text.len()
        };
        self.text[start..end].trim_end_matches('\n')
    }
}

/// 启动后台加载：分块读文件 -> 切行 -> 格式化 -> 切行，全程回报进度。
pub fn spawn_load(path: String, compact: bool, text_only: bool) -> Loader {
    let (tx, rx) = channel();
    let source = path.clone();
    let permille = Arc::new(AtomicU32::new(0));
    let progress = permille.clone();

    std::thread::spawn(move || {
        let total = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0).max(1) as usize;
        let result = (|| -> Result<Loaded, String> {
            let mut file = std::fs::File::open(&path).map_err(|e| format!("读取失败: {e}"))?;
            let mut buf = Vec::with_capacity(total);
            let mut chunk = vec![0u8; 4 * 1024 * 1024];
            loop {
                let n = file.read(&mut chunk).map_err(|e| format!("读取失败: {e}"))?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                let p = (buf.len().min(total) as u64 * 400 / total as u64) as u32;
                progress.store(p, Ordering::Relaxed);
            }
            let text = String::from_utf8(buf).map_err(|e| format!("不是 UTF-8: {e}"))?;
            progress.store(400, Ordering::Relaxed);
            if text_only {
                let v = BigView::new(text);
                progress.store(1000, Ordering::Relaxed);
                return Ok(Loaded {
                    input: BigView { text: v.text.clone(), lines: v.lines.clone() },
                    output: v,
                });
            }
            let input = BigView::new(text);
            let formatted = format_json_progress(&input.text, compact, |seen, all| {
                let all = all.max(1) as u64;
                let p = 400 + (seen as u64 * 600 / all) as u32;
                progress.store(p.min(1000), Ordering::Relaxed);
            });
            progress.store(1000, Ordering::Relaxed);
            Ok(Loaded { input, output: BigView::new(formatted) })
        })();
        let _ = tx.send(result);
    });

    Loader { rx, started: Instant::now(), source, permille }
}
