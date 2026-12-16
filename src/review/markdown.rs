//! Translate the review subset of Markdown into selectable GTK labels.
//! Only markup generated here reaches GTK. Entry text and URLs are escaped.
use gtk::glib::markup_escape_text as escape;
use linkify::{LinkFinder, LinkKind};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

#[derive(Default)]
pub(super) struct Block {
    pub title: bool,
    pub marker: Option<String>,
    pub depth: usize,
    pub markup: String,
}

impl Block {
    fn text(&mut self, value: &str) {
        self.markup.push_str(&escape(value));
    }

    fn link(&mut self, url: &str) {
        let url = escape(url);
        // GTK parses the decoded title a second time as tooltip markup.
        let tooltip = escape(&url);
        self.markup
            .push_str(&format!(r#"<a href="{url}" title="{tooltip}">"#));
    }

    fn finish(&mut self, blocks: &mut Vec<Block>) {
        if self.marker.is_some() || !self.markup.is_empty() {
            blocks.push(std::mem::take(self));
        }
    }
}

fn web_url(url: &str) -> bool {
    url.split_once("://").is_some_and(|(scheme, rest)| {
        (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
            && !rest.is_empty()
            && !url.contains(char::is_whitespace)
    })
}

pub(super) fn render(source: &str) -> Vec<Block> {
    let source = source.trim_matches(['\n', '\r']);
    let mut blocks = Vec::new();
    // A regular first line is the capture title. Keep a leading list intact
    // so the first item participates in numbering and indentation.
    let has_title = matches!(
        Parser::new(source).next(),
        Some(Event::Start(Tag::Paragraph))
    );
    // Keep title and body in one document for reference-style links.
    if has_title && let Some((title, body)) = source.split_once('\n') {
        parse(&format!("{title}\n\n{body}"), &mut blocks);
    } else {
        parse(source, &mut blocks);
    }
    if let Some(first) = blocks.first_mut() {
        first.title = has_title;
    }
    blocks
}

fn parse(source: &str, blocks: &mut Vec<Block>) {
    let mut block = Block::default();
    let mut lists = Vec::new();
    let mut in_link = false;
    let mut finder = LinkFinder::new();
    finder.kinds(&[LinkKind::Url]);
    let mut events = Parser::new_ext(source, Options::ENABLE_STRIKETHROUGH).into_offset_iter();
    while let Some((event, range)) = events.next() {
        match event {
            Event::Start(Tag::Strong) => block.markup.push_str("<b>"),
            Event::End(TagEnd::Strong) => block.markup.push_str("</b>"),
            Event::Start(Tag::Emphasis) => block.markup.push_str("<i>"),
            Event::End(TagEnd::Emphasis) => block.markup.push_str("</i>"),
            Event::Start(Tag::Strikethrough) => block.markup.push_str("<s>"),
            Event::End(TagEnd::Strikethrough) => block.markup.push_str("</s>"),
            Event::Code(code) => {
                block.markup.push_str("<tt>");
                block.text(&code);
                block.markup.push_str("</tt>");
            }
            Event::Start(Tag::Link { dest_url, .. }) if web_url(&dest_url) => {
                in_link = true;
                block.link(&dest_url);
            }
            Event::End(TagEnd::Link) => {
                block.markup.push_str("</a>");
                in_link = false;
            }
            Event::Text(text) if !in_link => {
                for span in finder.spans(&text) {
                    if span.kind().is_some() && web_url(span.as_str()) {
                        block.link(span.as_str());
                        block.text(span.as_str());
                        block.markup.push_str("</a>");
                    } else {
                        block.text(span.as_str());
                    }
                }
            }
            Event::Text(text) | Event::InlineHtml(text) | Event::Html(text) => block.text(&text),
            Event::SoftBreak | Event::HardBreak => block.text("\n"),
            Event::Start(Tag::List(start)) => {
                block.finish(blocks);
                lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                block.depth = lists.len() - 1;
                block.marker = Some(match lists.last_mut().unwrap() {
                    Some(next) => {
                        let marker = format!("{next}.");
                        *next += 1;
                        marker
                    }
                    None => "•".into(),
                });
            }
            Event::End(TagEnd::Item | TagEnd::Paragraph) => block.finish(blocks),
            Event::Start(Tag::Paragraph) => {}
            // Keep unsupported syntax (including images, raw HTML and non-web
            // links) visible as source. Never load resources while browsing.
            Event::Start(tag) => {
                let inline = matches!(tag, Tag::Link { .. } | Tag::Image { .. });
                block.text(source[range.clone()].trim_end_matches(['\n', '\r']));
                for (event, span) in events.by_ref() {
                    if span == range && event == Event::End(tag.to_end()) {
                        break;
                    }
                }
                if !inline {
                    block.finish(blocks);
                }
            }
            Event::Rule => {
                block.text(source[range].trim_end());
                block.finish(blocks);
            }
            _ => {}
        }
    }
    block.finish(blocks);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_styles_are_nested_and_code_stays_literal() {
        let blocks = render("A **bold _title_**\r\n~~old~~ & `*a* < b`\nnext line");
        assert!(blocks[0].title);
        assert_eq!(blocks[0].markup, "A <b>bold <i>title</i></b>");
        assert_eq!(
            blocks[1].markup,
            "<s>old</s> &amp; <tt>*a* &lt; b</tt>\nnext line"
        );
    }

    #[test]
    fn links_escape_attributes_and_keep_punctuation_outside() {
        let blocks = render(
            "[**report**](https://example.org/?a=1&b=2) or https://example.org.\n`https://example.org`",
        );
        assert!(
            blocks[0]
                .markup
                .contains(r#"href="https://example.org/?a=1&amp;b=2""#)
        );
        assert!(
            blocks[0]
                .markup
                .contains(r#"title="https://example.org/?a=1&amp;amp;b=2""#)
        );
        assert!(blocks[0].markup.contains("<b>report</b></a> or "));
        assert!(blocks[0].markup.ends_with(">https://example.org</a>."));
        assert_eq!(blocks[1].markup, "<tt>https://example.org</tt>");
    }

    #[test]
    fn title_can_reference_a_link_defined_after_the_list() {
        let blocks =
            render("[Launch][report]\n1. Ship\n2. Verify\n\n[report]: https://example.org/");
        assert!(blocks[0].title);
        assert!(blocks[0].markup.contains(r#"href="https://example.org/""#));
        assert_eq!(blocks[1].marker.as_deref(), Some("1."));
        assert_eq!(blocks[2].marker.as_deref(), Some("2."));
    }

    #[test]
    fn untrusted_markup_images_and_non_web_links_are_inert() {
        let source = r#"See <b>this</b>, ![image](https://example.org/x) and [file](file:///tmp/x) **today**"#;
        let blocks = render(source);
        assert_eq!(
            blocks[0].markup,
            r#"See &lt;b&gt;this&lt;/b&gt;, ![image](https://example.org/x) and [file](file:///tmp/x) <b>today</b>"#
        );
    }

    #[test]
    fn list_at_start_keeps_numbering_across_nested_bullets() {
        let blocks = render("3. First\n   - one\n   - *two*\n4. Second\n\nAfter");
        let items: Vec<_> = blocks
            .iter()
            .map(|b| (b.marker.as_deref(), b.depth, b.markup.as_str()))
            .collect();
        assert_eq!(
            items,
            [
                (Some("3."), 0, "First"),
                (Some("•"), 1, "one"),
                (Some("•"), 1, "<i>two</i>"),
                (Some("4."), 0, "Second"),
                (None, 0, "After"),
            ]
        );
    }
}
