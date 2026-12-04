use super::*;
use std::ops::Range;

impl Tab {
    pub(super) fn total(&self) -> usize {
        if self.complete {
            self.indices.len()
        } else {
            self.data.total
        }
    }
    pub(super) fn offset(&self) -> usize {
        (self.page - 1) * PAGE_SIZE
    }
    pub(super) fn visible_range(&self) -> Range<usize> {
        let len = self.indices.len();
        if self.complete {
            let start = self.offset().min(len);
            start..(start + PAGE_SIZE).min(len)
        } else {
            0..len
        }
    }
    fn select_first(&mut self) {
        self.selected = self.indices[self.visible_range()].first().copied();
    }
    pub(super) fn jump_to_input(&mut self, worker: &Worker) -> anyhow::Result<()> {
        let pages = self.total().div_ceil(PAGE_SIZE).max(1);
        let page = self
            .jump_input
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=pages).contains(n))
            .ok_or_else(|| anyhow::anyhow!("请输入 1 到 {pages} 之间的页码"))?;
        self.jump_input.clear();
        self.go_to(page, worker);
        Ok(())
    }

    pub(super) fn go_to(&mut self, page: usize, worker: &Worker) {
        if page == self.page || page == 0 || page > self.total().div_ceil(PAGE_SIZE).max(1) {
            return;
        }
        self.page = page;
        self.jump_input.clear();
        if self.complete {
            self.select_first();
        } else {
            self.reload(worker);
        }
    }
    fn project(&mut self) {
        self.indices = Arc::new(self.query.indices(&self.data.rows));
        self.page = self.page.clamp(1, self.total().div_ceil(PAGE_SIZE).max(1));
        self.select_first();
    }
    pub(super) fn applied_parameters_valid(&self) -> anyhow::Result<()> {
        super::super::configured::Controls::check_parameters(
            &self.resource,
            &self.configured.parameters,
        )
    }

    fn request_page(&mut self, page: usize, worker: &Worker) {
        let resource = self.resource.clone();
        let location = self.location.clone();
        let params = self.configured.parameters.clone();
        self.loading = Some(
            worker.request(move |s| records::load_entry(s, &resource, page, &location, &params)),
        );
    }
    pub(super) fn reload(&mut self, worker: &Worker) {
        self.complete = false;
        self.data = Default::default();
        self.indices = Default::default();
        self.error = None;
        self.selected = None;
        if self.applied_parameters_valid().is_err() {
            self.loading = None;
            self.scan = None;
            return;
        }
        let scan = self.resource.shape() == Shape::Page
            && (self.query.active() || self.query.sort.is_some() || self.export_path.is_some());
        self.scan = scan.then(records::PageScan::default);
        self.request_page(if scan { 1 } else { self.page }, worker);
    }
    fn scan_all(&mut self, worker: &Worker) {
        if self.scan.is_some() || !desktop_theme::form::accepts(self.applied_parameters_valid()) {
            return;
        }
        self.error = None;
        let mut scan = records::PageScan::default();
        if self.page == 1
            && self.loading.is_none()
            && self.data.total > 0
            && let Ok(first) = Arc::try_unwrap(std::mem::take(&mut self.data))
        {
            scan.data = first;
            scan.pages = 1;
        }
        let next = scan.pages + 1;
        self.scan = Some(scan);
        self.indices = Default::default();
        self.selected = None;
        self.request_page(next, worker);
    }
    pub(super) fn reset_location(&mut self, worker: &Worker) {
        self.query.clear();
        self.table = Default::default();
        self.page = 1;
        self.details = false;
        self.reload(worker);
    }
    pub(super) fn apply_query(&mut self, worker: &Worker) {
        self.details = false;
        if self.complete {
            self.page = 1;
            self.project();
        } else if self.resource.shape() == Shape::Page
            && (self.query.active() || self.query.sort.is_some())
        {
            self.scan_all(worker);
            self.page = 1;
        } else {
            self.page = 1;
            self.reload(worker);
        }
    }
    pub(super) fn poll_results(&mut self, worker: &Worker) {
        if let Some(result) = Task::poll(&mut self.exporting) {
            match result {
                Ok(note) => self.notice = Some(note),
                Err(e) => {
                    self.export_error = Some(crate::failure(
                        "EXPORT",
                        &format!("{} · 导出", self.resource.menu_label()),
                        &e,
                    ))
                }
            }
        }
        let Some(result) = Task::poll(&mut self.loading) else {
            return;
        };
        let ready = result.and_then(|part| {
            if let Some(scan) = &mut self.scan {
                if !scan.append(part)? {
                    let next = scan.pages + 1;
                    self.request_page(next, worker);
                    return Ok(None);
                }
                return Ok(self.scan.take().map(|scan| (scan.data, true)));
            }
            let complete = self.resource.shape() != Shape::Page
                || (self.page == 1 && part.total == part.rows.len());
            Ok(Some((part, complete)))
        });
        match ready {
            Ok(Some((data, complete))) => {
                if !complete && self.page > data.total.div_ceil(PAGE_SIZE).max(1) {
                    self.page = data.total.div_ceil(PAGE_SIZE).max(1);
                    self.reload(worker);
                    return;
                }
                self.data = Arc::new(data);
                self.complete = complete;
                self.project();
                if self.export_path.is_some() {
                    self.save_export(worker);
                }
            }
            Ok(None) => {}
            Err(e) => {
                self.scan = None;
                if self.export_path.take().is_some() {
                    self.export_error = Some("未取得全部查询结果，导出已取消".into());
                }
                self.error = Some(crate::failure(
                    "QUERY",
                    &format!("{} · 查询", self.resource.menu_label()),
                    &e,
                ));
            }
        }
    }
    pub(super) fn export_to(&mut self, mut path: PathBuf, worker: &Worker) {
        if !desktop_theme::form::accepts(self.applied_parameters_valid()) {
            return;
        }
        if path.extension().is_none() {
            path.set_extension("xlsx");
        }
        self.export_error = None;
        self.notice = None;
        self.export_path = Some(path);
        if self.complete {
            self.save_export(worker);
        } else {
            self.scan_all(worker);
        }
    }
    fn save_export(&mut self, worker: &Worker) {
        let Some(path) = self.export_path.take() else {
            return;
        };
        let data = Arc::clone(&self.data);
        let indices = Arc::clone(&self.indices);
        let in_directory = !self.location.root.is_empty();
        let resource = self.resource.clone();
        self.exporting = Some(worker.request(move |server| {
            let user: Identity = server.get("auth/current", &[])?;
            anyhow::ensure!(
                resource.allowed(&user) && user.permits(resource.export_permission()),
                "当前账户没有导出权限"
            );
            super::super::spreadsheet::write(
                &path,
                &resource.columns(in_directory),
                &data,
                &indices,
            )?;
            Ok(format!(
                "已导出 {} 条记录 · {}",
                indices.len(),
                path.display()
            ))
        }));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::Server, catalog::Resource, test_server::Fixture};
    use std::{
        io::Read,
        time::{Duration, Instant},
    };
    static RESOURCE: Resource = Resource {
        key: "table-fixture",
        title: "查询测试",
        group: "工作台",
        permission: "",
        endpoint: "admin/table-fixture",
        shape: Shape::Page,
        fields: &[("code", "编码"), ("amount", "数量"), ("status", "状态")],
    };

    fn wait(tab: &mut Tab, worker: &Worker) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while tab.loading.is_some() || tab.writing() {
            assert!(Instant::now() < deadline);
            tab.poll(worker);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(tab.error.is_none(), "{:?}", tab.error);
        assert!(tab.export_error.is_none(), "{:?}", tab.export_error);
    }
    #[test]
    fn opening_or_resetting_a_required_query_never_starts_an_unfiltered_request() {
        let worker = Worker::new(egui::Context::default()).unwrap();
        let mut page = desktop_schema::Page::blank();
        page.fields[0].query = "keyword".into();
        page.fields[0].query_required = true;
        let mut tab = Tab::from_entry(Entry::from_page(page), &worker);
        assert!(tab.loading.is_none());
        tab.reset_location(&worker);
        tab.apply_query(&worker);
        tab.export_to("unfiltered.xlsx".into(), &worker);
        assert!(tab.loading.is_none() && tab.scan.is_none() && !tab.writing());
    }
    #[test]
    fn paged_view_and_xlsx_share_filtered_sorted_rows() {
        let fixture = Fixture::start();
        let worker = Worker::new(egui::Context::default()).unwrap();
        let address = fixture.address.clone();
        let _login = worker.submit(move |slot| {
            let mut server = Server::connect(&address)?;
            server.login("test@example.test".into(), "fixture".into(), None)?;
            *slot = Some(server);
            Ok(())
        });
        let mut tab = Tab::new(&RESOURCE, &worker);
        wait(&mut tab, &worker);
        assert_eq!(tab.data.rows.len(), 40);
        tab.jump_input = " 3 ".into();
        tab.jump_to_input(&worker).unwrap();
        wait(&mut tab, &worker);
        assert_eq!(tab.selection().unwrap().1.values[1], "81");
        for invalid in ["", "0", "4", "-1", "二"] {
            tab.jump_input = invalid.into();
            assert!(tab.jump_to_input(&worker).is_err());
            assert_eq!(tab.page, 3);
            assert!(tab.loading.is_none());
        }
        tab.jump_input = "2".into();
        tab.jump_to_input(&worker).unwrap();
        wait(&mut tab, &worker);
        assert_eq!(tab.selection().unwrap().1.values[1], "41");
        let out = tempfile::tempdir().unwrap();
        let all = out.path().join("all.xlsx");
        tab.export_to(all.clone(), &worker);
        wait(&mut tab, &worker);
        assert_eq!(sheet(&all).matches("<row ").count(), 96);
        assert_eq!(tab.page, 2);

        *tab.query.draft_column(2) = "完成".into();
        tab.query.apply();
        tab.query.sort = Some((1, false));
        tab.apply_query(&worker);
        assert_eq!(tab.total(), 47);
        assert_eq!(tab.selection().unwrap().1.values[1], "94");
        tab.jump_input = "2".into();
        tab.jump_to_input(&worker).unwrap();
        assert!(tab.loading.is_none());
        assert_eq!(tab.visible_range().len(), 7);
        let filtered = out.path().join("filtered.xlsx");
        tab.export_to(filtered.clone(), &worker);
        wait(&mut tab, &worker);
        let xml = sheet(&filtered);
        assert_eq!(xml.matches("<row ").count(), 48);
        assert!(xml.contains(r#"<c r="B2"><v>94</v></c>"#));
        assert!(xml.contains(r#"<c r="B48"><v>2</v></c>"#));
        assert!(!xml.contains("<f>"));
        assert_eq!(
            fixture
                .requests
                .lock()
                .unwrap()
                .iter()
                .filter(|(_, p, _)| p.contains("/table-fixture?"))
                .count(),
            6
        );
    }
    fn sheet(path: &std::path::Path) -> String {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut xml = String::new();
        archive
            .by_name("xl/worksheets/sheet1.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        xml
    }
}
