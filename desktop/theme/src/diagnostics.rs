use chrono::Local;
use serde::Serialize;
use std::{
    cell::RefCell,
    collections::VecDeque,
    fmt,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;

/// Metadata from the exact HTTP attempt that failed, including its request ID.
#[derive(Debug)]
pub struct RequestFailure {
    pub id: Uuid,
    pub code: String,
    pub service: String,
    pub status: Option<u16>,
    pub network: Option<String>,
    pub message: String,
}
impl fmt::Display for RequestFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for RequestFailure {}
pub fn new_id() -> Uuid {
    Uuid::new_v4()
}

#[derive(Clone, Serialize)]
pub struct Record {
    pub trace_id: String,
    pub time: String,
    pub system: &'static str,
    pub operation: String,
    pub code: String,
    pub service: Option<String>,
    pub status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
}

enum Notice {
    Failure(Failure),
    Hint(String),
}

struct Failure {
    record: Record,
    message: String,
    location: String,
}
thread_local! {
    static PENDING: RefCell<VecDeque<Notice>> = const { RefCell::new(VecDeque::new()) };
}

fn log_directory() -> PathBuf {
    if let Some(path) = std::env::var_os("GPT_IMAGES_DIAGNOSTIC_DIR").filter(|p| !p.is_empty()) {
        return PathBuf::from(path);
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_STATE_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir)
        .join("gpt-images")
        .join("logs")
}

pub fn open_logs(system: &'static str) {
    let directory = log_directory();
    let open = || -> std::io::Result<()> {
        fs::create_dir_all(&directory)?;
        let command = if cfg!(windows) {
            "explorer.exe"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(command)
            .arg(&directory)
            .spawn()?;
        Ok(())
    };
    if let Err(error) = open() {
        report(system, "LOG_DIRECTORY", "打开错误日志", &error.into());
    }
}

fn append(path: &Path, record: &Record) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().expect("log directory"))?;
    let mut bytes = serde_json::to_vec(record)?;
    bytes.push(b'\n');
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(&bytes)
}

/// Call once at the point where the UI handles the failed operation.
pub fn report(system: &'static str, code: &str, operation: &str, error: &anyhow::Error) -> String {
    report_with_record(system, code, operation, error).0
}

pub fn report_with_record(
    system: &'static str,
    code: &str,
    operation: &str,
    error: &anyhow::Error,
) -> (String, Record) {
    let remote = error.downcast_ref::<RequestFailure>();
    let time = Local::now();
    let record = Record {
        trace_id: remote.map_or_else(new_id, |e| e.id).to_string(),
        time: time.to_rfc3339(),
        system,
        operation: operation.to_owned(),
        code: remote.map_or(code, |e| &e.code).to_owned(),
        service: remote.map(|e| e.service.clone()),
        status: remote.and_then(|e| e.status),
        network: remote.and_then(|e| e.network.clone()),
    };
    // Persist structured fields only. Free-form server messages can quote submitted values.
    let file = log_directory().join(format!("{}-{}.jsonl", system, time.format("%Y-%m-%d")));
    let location = match append(&file, &record) {
        Ok(()) => file.display().to_string(),
        Err(e) => format!("写入日志失败（{e}）"),
    };
    let message = format!("{error:#}");
    PENDING.with_borrow_mut(|q| {
        q.push_back(Notice::Failure(Failure {
            record: record.clone(),
            message: message.clone(),
            location,
        }))
    });
    (message, record)
}

pub fn hint(message: String) {
    PENDING.with_borrow_mut(|q| {
        if !q
            .iter()
            .any(|n| matches!(n, Notice::Hint(text) if text == &message))
        {
            q.push_back(Notice::Hint(message));
        }
    });
}

pub fn show(ctx: &egui::Context) {
    PENDING.with_borrow_mut(|q| {
        let Some(notice) = q.front() else { return };
        let is_hint = matches!(notice, Notice::Hint(_));
        let mut close = false;
        let id = egui::Id::new(if is_hint {
            "form-validation"
        } else {
            "diagnostic-error"
        });
        egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(false))
            .show(ctx, |ui| {
                ui.set_width(445_f32.min(ctx.available_rect().width() - 44.).max(200.));
                egui::Frame::new()
                    .fill(crate::PALE)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(22., 22.), egui::Sense::hover());
                            ui.painter().circle_filled(
                                rect.center(),
                                10.,
                                if is_hint {
                                    egui::Color32::from_rgb(24, 147, 164)
                                } else {
                                    egui::Color32::from_rgb(202, 52, 61)
                                },
                            );
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                if is_hint { "i" } else { "×" },
                                egui::FontId::proportional(19.),
                                egui::Color32::WHITE,
                            );
                            if is_hint {
                                ui.add_sized(
                                    [ui.available_width() - 22., 24.],
                                    egui::Label::new(egui::RichText::new("提示").heading())
                                        .halign(egui::Align::Center),
                                );
                            } else {
                                ui.heading("错误");
                            }
                        });
                    });
                ui.separator();
                ui.add_space(6.);
                if let Notice::Hint(message) = notice {
                    ui.vertical_centered(|ui| {
                        egui::ScrollArea::vertical()
                            .max_height(ctx.available_rect().height() * 0.5)
                            .show(ui, |ui| {
                                ui.add_space(10.);
                                ui.add(egui::Label::new(message).wrap());
                                ui.add_space(18.);
                            });
                        close = crate::primary(ui, "确定").clicked()
                            || ui.input_mut(|i| {
                                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                            });
                    });
                    return;
                }
                let Notice::Failure(notice) = notice else {
                    return;
                };
                let r = &notice.record;
                ui.strong(&r.operation);
                let service = r.service.as_deref().unwrap_or("本机");
                let status = r.status.map_or_else(|| "—".into(), |s| s.to_string());
                let rows = [
                    ("提示代码", r.code.as_str()),
                    ("提示信息", notice.message.as_str()),
                    ("全局流水号", r.trace_id.as_str()),
                    ("服务", service),
                    ("HTTP 状态", status.as_str()),
                    ("系统名称", r.system),
                    ("发生时间", r.time.as_str()),
                    ("日志位置", notice.location.as_str()),
                ];
                egui::ScrollArea::vertical()
                    .max_height(ctx.available_rect().height() * 0.58)
                    .show(ui, |ui| {
                        egui::Grid::new("failure-fields")
                            .num_columns(2)
                            .spacing([12., 7.])
                            .show(ui, |ui| {
                                for (label, value) in rows {
                                    ui.weak(label);
                                    ui.add(egui::Label::new(value).wrap().selectable(true));
                                    ui.end_row();
                                }
                            });
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    let ok = crate::primary(ui, "确定");
                    if ok.clicked()
                        || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                    {
                        close = true;
                    }
                    if ui.button("复制流水号").clicked() {
                        ctx.copy_text(r.trace_id.clone());
                    }
                    if ui.button("复制排查信息").clicked() {
                        ctx.copy_text(
                            rows.iter()
                                .map(|(l, v)| format!("{l}　{v}"))
                                .collect::<Vec<_>>()
                                .join("\n"),
                        );
                    }
                    if q.len() > 1 {
                        ui.weak(format!("还有 {} 条", q.len() - 1));
                    }
                });
            });
        if close {
            q.pop_front();
            ctx.request_repaint();
        }
    });
}
