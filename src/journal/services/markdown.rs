use pulldown_cmark::{html, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use url::Url;

pub(crate) fn excerpt(source: &str, title: &str) -> String {
    let mut text = String::new();
    for event in Parser::new(source) {
        if let Event::Text(chunk) | Event::Code(chunk) = event {
            let chunk = chunk.trim();
            if !chunk.is_empty() && chunk != title {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(chunk);
                if text.chars().count() >= 160 {
                    break;
                }
            }
        }
    }
    text.chars().take(160).collect()
}

pub fn render(source: &str) -> (String, Vec<String>) {
    let mut headings = Vec::new();
    let mut current = None;
    let base = Url::parse("https://markdown.invalid/").expect("constant origin");
    let events = Parser::new_ext(
        source,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    )
    .map(|mut event| {
        match &mut event {
            Event::Html(text) | Event::InlineHtml(text) => return Event::Text(text.clone()),
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                if !base
                    .join(dest_url)
                    .is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "mailto"))
                {
                    *dest_url = "#".into();
                }
            }
            Event::Start(Tag::Heading {
                level: HeadingLevel::H1 | HeadingLevel::H2 | HeadingLevel::H3,
                id,
                ..
            }) => {
                *id = Some(format!("section-{}", headings.len() + 1).into());
                current = Some(String::new());
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(name) = current.take() {
                    headings.push(name)
                }
            }
            Event::Text(t) | Event::Code(t) => {
                if let Some(name) = &mut current {
                    name.push_str(t)
                }
            }
            _ => {}
        }
        event
    });
    let mut body = String::with_capacity(source.len());
    html::push_html(&mut body, events);
    (body, headings)
}
#[cfg(test)]
mod tests {
    #[test]
    fn escapes_raw_html_and_builds_outline_and_tables() {
        let (html, toc) = super::render("## A **B**\n\n<script>x</script>\n\n|a|b|\n|-|-|\n|1|2|");
        assert_eq!(toc, ["A B"]);
        assert!(
            html.contains("id=\"section-1\"")
                && html.contains("<table>")
                && !html.contains("<script>")
        );
    }
}
