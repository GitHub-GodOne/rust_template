use crate::api::Identity;
use desktop_schema::Page;
pub use desktop_schema::builtin::{GROUPS, RESOURCES, Resource, Shape};
use std::{ops::Deref, sync::Arc};

#[derive(Clone)]
pub struct Entry {
    page: Arc<Page>,
    pub native: Option<&'static Resource>,
}
impl Deref for Entry {
    type Target = Page;
    fn deref(&self) -> &Page {
        &self.page
    }
}
impl Entry {
    pub fn from_page(page: Page) -> Self {
        let native = if page.native {
            RESOURCES.iter().find(|r| r.key == page.key)
        } else {
            None
        };
        Self {
            page: Arc::new(page),
            native,
        }
    }
    #[cfg(test)]
    pub fn builtin(r: &'static Resource) -> Self {
        Self {
            page: Arc::new(Page::builtin(r)),
            native: Some(r),
        }
    }
    pub fn shape(&self) -> Shape {
        self.native
            .map_or(if self.paged { Shape::Page } else { Shape::List }, |r| {
                r.shape
            })
    }
    pub fn section(&self) -> &'static str {
        GROUPS
            .iter()
            .copied()
            .find(|&g| g == self.group)
            .unwrap_or(GROUPS[0])
    }
    pub fn columns(&self, in_directory: bool) -> Vec<(&str, &str)> {
        if let Some(resource) = self.native {
            return resource.columns(&self.fields, in_directory);
        }
        desktop_schema::layout::Region::Columns
            .indices(&self.fields)
            .into_iter()
            .map(|i| &self.fields[i])
            .map(|f| (f.key.as_str(), f.label.as_str()))
            .collect()
    }
    pub fn allowed(&self, user: &Identity) -> bool {
        self.enabled
            && user.permits(&self.permission)
            && user.in_roles(&self.roles)
            && RESOURCES
                .iter()
                .find(|r| r.key == self.key)
                .is_none_or(|r| user.permits(r.permission))
    }
    pub fn export_permission(&self) -> &str {
        if let Some(r) = RESOURCES.iter().find(|r| r.key == self.key) {
            r.export_permission()
        } else {
            &self.permission
        }
    }
}
