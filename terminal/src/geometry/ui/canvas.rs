// use std::cell::RefCell;
// use std::rc::Rc;

// use terrazzo::autoclone;
// use terrazzo::html;
// use terrazzo::prelude::*;
// use web_sys::MouseEvent;
// use web_sys::PointerEvent;

// #[autoclone]
// #[html]
// pub fn geometry_canvas(state: Rc<CanvasState>) -> XElement {
//     let viewport = Rc::new(RefCell::new(None::<Viewport>));
//     svg(
//         xmlns = XMLNS_SVG,
//         class = super::style::CANVAS,
//         role = "application",
//         aria_label = "Geometry canvas",
//         tabindex = "0",
//         figure_nodes(state.clone(), state.figure_nodes.clone()),
//         selection_rectangle(state.rectangle.clone()),
//         intersection_nodes(state.intersection_previews.clone()),
//         point_nodes(state.points.clone()),
//         after_render = move |element| {
//             autoclone!(viewport, state);
//             if viewport.borrow().is_none() {
//                 let observer = Viewport::watch(element, state.clone());
//                 *viewport.borrow_mut() = observer;
//             }
//         },
//         pointermove = move |event: PointerEvent| {
//             autoclone!(state);
//             if let Some((_, cursor)) = coordinates(&event) {
//                 state.update(|model| model.pointer_move(cursor, event.pointer_id()));
//             }
//         },
//         pointerdown = move |event: PointerEvent| {
//             autoclone!(state);
//             if event.button() != 0 || !event.is_primary() {
//                 return;
//             }
//             if let Some((element, cursor)) = coordinates(&event) {
//                 if let Some(canvas) = element.dyn_ref::<SvgElement>() {
//                     let _ = canvas.focus();
//                 }
//                 let mut capture = false;
//                 state.update(|model| {
//                     capture = model.pointer_down(cursor, event.pointer_id(), event.shift_key())
//                 });
//                 if capture {
//                     let _ = element.set_pointer_capture(event.pointer_id());
//                 }
//             }
//         },
//         pointerup = move |event: PointerEvent| {
//             autoclone!(state);
//             if event.button() != 0 {
//                 return;
//             }
//             if let Some((element, cursor)) = coordinates(&event) {
//                 state.update(|model| model.pointer_up(cursor, event.pointer_id()));
//                 let _ = element.release_pointer_capture(event.pointer_id());
//             }
//         },
//         pointercancel = move |event: PointerEvent| {
//             autoclone!(state);
//             state.update(|model| model.pointer_cancel(event.pointer_id()));
//         },
//         lostpointercapture = move |event: PointerEvent| {
//             autoclone!(state);
//             state.update(|model| model.pointer_cancel(event.pointer_id()));
//         },
//         pointerleave = move |_event: PointerEvent| {
//             autoclone!(state);
//             state.update(Model::pointer_leave);
//         },
//         keydown = move |event: KeyboardEvent| {
//             autoclone!(state);
//             if !event.is_composing()
//                 && !event.ctrl_key()
//                 && !event.meta_key()
//                 && !event.alt_key()
//                 && matches!(event.key().as_str(), "Delete" | "Backspace")
//             {
//                 event.prevent_default();
//                 event.stop_propagation();
//                 state.update(Model::delete_selected);
//             }
//         },
//         click = move |event: MouseEvent| {
//             autoclone!(state);
//             event.stop_propagation();
//             if let Some((_, cursor)) = coordinates(&event) {
//                 state.click(cursor, event.shift_key());
//             }
//         },
//         dblclick = move |event: MouseEvent| {
//             autoclone!(state);
//             event.prevent_default();
//             event.stop_propagation();
//             if let Some((_, cursor)) = coordinates(&event) {
//                 state.update(|model| model.double_click(cursor));
//             }
//         },
//     )
// }
