use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;

use super::super::computed_point::IntersectionPreview;
use super::style;

#[template(tag = g)]
#[html]
pub(super) fn intersection_nodes(#[signal] previews: Vec<IntersectionPreview>) -> XElement {
    let nodes = previews
        .iter()
        .map(|preview| {
            g(
                xmlns = "http://www.w3.org/2000/svg",
                key = format!("intersection-{}", preview.id),
                data_intersection_id = preview.id.to_string(),
                class = style::INTERSECTION_PREVIEW,
                circle(
                    xmlns = "http://www.w3.org/2000/svg",
                    class = style::PREVIEW_RING,
                    cx = preview.position.x.to_string(),
                    cy = preview.position.y.to_string(),
                    r = "4",
                ),
                circle(
                    xmlns = "http://www.w3.org/2000/svg",
                    class = style::PREVIEW_DOT,
                    cx = preview.position.x.to_string(),
                    cy = preview.position.y.to_string(),
                    r = "2.5",
                ),
            )
        })
        .collect::<Vec<_>>();
    tag(xmlns = "http://www.w3.org/2000/svg", nodes..)
}
