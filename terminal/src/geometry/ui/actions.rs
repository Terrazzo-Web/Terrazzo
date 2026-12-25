// use std::rc::Rc;

// use terrazzo::autoclone;
// use terrazzo::html;
// use terrazzo::prelude::*;
// use terrazzo::template;
// use wasm_bindgen::JsCast as _;
// use web_sys::HtmlInputElement;
// use web_sys::InputEvent;

// use super::super::figure::Figure;
// use super::super::figure::circle::Circle;
// use super::super::figure::figure_id::FigureID;
// use super::super::figure::line::Line;
// use super::super::figure::rectangle::Rectangle;
// use super::super::figure::segment::Segment;
// use super::super::point_id::PointID;
// use super::canvas_state::CanvasState;
// use super::figure_view::FigureRow;
// use super::style;
// use crate::assets::icons;

// type FigureFactory = fn(FigureID, [PointID; 2]) -> Box<dyn Figure>;

// #[template(tag = div)]
// #[html]
// pub(super) fn actions_panel(state: Rc<CanvasState>, #[signal] selected: Vec<PointID>) -> XElement {
//     let content = match selected.as_slice() {
//         [] => div(
//             h2("Selection"),
//             p("Select a point to name it, or two points to create a figure."),
//         ),
//         [id] => point_name_editor(state.clone(), *id),
//         [a, b] => div(
//             h2("2 points selected"),
//             p(
//                 class = style::POINT_PAIR,
//                 XText(format!("{} · {}", state.label(*a), state.label(*b)).into()),
//             ),
//             creation_hint(state.can_create.clone()),
//             figure_group(state.clone(), "Lines", "Line", |id, points| {
//                 Box::new(Line { id, points })
//             }),
//             figure_group(state.clone(), "Segments", "Segment", |id, endpoints| {
//                 Box::new(Segment { id, endpoints })
//             }),
//             p(
//                 class = style::CIRCLE_ROLES,
//                 XText(
//                     format!(
//                         "New circle: center {}; through {}",
//                         state.label(*a),
//                         state.label(*b)
//                     )
//                     .into(),
//                 ),
//             ),
//             figure_group(state.clone(), "Circles", "Circle", |id, points| {
//                 Box::new(Circle { id, points })
//             }),
//             figure_group(state.clone(), "Rectangles", "Rectangle", |id, points| {
//                 Box::new(Rectangle { id, points })
//             }),
//         ),
//         _ => div(
//             h2(XText(format!("{} points selected", selected.len()).into())),
//             p("Select one point to name it, or two points to create a figure."),
//         ),
//     };
//     tag(class = style::ACTIONS_CONTENT, content)
// }

// #[autoclone]
// #[html]
// fn point_name_editor(state: Rc<CanvasState>, id: PointID) -> XElement {
//     div(
//         key = format!("name-editor-{id}"),
//         h2("1 point selected"),
//         label(
//             class = style::NAME_EDITOR,
//             span("Name"),
//             input(
//                 key = format!("name-input-{id}"),
//                 class = style::NAME_INPUT,
//                 r#type = "text",
//                 aria_label = "Point name",
//                 value = state.name(id),
//                 autocomplete = "off",
//                 input = move |event: InputEvent| {
//                     autoclone!(state);
//                     if let Some(input) = event
//                         .target()
//                         .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
//                     {
//                         state.rename_point(id, input.value());
//                     }
//                 },
//             ),
//         ),
//     )
// }

// #[template(tag = p)]
// #[html]
// fn creation_hint(#[signal] enabled: bool) -> XElement {
//     tag(
//         class = style::HINT,
//         (!enabled).then(|| XText("Move the points apart to create a figure.".into()))..,
//     )
// }

// #[html]
// fn figure_group(
//     state: Rc<CanvasState>,
//     heading: &'static str,
//     kind: &'static str,
//     factory: FigureFactory,
// ) -> XElement {
//     section(
//         class = style::FIGURE_GROUP,
//         div(
//             class = style::GROUP_HEADER,
//             h3("{heading}"),
//             create_button(state.clone(), kind, factory, state.can_create.clone()),
//         ),
//         figure_rows(state.clone(), kind, state.figure_rows.clone()),
//     )
// }

// #[autoclone]
// #[template(tag = button)]
// #[html]
// fn create_button(
//     state: Rc<CanvasState>,
//     kind: &'static str,
//     factory: FigureFactory,
//     #[signal] enabled: bool,
// ) -> XElement {
//     tag(
//         class = style::ICON_BUTTON,
//         r#type = "button",
//         aria_label = format!("Create {}", kind.to_lowercase()),
//         title = format!("Create {}", kind.to_lowercase()),
//         disabled = (!enabled).then_some("disabled"),
//         img(class = style::ACTION_ICON, src = icons::add_tab(), alt = ""),
//         click = move |_| {
//             autoclone!(state);
//             state.create_figure(factory);
//         },
//     )
// }

// #[template(tag = ul)]
// #[html]
// fn figure_rows(
//     state: Rc<CanvasState>,
//     kind: &'static str,
//     #[signal] rows: Vec<FigureRow>,
// ) -> XElement {
//     let nodes = rows
//         .iter()
//         .filter(|row| row.kind == kind)
//         .map(|row| figure_row(state.clone(), row))
//         .collect::<Vec<_>>();
//     tag(class = style::FIGURE_ROWS, nodes..)
// }

// #[autoclone]
// #[html]
// fn figure_row(state: Rc<CanvasState>, row: &FigureRow) -> XElement {
//     let id = row.id;
//     li(
//         key = format!("figure-row-{id}"),
//         class = style::FIGURE_ROW,
//         div(
//             class = style::FIGURE_DESCRIPTION,
//             span(XText(format!("{} {id}", row.kind).into())),
//             row.details.as_ref().map(|details| small("{details}"))..,
//         ),
//         button(
//             class = style::ICON_BUTTON,
//             r#type = "button",
//             aria_label = format!("Delete {} {id}", row.kind.to_lowercase()),
//             title = format!("Delete {} {id}", row.kind.to_lowercase()),
//             img(
//                 class = style::ACTION_ICON,
//                 class = style::TRASH_ICON,
//                 src = icons::close_app(),
//                 alt = "",
//             ),
//             click = move |_| {
//                 autoclone!(state);
//                 state.delete_figure(id);
//             },
//         ),
//     )
// }
