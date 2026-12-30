use super::WebSearchError;
use html_escape::decode_html_entities;
use lol_html::{EndTagHandler, RewriteStrSettings, doc_text, element, rewrite_str};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(super) fn extract_plain_text(source: &str) -> Result<String, WebSearchError> {
    let collected_text = Rc::new(RefCell::new(String::new()));
    let element_text = collected_text.clone();
    let content_text = collected_text.clone();
    let excluded_depth = Rc::new(Cell::new(0_usize));
    let element_excluded_depth = excluded_depth.clone();
    let content_excluded_depth = excluded_depth.clone();

    rewrite_str(
        source,
        RewriteStrSettings::new()
            .append_element_content_handler(element!("*", move |element| {
                let tag_name = element.tag_name();

                if matches!(tag_name.as_str(), "script" | "style" | "template") {
                    element_excluded_depth.set(element_excluded_depth.get().saturating_add(1));
                    let end_tag_excluded_depth = element_excluded_depth.clone();
                    let handler: EndTagHandler<'static> = Box::new(move |_| {
                        end_tag_excluded_depth.set(end_tag_excluded_depth.get().saturating_sub(1));
                        Ok(())
                    });

                    element.on_end_tag(handler)?;
                } else if element_excluded_depth.get() == 0 && is_text_boundary(&tag_name) {
                    element_text.borrow_mut().push(' ');

                    if !matches!(tag_name.as_str(), "br" | "hr") {
                        let output = element_text.clone();
                        let handler: EndTagHandler<'static> = Box::new(move |_| {
                            output.borrow_mut().push(' ');
                            Ok(())
                        });

                        element.on_end_tag(handler)?;
                    }
                }
                Ok(())
            }))
            .append_document_content_handler(doc_text!(move |chunk| {
                if content_excluded_depth.get() == 0 {
                    content_text.borrow_mut().push_str(chunk.as_str());
                }
                Ok(())
            })),
    )
    .map_err(|error| WebSearchError::ResponseBody(error.to_string()))?;
    let output = collected_text.borrow();
    Ok(decode_html_entities(output.as_str())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" "))
}

fn is_text_boundary(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "br"
            | "caption"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "li"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "td"
            | "th"
            | "tr"
            | "ul"
    )
}
