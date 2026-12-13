use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;

use crate::text_editor::search::state::SearchPreview;

terrazzo_css::import_style!(style, "previews.scss");

#[html]
#[template(tag = div)]
pub fn preview(#[signal] preview: Option<SearchPreview>) -> XElement {
    let Some(SearchPreview {
        name,
        query,
        matched,
    }) = preview
    else {
        return tag(style::display = "none");
    };
    let start = matched.context_start;
    let end = start + matched.context.len().saturating_sub(1);
    tag(
        class = style::SEARCH_PREVIEW,
        #[cfg(not(feature = "client-prod"))]
        class = "search-match-preview",
        role = "tooltip",
        div(class = style::HEADER, span("{name}"), span("{start}–{end}")),
        matched.context.iter().enumerate().map(|(index, text)| {
            let line = start + index;
            div(
                class = style::CONTEXT_LINE,
                class = (line == matched.line).then_some(style::MATCHED_LINE),
                span(class = style::LINE_NUMBER, "{line}"),
                code(highlight(text, &query)),
            )
        })..,
    )
}

#[html]
pub fn highlight(text: &str, query: &str) -> XElement {
    if query.is_empty() {
        return span("{text}");
    }
    span(
        text.split(query).enumerate().map(|(index, part)| {
            span(
                (index > 0).then(|| mark(class = style::QUERY_MATCH, "{query}"))..,
                "{part}",
            )
        })..,
    )
}
