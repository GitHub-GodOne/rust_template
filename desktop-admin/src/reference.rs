use crate::{probe::DocsRequest, store::Permission, style};
use anyhow::{Context, Result};
use desktop_schema::{Page, builtin::RESOURCES, validate_path};
use eframe::egui::{self, Key, Modifiers, Ui};
use serde_json::Value;
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Permission,
    Endpoint,
}

impl Kind {
    pub fn input_id(self) -> egui::Id {
        egui::Id::new(("page-reference-field", self))
    }
    fn label(self) -> &'static str {
        match self {
            Self::Permission => "查看权限码",
            Self::Endpoint => "查询接口",
        }
    }
    pub fn value(self, page: &mut Page) -> &mut String {
        match self {
            Self::Permission => &mut page.permission,
            Self::Endpoint => &mut page.endpoint,
        }
    }
    pub fn field(self, ui: &mut Ui, value: &mut String) -> bool {
        style::caption(ui, self.label());

        let id = self.input_id();
        let focused = ui.memory(|m| m.has_focus(id));
        let enter = ui.is_enabled()
            && focused
            && !ime_active(ui, id)
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let clicked = ui
            .horizontal(|ui| {
                let button_width = 56.;
                let width =
                    (ui.available_width() - ui.spacing().item_spacing.x - button_width - 18.)
                        .max(24.);
                let edit = desktop_theme::form::text(
                    ui,
                    style::edit(value)
                        .id(id)
                        .desired_width(width)
                        .min_size(egui::vec2(0., 30.)),
                    self == Self::Endpoint,
                );
                let button = ui
                    .add_sized([button_width, 30.], egui::Button::new("查找"))
                    .on_hover_text("双击输入框或按回车查找");
                button.clicked() || field_double_click(&edit)
            })
            .inner;
        enter || clicked
    }
}

// egui counts consecutive clicks across widgets. Both clicks must land on this input.
pub(crate) fn field_double_click(edit: &egui::Response) -> bool {
    if !edit.clicked() {
        return false;
    }
    let Some(pos) = edit.interact_pointer_pos() else {
        return false;
    };
    let id = edit.id.with("last-pointer-click");
    let now = edit.ctx.input(|i| i.time);
    let (delay, distance) = edit.ctx.options(|o| {
        (
            o.input_options.max_double_click_delay,
            o.input_options.max_click_dist,
        )
    });
    edit.ctx.data_mut(|d| {
        let previous = d.get_temp::<(f64, egui::Pos2)>(id);
        if previous.is_some_and(|(time, p)| now - time <= delay && p.distance(pos) <= distance) {
            d.remove::<(f64, egui::Pos2)>(id);
            true
        } else {
            d.insert_temp(id, (now, pos));
            false
        }
    })
}

// Committing a Chinese input-method candidate may deliver Enter in the same frame.
pub(crate) fn ime_active(ui: &Ui, id: egui::Id) -> bool {
    let key = id.with("preedit");
    let mut composing = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let mut active = composing;
    ui.input(|input| {
        for event in &input.events {
            match event {
                egui::Event::Ime(egui::ImeEvent::Preedit(text)) => {
                    composing = !text.is_empty();
                    active = true;
                }
                egui::Event::Ime(egui::ImeEvent::Commit(_) | egui::ImeEvent::Disabled) => {
                    composing = false;
                    active = true;
                }
                _ => {}
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(key, composing));
    active
}

pub struct Choice {
    pub value: String,
    pub name: String,
    group: String,
}
impl Choice {
    fn matches(&self, term: &str) -> bool {
        term.split_whitespace().all(|word| {
            [&self.value, &self.name, &self.group]
                .iter()
                .any(|s| s.to_lowercase().contains(word))
        })
    }
}
fn endpoints(spec: &Value) -> Result<Vec<Choice>> {
    let paths = spec["paths"].as_object().context("接口文档缺少 paths")?;
    let api_relative = spec["servers"].as_array().is_some_and(|servers| {
        servers.iter().any(|s| {
            s["url"]
                .as_str()
                .is_some_and(|v| v.trim_end_matches('/').ends_with("/api"))
        })
    });
    let mut choices = Vec::new();
    for (path, route) in paths {
        let Some(get) = route.get("get").filter(|v| v.is_object()) else {
            continue;
        };
        let Some(relative) = path
            .strip_prefix("/api/")
            .or_else(|| api_relative.then(|| path.trim_start_matches('/')))
        else {
            continue;
        };
        if validate_path(relative, false).is_err() {
            continue;
        }
        let builtin = RESOURCES.iter().find(|r| r.endpoint == relative);
        let summary = get["summary"].as_str().filter(|s| !s.trim().is_empty());
        let name = summary
            .or_else(|| builtin.map(|r| r.title))
            .or_else(|| get["operationId"].as_str())
            .unwrap_or("GET");
        let group = get["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" · ");
        choices.push(Choice {
            value: relative.into(),
            name: name.into(),
            group,
        });
    }
    choices.sort_by(|a, b| a.value.cmp(&b.value));
    choices.dedup_by(|a, b| a.value == b.value);
    Ok(choices)
}

pub enum Action {
    Close,
    Reload,
    Pick(String),
}
pub struct Picker {
    pub kind: Kind,
    pub page: usize,
    search: String,
    options: Vec<Choice>,
    index: usize,
    focus: bool,
    pending: Option<Receiver<Result<Vec<Choice>>>>,
    error: Option<String>,
}
impl Picker {
    pub fn new(kind: Kind, page: usize, search: String, permissions: &[Permission]) -> Self {
        let options = if kind == Kind::Permission {
            permissions
                .iter()
                .map(|p| Choice {
                    value: p.code.clone(),
                    name: p.name.clone(),
                    group: p.group.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            kind,
            page,
            search,
            options,
            index: 0,
            focus: true,
            pending: None,
            error: None,
        }
    }
    pub fn load(
        &mut self,
        runtime: &tokio::runtime::Runtime,
        request: Result<DocsRequest>,
        ctx: egui::Context,
    ) {
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.error = None;
        runtime.spawn_blocking(move || {
            let _ = tx.send(request.and_then(|req| endpoints(&req.fetch()?)));
            ctx.request_repaint();
        });
    }
    pub fn poll(&mut self) -> Result<()> {
        let Some(rx) = &self.pending else {
            return Ok(());
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("接口目录读取任务已结束")),
        };
        self.pending = None;
        match result {
            Ok(options) => {
                self.options = options;
                self.index = 0;
                Ok(())
            }
            Err(e) => {
                self.error = Some(e.to_string());
                Err(e)
            }
        }
    }
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Action> {
        let mut action = None;
        let id = egui::Id::new("reference-picker");
        let modal = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(false))
            .frame(style::modal_frame(ctx))
            .show(ctx, |ui| {
                let width = if self.kind == Kind::Permission {
                    480.
                } else {
                    600.
                };
                ui.set_width((ctx.screen_rect().width() - 72.).clamp(260., width));
                style::section(ui, &format!("选择{}", self.kind.label()));
                let input_id = ui.make_persistent_id("filter");
                let keyboard = !self.focus
                    && ui.memory(|m| m.top_modal_layer() == Some(ui.layer_id()))
                    && !ime_active(ui, input_id);
                let key = |k| keyboard && ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
                let (up, down, accept) = (key(Key::ArrowUp), key(Key::ArrowDown), key(Key::Enter));
                let mut edit = style::edit(&mut self.search)
                    .id(input_id)
                    .desired_width(f32::INFINITY)
                    .hint_text(match self.kind {
                        Kind::Permission => "搜索权限码、名称或分组",
                        Kind::Endpoint => "搜索 GET 路径、名称或分组",
                    })
                    .show(ui);
                let response = edit.response;
                if self.focus {
                    response.request_focus();
                    edit.state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::select_all(&edit.galley)));
                    edit.state.store(ctx, input_id);
                    self.focus = false;
                }
                if response.changed() {
                    self.index = 0;
                }
                let term = self.search.trim().to_lowercase();
                let filtered: Vec<_> = self
                    .options
                    .iter()
                    .filter(|opt| opt.matches(&term))
                    .collect();
                if up {
                    self.index = self.index.saturating_sub(1);
                }
                if down {
                    self.index = (self.index + 1).min(filtered.len().saturating_sub(1));
                }
                if accept && let Some(opt) = filtered.get(self.index) {
                    action = Some(Action::Pick(opt.value.clone()));
                }
                if self.pending.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("正在读取接口目录…");
                    });
                } else if let Some(err) = &self.error {
                    ui.label(err);
                    if ui.button("重新读取").clicked() {
                        action = Some(Action::Reload);
                    }
                } else if filtered.is_empty() {
                    ui.label("没有匹配的结果");
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(320.)
                        .show(ui, |ui| {
                            for (idx, row) in filtered.iter().enumerate() {
                                let r = style::choice(
                                    ui,
                                    &row.name,
                                    &row.value,
                                    idx == self.index,
                                    self.kind == Kind::Permission,
                                )
                                .on_hover_ui(|ui| {
                                    ui.label(&row.name);
                                    ui.monospace(&row.value);
                                    if !row.group.is_empty() {
                                        ui.weak(&row.group);
                                    }
                                });
                                if idx == self.index && (up || down || response.changed()) {
                                    r.scroll_to_me(None);
                                }
                                if r.clicked() {
                                    action = Some(Action::Pick(row.value.clone()));
                                }
                            }
                        });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.weak(format!("{} 项", filtered.len()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(selected) = filtered.get(self.index)
                            && style::primary(ui, "选用")
                                .on_hover_text("回车选用，方向键切换")
                                .clicked()
                        {
                            action = Some(Action::Pick(selected.value.clone()));
                        }
                        if ui.button("取消").clicked() {
                            action = Some(Action::Close);
                        }
                    });
                });
            });
        if modal.should_close() && action.is_none() {
            return Some(Action::Close);
        }
        action
    }
}
