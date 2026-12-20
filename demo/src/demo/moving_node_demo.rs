use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::sticky_node::StickyScope;
use terrazzo::widgets::sticky_node::sticky_node;

terrazzo_css::import_style!(style, "moving_node_demo.scss");

/// Compares local reconciliation keys with globally retained sticky nodes.
#[template(tag = div)]
#[html]
pub(super) fn moving_node_demo() -> XElement {
    tag(
        h1("Moving nodes across parents"),
        p("Green means the original DOM node survives. Orange means it was recreated."),
        moving_node_example(false),
        moving_node_example(true),
    )
}

#[autoclone]
#[template(tag = div)]
#[html]
fn moving_node_example(sticky: bool) -> XElement {
    let prefix = if sticky { "sticky" } else { "regular" };
    let in_second_parent = XSignal::new("moving-node-parent", false);
    let title = if sticky {
        "Sticky node"
    } else {
        "Regular node"
    };
    let action = if sticky {
        "Move sticky tag"
    } else {
        "Move regular tag"
    };
    tag(
        id = format!("{prefix}-moving-node-demo"),
        h2("{title}"),
        button(
            "{action}",
            click = move |_| {
                autoclone!(in_second_parent);
                let _scope = StickyScope::new();
                in_second_parent.update(|second| Some(!second));
            },
        ),
        moving_node_parents(in_second_parent, sticky),
        // Mark only the initial DOM node, never a later regenerated node.
        after_render = move |element: &Element| {
            element
                .query_selector(&format!("#{prefix}-moving-tag"))
                .or_throw("Find moving tag")
                .or_throw("Initial moving tag")
                .set_attribute("data-original-node", "true")
                .or_throw("Mark initial node");
        },
    )
}

#[template(tag = div)]
#[html]
fn moving_node_parents(#[signal] in_second_parent: bool, sticky: bool) -> XElement {
    let prefix = if sticky { "sticky" } else { "regular" };
    let first = (!in_second_parent).then(|| moving_tag(sticky));
    let second = in_second_parent.then(|| moving_tag(sticky));
    tag(
        id = format!("{prefix}-moving-node-parents"),
        style::display = "flex",
        style::gap = "1em",
        div(
            key = format!("{prefix}-moving-parent-one"),
            id = format!("{prefix}-moving-parent-one"),
            style::border = "1px solid",
            style::padding = "1em",
            style::min_width = "12em",
            h3("Parent 1"),
            first..,
        ),
        div(
            key = format!("{prefix}-moving-parent-two"),
            id = format!("{prefix}-moving-parent-two"),
            style::border = "1px solid",
            style::padding = "1em",
            style::min_width = "12em",
            h3("Parent 2"),
            second..,
        ),
    )
}

#[html]
fn moving_tag(sticky: bool) -> XElement {
    let prefix = if sticky { "sticky" } else { "regular" };
    let node = div(
        key = format!("{prefix}-moving-tag"),
        id = format!("{prefix}-moving-tag"),
        class = style::MOVING_TAG,
        "Moving tag",
    );
    if sticky { sticky_node(node) } else { node }
}
