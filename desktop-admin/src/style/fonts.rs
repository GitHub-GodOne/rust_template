use eframe::egui::{FontData, FontDefinitions, FontFamily, FontId};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

const BODY: &str = "studio-body";
const HEAD: &str = "studio-heading";

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BODY.into()))
}
pub fn heading(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(HEAD.into()))
}

fn face(fonts: &mut FontDefinitions, name: &str, paths: &[PathBuf]) -> Option<String> {
    let bytes = paths.iter().find_map(|p| std::fs::read(p).ok())?;
    fonts
        .font_data
        .insert(name.into(), Arc::new(FontData::from_owned(bytes)));
    Some(name.into())
}

pub(super) fn definitions() -> FontDefinitions {
    static FONTS: OnceLock<FontDefinitions> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut fonts = FontDefinitions::default();
            let windows = std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:/Windows"))
                .join("Fonts");
            let noto = Path::new("/usr/share/fonts/opentype/noto");
            let regular = face(
                &mut fonts,
                "studio-cjk",
                &[
                    windows.join("msyh.ttc"),
                    "/System/Library/Fonts/PingFang.ttc".into(),
                    noto.join("NotoSansCJK-Regular.ttc"),
                    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc".into(),
                    windows.join("simhei.ttf"),
                ],
            );
            let bold = face(
                &mut fonts,
                "studio-cjk-bold",
                &[
                    windows.join("msyhbd.ttc"),
                    noto.join("NotoSansCJK-Bold.ttc"),
                ],
            );
            let latin = face(&mut fonts, "studio-latin", &[windows.join("segoeui.ttf")]);
            let semibold = face(
                &mut fonts,
                "studio-latin-semibold",
                &[windows.join("seguisb.ttf"), windows.join("segoeuib.ttf")],
            );
            // Keep proportional/mono defaults for the embedded client preview.
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .extend(regular.clone());
            }
            let defaults = fonts.families[&FontFamily::Proportional].clone();
            let body = latin
                .into_iter()
                .chain(regular)
                .chain(defaults)
                .collect::<Vec<_>>();
            fonts.families.insert(
                FontFamily::Name(HEAD.into()),
                semibold
                    .into_iter()
                    .chain(bold)
                    .chain(body.iter().cloned())
                    .collect(),
            );
            fonts.families.insert(FontFamily::Name(BODY.into()), body);
            fonts
        })
        .clone()
}
