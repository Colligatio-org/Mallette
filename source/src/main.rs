// Mallette（Linux 版）：界面用 eframe/egui，逻辑全在 core.rs。
// 四个工作区跟 Win32 版对齐：JSON / 正则 / 编码哈希 / 时间戳。

mod bigfile;
mod core;

use bigfile::{spawn_load, BigView, Loader};
use core::*;
use eframe::egui;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Json,
    Regex,
    Hash,
    Time,
}

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    Zh,
    En,
}

struct Picker {
    open: bool,
    save: bool,
    dir: PathBuf,
    name: String,
}

/// 每个标签各自保留状态，切回来能看到上次的内容
struct TabState {
    input: String,
    extra: String,
    output: String,
    big: Option<BigView>,
    big_input: Option<BigView>,
    big_extra: Option<BigView>,
}

pub struct App {
    tab: Tab,
    lang: Lang,
    input: String,
    output: String,
    extra: String,
    status: String,
    regex_preview: Option<egui::text::LayoutJob>,
    picker: Picker,
    tree_open: bool,
    about_open: bool,
    help_open: bool,
    on_top: bool,
    big: Option<BigView>,
    big_input: Option<BigView>,
    big_extra: Option<BigView>,
    regex_ranges: Vec<(usize, usize)>,
    loader: Option<Loader>,
    states: [Option<TabState>; 4],
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, initial: Option<String>, start_regex: bool) -> Self {
        install_cjk_font(&cc.egui_ctx);
        let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let mut app = Self {
            tab: Tab::Json,
            lang: Lang::Zh,
            input: String::new(),
            output: String::new(),
            extra: String::new(),
            status: String::new(),
            regex_preview: None,
            picker: Picker { open: false, save: false, dir, name: String::new() },
            tree_open: false,
            about_open: false,
            help_open: false,
            on_top: false,
            big: None,
            big_input: None,
            big_extra: None,
            regex_ranges: Vec::new(),
            loader: None,
            states: [None, None, None, None],
        };
        if start_regex {
            app.tab = Tab::Regex;
        }        if let Some(path) = initial {
            app.open_path(PathBuf::from(path));
        }
        app
    }

    /// 切换标签：先把当前内容存进本标签，再恢复目标标签的内容
    fn switch_tab(&mut self, new: Tab) {
        if new == self.tab {
            return;
        }
        let idx = self.tab as usize;
        self.states[idx] = Some(TabState {
            input: std::mem::take(&mut self.input),
            extra: std::mem::take(&mut self.extra),
            output: std::mem::take(&mut self.output),
            big: self.big.take(),
            big_input: self.big_input.take(),
            big_extra: self.big_extra.take(),
        });

        match self.states[new as usize].take() {
            Some(s) => {
                self.input = s.input;
                self.extra = s.extra;
                self.output = s.output;
                self.big = s.big;
                self.big_input = s.big_input;
                self.big_extra = s.big_extra;
            }
            None => {
                self.input.clear();
                self.extra.clear();
                self.output.clear();
                self.big = None;
                self.big_input = None;
                self.big_extra = None;
            }
        }

        self.regex_preview = None;
        self.tab = new;
        if new == Tab::Regex {
            if self.big_extra.is_some() {
                self.run_regex_big();
            } else {
                self.run_regex();
            }
        } else {
            self.status = format!("{} {}", self.t("已切换到", "Switched to"), self.tab_label(new));
        }
    }

    /// 大文件走后台 + 虚拟化视图，小文件直接读进输入框。
    fn open_path(&mut self, path: PathBuf) {
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let name = path.display().to_string();
        if size > 4 * 1024 * 1024 {
            let text_only = self.tab == Tab::Regex;
            self.loader = Some(spawn_load(name, false, text_only));
            self.status = self.t("后台格式化中…", "Formatting in background…").into();
        } else {
            self.import(&path);
        }
    }

    fn poll_loader(&mut self) {
        let done = match &self.loader {
            Some(l) => match l.rx.try_recv() {
                Ok(res) => Some((res, l.started.elapsed(), l.source.clone())),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(_) => Some((Err("加载线程中断".to_string()), l.started.elapsed(), String::new())),
            },
            None => None,
        };
        if let Some((res, elapsed, source)) = done {
            self.loader = None;
            match res {
                Ok(loaded) => {
                    let lines = loaded.output.line_count();
                    let in_lines = loaded.input.line_count();
                    if self.tab == Tab::Regex {
                        self.big_extra = Some(loaded.input);
                        self.status = format!(
                            "{} {} · {} {} · {:.1}s",
                            self.t("已加载", "Loaded"),
                            source,
                            in_lines,
                            self.t("行", "lines"),
                            elapsed.as_secs_f64()
                        );
                    } else {
                        self.big = Some(loaded.output);
                        self.big_input = Some(loaded.input);                        self.status = format!(
                            "{} {} · {} {} · {} {} · {:.1}s",
                            self.t("已加载", "Loaded"),
                            source,
                            in_lines,
                            self.t("行", "lines"),
                            lines,
                            self.t("输出行", "out"),
                            elapsed.as_secs_f64()
                        );
                    }
                }
                Err(e) => {
                    self.status = format!("{}: {e}", self.t("加载失败", "Load failed"));
                }
            }
        }
    }

    fn t(&self, zh: &'static str, en: &'static str) -> &'static str {
        match self.lang {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }

    fn tab_label(&self, t: Tab) -> &'static str {
        match t {
            Tab::Json => "JSON",
            Tab::Regex => self.t("正则", "Regex"),
            Tab::Hash => self.t("编码哈希", "Hash/Codec"),
            Tab::Time => self.t("时间戳", "Timestamp"),
        }
    }

    fn run(&mut self) {
        match self.tab {
            Tab::Json => {
                let compact = self.extra.contains("compact") || self.extra.contains("压缩");
                self.output = format_json(&self.input, compact);
                self.tree_open = false;
                self.status = match (self.lang, compact) {
                    (Lang::Zh, true) => "JSON 压缩完成".into(),
                    (Lang::Zh, false) => "JSON 格式化完成".into(),
                    (Lang::En, true) => "JSON minified".into(),
                    (Lang::En, false) => "JSON formatted".into(),
                };
            }
            Tab::Regex => {
                if self.big_extra.is_some() {
                    self.run_regex_big();
                } else {
                    self.run_regex();
                }
            }
            Tab::Hash => {
                let e = self.extra.to_lowercase();
                self.output = if e.contains("md5") {
                    md5_hex(self.input.as_bytes())
                } else if e.contains("sha256") {
                    sha256_hex(self.input.as_bytes())
                } else if e.contains("b64d") || self.extra.contains("Base64解码") {
                    match b64_decode(&self.input) {
                        Ok(v) => String::from_utf8_lossy(&v).into_owned(),
                        Err(err) => format!("Base64: {err}"),
                    }
                } else if e.contains("urld") || self.extra.contains("URL解码") {
                    url_decode(&self.input)
                } else if e.contains("url") {
                    url_encode(&self.input)
                } else {
                    b64_encode(self.input.as_bytes())
                };
                self.status = self.t("编码/哈希完成", "Hash/Codec done").into();
            }
            Tab::Time => {
                let e = self.extra.trim().to_lowercase();
                match self.input.trim().parse::<i64>() {
                    Ok(ts) => {
                        let (local, utc) = ts_to_strings(ts);
                        self.output = match e.as_str() {
                            "utc" => format!("UTC:   {utc}"),
                            "local" => format!("Local: {local}"),
                            _ => format!("Local: {local}\nUTC:   {utc}"),
                        };
                        self.status = self.t("时间戳转换完成", "Timestamp converted").into();
                    }
                    Err(_) => {
                        let as_utc = e == "utc" || self.input.trim().ends_with('Z');
                        self.output = match date_to_ts(&self.input, as_utc) {
                            Ok(v) => v.to_string(),
                            Err(msg) => msg,
                        };
                        self.status = self.t("日期转换完成", "Date converted").into();
                    }
                }
            }
        }
    }

    fn run_regex(&mut self) {
        if self.big_extra.is_some() {
            return;
        }
        let pat = self.input.trim().to_string();
        self.regex_preview = None;
        if pat.is_empty() {
            self.output = self.extra.clone();
            self.status = self.t("输入正则后实时匹配", "Type a pattern to match").into();
            return;
        }
        match regex::Regex::new(&pat) {
            Ok(re) => {
                let mut count = 0usize;
                let mut job = egui::text::LayoutJob::default();
                let mut last = 0usize;
                // 预览只渲染前 200 KB，超大文本交给 egui 会卡死
                let limit = self.extra.len().min(200 * 1024);
                let slice = &self.extra[..limit];
                for m in re.find_iter(slice) {
                    count += 1;
                    if count > 10000 {
                        break;
                    }
                    job.append(
                        &slice[last..m.start()],
                        0.0,
                        egui::TextFormat::simple(
                            egui::FontId::monospace(13.0),
                            egui::Color32::LIGHT_GRAY,
                        ),
                    );
                    job.append(
                        &slice[m.start()..m.end()],
                        0.0,
                        egui::TextFormat::simple(egui::FontId::monospace(13.0), egui::Color32::RED),
                    );
                    last = m.end();
                }
                job.append(
                    &slice[last..],
                    0.0,
                    egui::TextFormat::simple(egui::FontId::monospace(13.0), egui::Color32::LIGHT_GRAY),
                );
                self.output = slice.to_string();
                self.regex_preview = Some(job);
                self.status = if count >= 10000 {
                    self.t("实时匹配: 10000+ 处（上限）", "Live matches: 10000+ (cap)").into()
                } else {
                    format!("{} {} {}", self.t("实时匹配:", "Live matches:"), count, self.t("处", ""))
                };
            }
            Err(e) => {
                self.output = self.extra.clone();
                self.status = format!("Regex Error: {e}");
            }
        }
    }

    /// 大文本正则：整段扫一遍，只记前 10000 个区间用于渲染
    fn run_regex_big(&mut self) {
        let text = match &self.big_extra {
            Some(v) => v.text.clone(),
            None => return,
        };
        let pat = self.input.trim().to_string();
        self.regex_ranges.clear();
        if pat.is_empty() {
            self.status = self.t("输入正则后实时匹配", "Type a pattern to match").into();
            return;
        }
        match regex::Regex::new(&pat) {
            Ok(re) => {
                let t0 = std::time::Instant::now();
                let mut total = 0usize;
                let mut ranges = Vec::new();
                for m in re.find_iter(&text) {
                    total += 1;
                    if ranges.len() < 10000 {
                        ranges.push((m.start(), m.end()));
                    }
                }
                let secs = t0.elapsed().as_secs_f64();
                self.regex_ranges = ranges;
                self.status = format!(
                    "{} {} {} · {:.2}s",
                    self.t("实时匹配:", "Live matches:"),
                    total,
                    self.t("处", ""),
                    secs
                );
            }
            Err(e) => self.status = format!("Regex Error: {e}"),
        }
    }

    fn import(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                if self.tab == Tab::Regex {
                    self.extra = text;
                } else {
                    self.input = text;
                }
                self.status = format!("{} {}", self.t("已导入", "Imported"), path.display());
            }
            Err(e) => self.status = format!("{}: {e}", self.t("导入失败", "Import failed")),
        }
    }

    fn export(&mut self, path: &Path) {
        let body = if self.tab == Tab::Regex && self.regex_preview.is_some() {
            self.extra.clone()
        } else {
            self.output.clone()
        };
        match std::fs::write(path, body) {
            Ok(_) => self.status = format!("{} {}", self.t("已导出", "Exported"), path.display()),
            Err(e) => self.status = format!("{}: {e}", self.t("导出失败", "Export failed")),
        }
    }

    fn picker_ui(&mut self, ctx: &egui::Context) {
        if !self.picker.open {
            return;
        }
        let mut open = true;
        let mut chosen: Option<PathBuf> = None;
        let title = if self.picker.save {
            self.t("导出到", "Export to")
        } else {
            self.t("导入文件", "Import file")
        };
        egui::Window::new(title)
            .open(&mut open)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(self.t("上级", "Up")).clicked() {
                        if let Some(p) = self.picker.dir.parent() {
                            self.picker.dir = p.to_path_buf();
                        }
                    }
                    ui.label(self.picker.dir.display().to_string());
                });
                ui.separator();
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    let mut entries: Vec<PathBuf> = std::fs::read_dir(&self.picker.dir)
                        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).collect())
                        .unwrap_or_default();
                    entries.sort();
                    for p in entries {
                        let name = p
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let is_dir = p.is_dir();
                        let label = if is_dir { format!("[DIR] {name}") } else { name };
                        if ui.selectable_label(false, label).clicked() {
                            if is_dir {
                                self.picker.dir = p;
                            } else {
                                chosen = Some(p);
                            }
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(self.t("文件名", "File name"));
                    ui.text_edit_singleline(&mut self.picker.name);
                    let btn = if self.picker.save {
                        self.t("保存", "Save")
                    } else {
                        self.t("打开", "Open")
                    };
                    if ui.button(btn).clicked() {
                        let name = self.picker.name.trim();
                        if !name.is_empty() {
                            chosen = Some(self.picker.dir.join(name));
                        }
                    }
                });
            });
        if !open {
            self.picker.open = false;
        }
        if let Some(p) = chosen {
            if self.picker.save {
                self.export(&p);
            } else {
                self.import(&p);
            }
            self.picker.open = false;
            self.picker.name.clear();
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button(self.t("文件", "File"), |ui| {
                if ui.button(self.t("退出", "Exit")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button(self.t("视图", "View"), |ui| {
                let mut top = self.on_top;
                if ui.checkbox(&mut top, self.t("总在最前", "Always on Top")).changed() {
                    self.on_top = top;
                    let level = if top {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    };
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                }
            });
            ui.menu_button(self.t("语言", "Language"), |ui| {
                if ui.selectable_label(self.lang == Lang::Zh, "中文").clicked() {
                    self.lang = Lang::Zh;
                }
                if ui.selectable_label(self.lang == Lang::En, "English").clicked() {
                    self.lang = Lang::En;
                }
            });
            ui.menu_button(self.t("工具", "Tools"), |ui| {
                if ui.button(self.t("获取当前时间戳", "Get Current Timestamp")).clicked() {
                    let now = chrono::Utc::now().timestamp();
                    self.tab = Tab::Time;
                    self.input = now.to_string();
                    self.extra.clear();
                    self.run();
                }
            });
            ui.menu_button(self.t("帮助", "Help"), |ui| {
                if ui.button(self.t("操作说明", "Instructions")).clicked() {
                    self.help_open = true;
                }
                if ui.button(self.t("关于", "About")).clicked() {
                    self.about_open = true;
                }
            });
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.about_open {
            let mut open = self.about_open;
            let text = self.t(
                "Mallette 1.0.0-rc2（Linux）\n\n离线开发者工具箱。\n\nRust + egui，单文件，无运行时依赖。\n\n© 2026 Colligatio.\n本程序是自由软件，依据 GNU 通用公共许可证第 3 版或更高版本发布。\n\n免责声明：\n本软件按“原样”提供，不提供任何明示或暗示的保证。",
                "Mallette 1.0.0-rc2 (Linux)\n\nOffline developer toolbox.\n\nRust + egui, single binary, no runtime dependencies.\n\n© 2026 Colligatio.\nThis program is free software, distributed under the GNU General Public License v3 or later.\n\nDisclaimer:\nThis software is provided 'as is', without any express or implied warranty.",
            );
            egui::Window::new(self.t("关于 Mallette", "About Mallette"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(text);
                });
            self.about_open = open;
        }

        if self.help_open {
            let mut open = self.help_open;
            let text = self.t(
                "【JSON 工作台】\n输入或导入 JSON，额外区填“压缩”则压缩，不填则格式化。\n\n【正则测试】\n输入区填正则，额外区填测试文本（可导入）。实时高亮并统计。\n\n【编码/哈希】\n输入或导入文本，额外区填 MD5/SHA256/Base64解码/URL解码，不填默认 Base64编码。\n\n【时间戳】\n输入时间戳或日期字符串，额外区填 UTC 或 Local（默认同时输出）。",
                "[JSON Workspace]\nInput or import JSON. Type 'compact' in extra to minify.\n\n[Regex Test]\nInput pattern in input, test text in extra. Realtime highlight.\n\n[Hash/Codec]\nInput text, extra: MD5/SHA256/b64d/urld. Default b64e.\n\n[Timestamp]\nInput ts or date string, extra: UTC or Local.",
            );
            egui::Window::new(self.t("操作说明", "Instructions"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(text);
                });
            self.help_open = open;
        }
    }

    fn ui(&mut self, ctx: &egui::Context) {
        self.poll_loader();

        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            self.menu_bar(ui, ctx);
            ui.separator();
            ui.horizontal(|ui| {
                ui.heading("Mallette");
                ui.separator();
                for t in [Tab::Json, Tab::Regex, Tab::Hash, Tab::Time] {
                    if ui.selectable_label(self.tab == t, self.tab_label(t)).clicked() {
                        self.switch_tab(t);
                    }
                }
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(self.t("导入", "Import")).clicked() {
                    self.picker.open = true;
                    self.picker.save = false;
                }
                if ui.button(self.t("执行", "Execute")).clicked() {
                    self.run();
                }
                if ui.button(self.t("导出", "Export")).clicked() {
                    self.picker.open = true;
                    self.picker.save = true;
                }
                if ui.button(self.t("清空", "Clear")).clicked() {
                    self.input.clear();
                    self.output.clear();
                    self.extra.clear();
                    self.regex_preview = None;
                    self.tree_open = false;
                    self.big = None;
                    self.big_input = None;
                    self.big_extra = None;
                    self.regex_ranges.clear();
                    self.states[self.tab as usize] = None;
                    self.status = self.t("已清空", "Cleared").into();
                }
                ui.separator();
                ui.label(&self.status);
                if let Some(loader) = &self.loader {
                    let frac = loader.permille.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0;
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .desired_width(220.0)
                            .show_percentage(),
                    );
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let in_label = if self.tab == Tab::Regex {
                self.t("输入区（正则）", "Input (pattern)")
            } else {
                self.t("输入区", "Input")
            };
            ui.columns(2, |cols| {
                cols[0].label(in_label);
                if let Some(view) = &self.big_input {
                    let total = view.line_count();
                    egui::ScrollArea::vertical()
                        .id_salt("bigin")
                        .auto_shrink([false, false])
                        .show_rows(&mut cols[0], 18.0, total, |ui, range| {
                            for i in range {
                                ui.label(
                                    egui::RichText::new(view.line(i)).monospace().size(13.0),
                                );
                            }
                        });
                } else {
                    egui::ScrollArea::both().id_salt("input").show(&mut cols[0], |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.input)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(20),
                        );
                    });
                }

                cols[1].label(self.t("输出区", "Output"));
                if let Some(view) = &self.big {
                    let total = view.line_count();
                    egui::ScrollArea::vertical()
                        .id_salt("bigout")
                        .auto_shrink([false, false])
                        .show_rows(&mut cols[1], 18.0, total, |ui, range| {
                            for i in range {
                                let line = view.line(i);
                                if self.tab == Tab::Json {
                                    ui.label(json_job(line));
                                } else {
                                    ui.label(
                                        egui::RichText::new(line).monospace().size(13.0),
                                    );
                                }
                            }
                        });
                } else {
                    egui::ScrollArea::both().id_salt("output").show(&mut cols[1], |ui| {
                        match (&self.regex_preview, self.tab) {
                            (Some(job), Tab::Regex) => {
                                ui.add(
                                    egui::Label::new(job.clone())
                                        .wrap_mode(egui::TextWrapMode::Extend),
                                );
                            }
                            _ => {
                                if self.tab == Tab::Json && !self.output.is_empty() {
                                    ui.add(
                                        egui::Label::new(json_text_job(&self.output))
                                            .wrap_mode(egui::TextWrapMode::Extend),
                                    );
                                } else {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&self.output).monospace().size(13.0),
                                        )
                                        .wrap_mode(egui::TextWrapMode::Extend),
                                    );
                                }
                            }
                        }
                    });
                }
            });

            ui.separator();
            let extra_label = match self.tab {
                Tab::Json => self.t(
                    "额外参数（填 compact 或 压缩 则压缩）",
                    "Extra (type 'compact' to minify)",
                ),
                Tab::Regex => self.t("额外参数（被测文本）", "Extra (test text)"),
                Tab::Hash => self.t(
                    "额外参数（md5 / sha256 / b64d / urld / url，留空为 Base64 编码）",
                    "Extra (md5 / sha256 / b64d / urld / url, empty = Base64 encode)",
                ),
                Tab::Time => self.t(
                    "额外参数（utc / local，留空两者都输出）",
                    "Extra (utc / local, empty = both)",
                ),
            };
            ui.label(extra_label);
            if self.tab == Tab::Regex && self.big_extra.is_some() {
                let view = self.big_extra.as_ref().unwrap();
                let total = view.line_count();
                let ranges = self.regex_ranges.clone();
                egui::ScrollArea::vertical()
                    .id_salt("bigregex")
                    .max_height(200.0)
                    .auto_shrink([false, false])
                    .show_rows(ui, 18.0, total, |ui, range| {
                        for i in range {
                            let base = view.lines[i];
                            let line = view.line(i);
                            ui.label(highlight_line(line, base, &ranges));
                        }
                    });
            } else {
                egui::ScrollArea::vertical().id_salt("extra").max_height(120.0).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.extra)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .desired_rows(5),
                    );
                });
            }

            if self.tab == Tab::Json && !self.output.is_empty() {
                if ui.button(self.t("树状视图", "Tree view")).clicked() {
                    self.tree_open = !self.tree_open;
                }
                if self.tree_open {
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        match parse_json(&self.output) {
                            Ok(node) => show_node(ui, "root", &node),
                            Err(e) => {
                                ui.colored_label(
                                    egui::Color32::RED,
                                    format!("{}: {e}", self.t("解析失败", "Parse failed")),
                                );
                            }
                        }
                    });
                }
            }
        });

        self.picker_ui(ctx);
        self.dialogs(ctx);

        if self.tab == Tab::Regex && self.big_extra.is_none() {
            self.run_regex();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.loader.is_some() {
            ctx.request_repaint();
        }
        self.ui(ctx);
    }
}

/// 内置中文字体，避免依赖系统字体（Droid Sans Fallback，Apache-2.0）。
fn install_cjk_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "cjk".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/DroidSansFallbackFull.ttf")).into(),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(family).or_default().push("cjk".to_owned());
    }
    ctx.set_fonts(fonts);
}

/// 大文本逐行高亮：只有可见行参与，区间用二分定位
fn highlight_line(line: &str, base: usize, ranges: &[(usize, usize)]) -> egui::text::LayoutJob {
    let mono = egui::FontId::monospace(13.0);
    let mut job = egui::text::LayoutJob::default();
    let end = base + line.len();
    let mut i = ranges.partition_point(|r| r.1 <= base);
    let mut cursor = 0usize;
    while i < ranges.len() && ranges[i].0 < end {
        let (s, e) = ranges[i];
        let ls = s.max(base) - base;
        let le = e.min(end) - base;
        if ls > cursor && ls <= line.len() {
            job.append(
                &line[cursor..ls],
                0.0,
                egui::TextFormat::simple(mono.clone(), egui::Color32::LIGHT_GRAY),
            );
        }
        if le > ls && le <= line.len() {
            job.append(
                &line[ls..le],
                0.0,
                egui::TextFormat::simple(mono.clone(), egui::Color32::RED),
            );
        }
        cursor = le;
        i += 1;
    }
    if cursor < line.len() {
        job.append(
            &line[cursor..],
            0.0,
            egui::TextFormat::simple(mono.clone(), egui::Color32::LIGHT_GRAY),
        );
    }
    job
}

/// JSON 单行着色：键橙、字符串绿、数字蓝、其余灰。
fn json_job(line: &str) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let mono = egui::FontId::monospace(13.0);
    let mut job = LayoutJob::default();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            let start = i;
            i += 1;
            let mut esc = false;
            while i < bytes.len() {
                let c = bytes[i];
                if esc {
                    esc = false;
                } else if c == b'\\' {
                    esc = true;
                } else if c == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let mut j = i;
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            let is_key = j < bytes.len() && bytes[j] == b':';
            let color = if is_key {
                egui::Color32::from_rgb(255, 140, 0)
            } else {
                egui::Color32::from_rgb(90, 200, 120)
            };
            job.append(&line[start..i], 0.0, TextFormat::simple(mono.clone(), color));
            continue;
        }
        if b.is_ascii_digit() || b == b'-' {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'.' | b'e' | b'E' | b'+' | b'-'))
            {
                i += 1;
            }
            job.append(
                &line[start..i],
                0.0,
                TextFormat::simple(mono.clone(), egui::Color32::from_rgb(120, 180, 255)),
            );
            continue;
        }
        if line[i..].starts_with("true") || line[i..].starts_with("null") {
            let n = if line[i..].starts_with("true") { 4 } else { 4 };
            job.append(
                &line[i..i + n],
                0.0,
                TextFormat::simple(mono.clone(), egui::Color32::from_rgb(200, 120, 220)),
            );
            i += n;
            continue;
        }
        if line[i..].starts_with("false") {
            job.append(
                &line[i..i + 5],
                0.0,
                TextFormat::simple(mono.clone(), egui::Color32::from_rgb(200, 120, 220)),
            );
            i += 5;
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or(' ');
        let n = ch.len_utf8();
        let color = if matches!(ch, '{' | '}' | '[' | ']' | ',' | ':') {
            egui::Color32::from_rgb(140, 140, 140)
        } else {
            egui::Color32::from_rgb(200, 200, 200)
        };
        job.append(&line[i..i + n], 0.0, TextFormat::simple(mono.clone(), color));
        i += n;
    }
    job
}

/// 整段 JSON 着色（小文件用；大文件走 show_rows 逐行）。
fn json_text_job(text: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let parts: Vec<&str> = text.split('\n').collect();
    for (i, line) in parts.iter().enumerate() {
        let lj = json_job(line);
        for section in &lj.sections {
            job.append(
                &lj.text[section.byte_range.clone()],
                0.0,
                section.format.clone(),
            );
        }
        if i + 1 < parts.len() {
            job.append(
                "\n",
                0.0,
                egui::TextFormat::simple(
                    egui::FontId::monospace(13.0),
                    egui::Color32::GRAY,
                ),
            );
        }
    }
    job
}

fn show_node(ui: &mut egui::Ui, name: &str, node: &JsonNode) {
    match node {
        JsonNode::Object(items) => {
            egui::CollapsingHeader::new(format!("{name} {{{}}}", items.len())).show(ui, |ui| {
                for (k, v) in items {
                    show_node(ui, k, v);
                }
            });
        }
        JsonNode::Array(items) => {
            egui::CollapsingHeader::new(format!("{name} [{}]", items.len())).show(ui, |ui| {
                for (i, v) in items.iter().enumerate() {
                    show_node(ui, &format!("[{i}]"), v);
                }
            });
        }
        JsonNode::String(s) => {
            ui.label(format!("{name}: \"{s}\""));
        }
        JsonNode::Number(n) => {
            ui.label(format!("{name}: {n}"));
        }
        JsonNode::Bool(b) => {
            ui.label(format!("{name}: {b}"));
        }
        JsonNode::Null => {
            ui.label(format!("{name}: null"));
        }
    }
}

/// 无 GPU 驱动（WSL、虚拟机、服务器）时直接软件渲染：
/// 没有 /dev/dri，或内核版本串里带 microsoft / WSL。
fn force_software_gl_if_needed() {
    if std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_some() {
        return;
    }
    let no_dri = !std::path::Path::new("/dev/dri").exists();
    let wsl = std::fs::read_to_string("/proc/version")
        .map(|v| {
            let v = v.to_lowercase();
            v.contains("microsoft") || v.contains("wsl")
        })
        .unwrap_or(false);
    if no_dri || wsl {
        std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
        std::env::set_var("GALLIUM_DRIVER", "llvmpipe");
    }
}

fn main() -> eframe::Result<()> {
    force_software_gl_if_needed();
    let args: Vec<String> = std::env::args().collect();
    let (initial, start_regex) = if args.get(1).map(|s| s.as_str()) == Some("--regex") {
        (args.get(2).cloned(), true)
    } else {
        (args.get(1).cloned(), false)
    };
    let icon = egui::IconData {
        rgba: include_bytes!("../assets/icon_rgba.bin").to_vec(),
        width: 256,
        height: 256,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 700.0])
            .with_title("Mallette - Offline DevTools")
            .with_icon(icon),
        ..Default::default()
    };
    let first = eframe::run_native(
        "Mallette",
        options.clone(),
        Box::new(move |cc| Ok(Box::new(App::new(cc, initial.clone(), start_regex)))),
    );
    if first.is_ok() {
        return first;
    }
    // 硬件 GL 起不来就退到软件渲染再试一次
    std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
    std::env::set_var("GALLIUM_DRIVER", "llvmpipe");
    eframe::run_native(
        "Mallette",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc, None, false)))),
    )
}
