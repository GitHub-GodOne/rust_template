use super::*;
use desktop_schema::{Action, Field, FieldType, Operation};
use eframe::egui_wgpu::{Renderer, ScreenDescriptor};
mod lookup;

fn fixture(output: &std::path::Path) -> Result<Studio> {
    let mut app = Studio::disconnected(output.join("fixture.json"))?;
    app.probe = crate::probe::Probe::new("http://localhost:5155".into(), String::new());
    let db = {
        let _entered = app.runtime.enter();
        sqlx::postgres::PgPoolOptions::new().connect_lazy("postgres://localhost/unused")?
    };
    app.db = Some(db);
    let ids = Grants::from([1]);
    app.snapshot = Some(Snapshot {
        versions: Default::default(),
        roles: vec![store::Role {
            id: 7,
            name: "客户经理".into(),
            code: "account_manager".into(),
            tenant: None,
        }],
        permissions: ["查看客户", "新增客户", "修改客户", "删除客户"]
            .into_iter()
            .zip(["list", "create", "update", "delete"])
            .enumerate()
            .map(|(i, (name, code))| store::Permission {
                group: "客户档案".into(),
                id: i as i32 + 1,
                name: name.into(),
                code: format!("customer:{code}"),
            })
            .collect(),
        grants: [(7, ids.clone())].into_iter().collect(),
    });
    app.role = Some(7);
    app.grants = ids;
    let path = "admin/customers";
    let mut page = Page {
        key: "customers".into(),
        title: "客户档案".into(),
        endpoint: path.into(),
        permission: "customer:list".into(),
        ..Page::blank()
    };
    page.fields[0].label = "客户名称".into();
    page.fields[0].query = "keyword".into();
    page.fields.push(Field {
        key: "active".into(),
        label: "启用".into(),
        column: true,
        kind: FieldType::Boolean,
        ..Default::default()
    });
    page.actions = [
        Operation::Create,
        Operation::Detail,
        Operation::Update,
        Operation::Delete,
    ]
    .into_iter()
    .map(|op| Action::new(op, path))
    .collect();
    app.doc.pages.insert(0, page);
    app.baseline = app.doc.clone();
    app.status = "数据库已连接".into();
    Ok(app)
}

/// Capture the real egui panels into a texture without opening a window or connecting to PostgreSQL.
#[test]
#[ignore = "renders review PNGs using an offscreen graphics device"]
fn designer_and_permissions_render() -> Result<()> {
    let output = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/ui-check");
    std::fs::create_dir_all(&output)?;
    let mut app = fixture(&output)?;
    let gpu = wgpu::Instance::default();
    let adapter = app
        .runtime
        .block_on(gpu.request_adapter(&Default::default()))?;
    let (device, queue) = app
        .runtime
        .block_on(adapter.request_device(&Default::default()))?;
    let ctx = egui::Context::default();
    crate::style::install(&ctx);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = Renderer::new(&device, format, None, 1, false);
    for (filename, width) in [
        ("studio-home.png", 1152),
        ("designer.png", 1152),
        ("page-directory.png", 1152),
        ("layout-preview.png", 1152),
        ("field-list.png", 1152),
        ("query-columns.png", 1152),
        ("role-permissions.png", 1152),
        ("error-dialog.png", 1152),
        ("compact-designer.png", 840),
        ("permission-picker.png", 960),
    ] {
        app.directory = None;
        match filename {
            "designer.png" => app.open_tab(Mode::Pages),
            "page-directory.png" => app.directory = Some(navigation::Directory::new(0)),
            "layout-preview.png" => {
                app.pane = Pane::Preview;
                app.doc.pages[0].fields[1].query = "enabled".into();
                for (key, label) in [("city", "城市"), ("department", "所属部门")] {
                    app.doc.pages[0].fields.push(Field {
                        key: key.into(),
                        label: label.into(),
                        query: key.into(),
                        edit: true,
                        ..Field::default()
                    });
                }
            }
            "field-list.png" => {
                app.pane = Pane::Fields;
                app.doc.pages[0].fields[3].query.clear();
            }
            "query-columns.png" => {
                app.doc.pages[0].fields.truncate(2);
                let page = &app.doc.pages[0];
                app.pane = Pane::Fields;
                app.probe.select_page(0, page);
                app.probe.received(crate::probe::Sample::from_response(&serde_json::json!({
                    "items":[{"name":"样本","department":{"name":"销售部"},"active":true}],"total":1
                }))?,page);
            }
            "role-permissions.png" => app.open_tab(Mode::Permissions),
            "error-dialog.png" => {
                let mut invalid = app.doc.clone();
                invalid.pages[0].transaction_code = "410201".into();
                desktop_theme::diagnostics::report(
                    "桌面管理端",
                    "CONFIG_VALIDATION",
                    "校验发布配置",
                    &invalid.validate().unwrap_err(),
                );
            }
            "compact-designer.png" => {
                app.mode = Mode::Pages;
                app.pane = Pane::Menu;
            }
            "permission-picker.png" => {
                app.picker = Some(crate::reference::Picker::new(
                    crate::reference::Kind::Permission,
                    0,
                    String::new(),
                    &app.snapshot.as_ref().unwrap().permissions,
                ));
            }
            _ => {}
        }
        let height = 700;
        let mut frame = egui::FullOutput::default();
        for _ in 0..4 {
            frame.append(ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width as f32, height as f32),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    app.render(ctx);
                    if filename == "error-dialog.png" {
                        desktop_theme::diagnostics::show(ctx);
                    }
                },
            ));
        }
        let screen = ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point: frame.pixels_per_point,
        };
        for (id, delta) in &frame.textures_delta.set {
            renderer.update_texture(&device, &queue, *id, delta);
        }
        let shapes = ctx.tessellate(frame.shapes, frame.pixels_per_point);
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            format,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        let commands = renderer.update_buffers(&device, &queue, &mut encoder, &shapes, &screen);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            renderer.render(&mut pass.forget_lifetime(), &shapes, &screen);
        }
        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            size,
        );
        queue.submit(commands.into_iter().chain([encoder.finish()]));
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        device.poll(wgpu::PollType::Wait)?;
        rx.recv()??;
        let data = slice.get_mapped_range();
        let pixels: Vec<_> = data
            .chunks_exact(stride as usize)
            .flat_map(|row| row[..(width * 4) as usize].iter().copied())
            .collect();
        image::save_buffer(
            output.join(filename),
            &pixels,
            width,
            height,
            image::ColorType::Rgba8,
        )?;
        for id in frame.textures_delta.free {
            renderer.free_texture(&id);
        }
    }
    Ok(())
}
