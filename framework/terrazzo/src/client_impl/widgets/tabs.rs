//! Implements a pattern to have clickable and sortable tabs.

use autoclone::autoclone;
use terrazzo_client::prelude::*;
use terrazzo_macro::html;
use terrazzo_macro::template;
use wasm_bindgen::JsCast as _;
use web_sys::HtmlElement;

terrazzo_css::import_style!(style, "tabs.scss");

/// Describes a list of tabs.
pub trait TabsDescriptor: Clone + 'static {
    type State: TabsState<TabDescriptor = Self::TabDescriptor>;
    type TabDescriptor: TabDescriptor<State = Self::State>;

    fn tab_descriptors(&self) -> &[Self::TabDescriptor];

    fn before_titles(&self, _state: &Self::State) -> impl IntoIterator<Item = impl Into<XNode>> {
        let empty: [XNode; 0] = [];
        return empty;
    }

    fn after_titles(&self, _state: &Self::State) -> impl IntoIterator<Item = impl Into<XNode>> {
        let empty: [XNode; 0] = [];
        return empty;
    }
}

/// The underlying state.
///
/// The state should store the list of tabs, among other things.
pub trait TabsState: Clone + 'static {
    type TabDescriptor: TabDescriptor<State = Self>;
    fn move_tab(&self, after_tab: Option<Self::TabDescriptor>, moved_tab_key: String);
    /// Shares drag state between tab lists whose insertion separators must accept
    /// one another's tabs. Without this, each [`tabs`] instance only reveals its
    /// own separators while one of its titles is being dragged.
    fn dragging(&self) -> Option<XSignal<bool>> {
        None
    }
    fn drag_key() -> &'static str {
        "tab_id"
    }
    fn zone_id(&self) -> Option<String> {
        None
    }
}

/// Describes a single tab.
///
/// This includes how to display the tab title and the tab page item, which is displayed when the item is selected.
pub trait TabDescriptor: Clone + 'static {
    type State: TabsState;
    fn key(&self) -> XString;
    fn title(&self, state: &Self::State) -> impl Into<XNode>;
    fn item(&self, state: &Self::State) -> impl Into<XNode>;
    fn selected(&self, state: &Self::State) -> XSignal<bool>;

    /// Optional request to initialize content without selecting the tab.
    fn content_requested(&self) -> Option<XSignal<bool>> {
        None
    }
}

/// Options to configure how tabs are displayed.
///
/// This is mainly a list of CSS classes to configure the appearance of tabs, when they are selected or not, and during drag-and-drop.
#[derive(Default)]
pub struct TabsOptions<T = Option<XString>> {
    pub tabs_class: T,
    pub titles_class: T,
    pub title_class: T,
    pub items_class: T,
    pub item_class: T,
    pub selected_class: T,
    pub title_show_sep: T,
    pub title_hide_sep: T,
    pub title_drop_zone: T,
    pub title_dropping: T,
    pub title_drop_sep: T,
}

/// The template that renders a list of tabs.
///
/// ```text
/// <tabs>
///     <titles>
///         <title> ... </title>
///         <title selected> ... </title>
///         <title> ... </title>
///     </titles>
///     <items>
///         <item> ... </item>
///         <item selected> ... </item>
///         <item> ... </item>
///     </items>
/// </tabs>
/// ```
#[template(tag = div)]
#[html]
#[autoclone]
pub fn tabs<T: TabsDescriptor>(
    tabs_descriptor: T,
    state: T::State,
    options: Ptr<TabsOptions>,
) -> XElement {
    let options = Ptr::new(TabsOptions::base_options().merge(&options));
    let tab_descriptors = || tabs_descriptor.tab_descriptors().iter();
    let is_dragging = state
        .dragging()
        .unwrap_or_else(|| XSignal::new("is_dragging", false));

    let drop_zone = move |e, tab| {
        autoclone!(state, is_dragging, options);
        drop_zone(e, state.clone(), tab, is_dragging.clone(), options.clone())
    };

    let mut registrations = Consumers::default();

    let tab_titles = {
        let li_list = tab_descriptors().map(|tab| {
            let selected = tab.selected(&state);
            li(key = tab.key(), move |li| {
                autoclone!(tab, state, options, is_dragging);
                tab_title(
                    li,
                    tab.clone(),
                    state.clone(),
                    selected.clone(),
                    options.clone(),
                    is_dragging.clone(),
                )
            })
        });
        let li_list = tab_descriptors().cloned().zip(li_list);
        let li_list = li_list.flat_map(|(tab, title)| {
            [
                title,
                li(move |e| {
                    autoclone!(drop_zone);
                    drop_zone(e, Some(tab.clone()))
                }),
            ]
        });
        let li_list = std::iter::once(li(move |e| {
            autoclone!(drop_zone);
            drop_zone(e, None)
        }))
        .chain(li_list);
        div(
            class = options.titles_class.clone(),
            tabs_descriptor
                .before_titles(&state)
                .into_iter()
                .map(Into::into)..,
            ul(li_list..),
            tabs_descriptor
                .after_titles(&state)
                .into_iter()
                .map(Into::into)..,
        )
    };

    let tab_items = {
        let li_list = tab_descriptors().map(|tab| {
            let selected = tab.selected(&state);
            let ever_selected = XSignal::new("ever-selected", selected.get_value_untracked());
            if let Some(requested) = tab.content_requested() {
                let ever_selected = ever_selected.clone();
                registrations.append_mut(requested.add_subscriber(move |requested| {
                    if requested {
                        ever_selected.set(true);
                    }
                }));
            }
            registrations.append_mut(selected.add_subscriber(move |selected_value| {
                autoclone!(ever_selected);
                if selected_value {
                    ever_selected.set(true);
                }
            }));
            tab_item(
                tab.clone(),
                state.clone(),
                selected,
                ever_selected,
                options.clone(),
            )
        });
        div(class = options.items_class.clone(), ul(li_list..))
    };

    tag(
        after_render = move |_| {
            let _ = &registrations;
        },
        class = options.tabs_class.clone(),
        [tab_titles, tab_items]..,
    )
}

#[autoclone]
#[template]
#[html]
fn drop_zone<S: TabsState>(
    state: S,
    prev_tab: Option<S::TabDescriptor>,
    is_dragging: XSignal<bool>,
    options: Ptr<TabsOptions<XString>>,
) -> XElement {
    let drop_zone_active = XSignal::new("drop-zone-active", false);
    li(
        class %= drop_zone_class(
            is_dragging.clone(),
            drop_zone_active.clone(),
            options.clone(),
        ),
        div(
            class = options.title_drop_zone.clone(),
            style %= move |a: XAttributeTemplate| {
                autoclone!(is_dragging);
                let drop_zone = a.element.html.clone();
                title_drop_zone_style(a, drop_zone, is_dragging.clone())
            },
            drop = move |ev: web_sys::DragEvent| {
                autoclone!(state);
                ev.prevent_default();
                let dt = ev.data_transfer().or_throw("data_transfer");
                let dragged_tab_key = dt.get_data(S::drag_key()).or_throw("Get DRAG_KEY");
                state.move_tab(prev_tab.clone(), dragged_tab_key);
            },
            dragover = |ev: web_sys::DragEvent| {
                ev.prevent_default();
                let dt = ev.data_transfer().or_throw("data_transfer");
                dt.set_drop_effect("move");
            },
            dragenter = move |_: web_sys::DragEvent| {
                autoclone!(drop_zone_active);
                drop_zone_active.set(true);
            },
            dragleave = move |_: web_sys::DragEvent| {
                autoclone!(drop_zone_active);
                drop_zone_active.set(false);
            },
        ),
        div(class = options.title_drop_sep.clone()),
    )
}

#[template(wrap = true)]
#[html]
fn drop_zone_class(
    #[signal] is_dragging: bool,
    #[signal] drop_zone_active: bool,
    options: Ptr<TabsOptions<XString>>,
) -> XAttributeValue {
    let show_or_hide = if is_dragging {
        &options.title_show_sep
    } else {
        &options.title_hide_sep
    };
    if drop_zone_active {
        format!("{show_or_hide} {}", options.title_dropping)
    } else {
        show_or_hide.clone().to_string()
    }
}

#[template]
#[html]
fn title_drop_zone_style(drop_zone: Element, #[signal] is_dragging: bool) -> XAttributeValue {
    if !is_dragging {
        return None;
    }
    let drop_zone: &HtmlElement = drop_zone.dyn_ref().or_throw("drop_zone");
    let li_sep = drop_zone.parent_element().or_throw("drop_zone.parent");
    let li_sep: &HtmlElement = li_sep.dyn_ref().or_throw("as HtmlElement");
    let offset_left = li_sep.offset_left();
    Some(format!("left: calc({offset_left}px - var(--sep-zone)/2);"))
}

#[autoclone]
#[template]
#[html]
fn tab_title<T: TabDescriptor + 'static>(
    tab: T,
    state: T::State,
    #[signal] mut selected: bool,
    options: Ptr<TabsOptions<XString>>,
    is_dragging: XSignal<bool>,
) -> XElement {
    let class = if selected {
        format!("{} {}", options.title_class, options.selected_class).into()
    } else {
        options.title_class.clone()
    };
    let key = tab.key();
    return li(
        class = class,
        draggable = true,
        dragstart = move |ev: web_sys::DragEvent| {
            autoclone!(is_dragging);
            let dt = ev.data_transfer().or_throw("data_transfer");
            let drag_key = T::State::drag_key();
            dt.set_data(drag_key, &key)
                .or_else_throw(|e| format!("Set drag_key={drag_key}: {e:?}"));
            if let Some(zone_id) = state.zone_id() {
                dt.set_data(&zone_id, "1")
                    .or_else_throw(|e| format!("Set zone_id={zone_id}: {e:?}"));
            }
            dt.set_effect_allowed("move");
            is_dragging.set(true);
        },
        dragend = move |_| is_dragging.set(false),
        click = move |_| selected_mut.set(true),
        tab.title(&state).into(),
    );
}

#[template(tag = li, key = tab.key())]
#[html]
fn tab_item<T: TabDescriptor + 'static>(
    tab: T,
    state: T::State,
    selected: XSignal<bool>,
    #[signal] ever_selected: bool,
    options: Ptr<TabsOptions<XString>>,
) -> XElement {
    if !ever_selected {
        return tag(
            class = options.item_class.clone(),
            style::visibility = "hidden",
            style::display = "none",
        );
    }
    return tag(
        class %= tab_item_class(options, selected),
        tab.item(&state).into(),
    );

    #[template(wrap = true)]
    fn tab_item_class(
        options: Ptr<TabsOptions<XString>>,
        #[signal] selected: bool,
    ) -> XAttributeValue {
        if selected {
            format!("{} {}", options.item_class, options.selected_class).into()
        } else {
            options.item_class.clone()
        }
    }
}

mod tab_options {
    use terrazzo_client::prelude::XString;

    use super::TabsOptions;
    use super::style;

    impl TabsOptions<&'static str> {
        pub const fn base_options() -> Self {
            Self {
                tabs_class: style::TABS,
                titles_class: style::TITLES,
                title_class: style::TITLE,
                items_class: style::ITEMS,
                item_class: style::ITEM,
                selected_class: style::SELECTED,
                title_show_sep: style::TITLE_SHOW_SEP,
                title_hide_sep: style::TITLE_HIDE_SEP,
                title_drop_zone: style::TITLE_DROP_ZONE,
                title_dropping: style::TITLE_DROPPING,
                title_drop_sep: style::TITLE_DROP_SEP,
            }
        }

        pub fn merge<O: std::fmt::Display>(
            &self,
            new: &TabsOptions<Option<O>>,
        ) -> TabsOptions<XString> {
            TabsOptions::<XString> {
                tabs_class: Self::merge_class(self.tabs_class, &new.tabs_class),
                titles_class: Self::merge_class(self.titles_class, &new.titles_class),
                title_class: Self::merge_class(self.title_class, &new.title_class),
                items_class: Self::merge_class(self.items_class, &new.items_class),
                item_class: Self::merge_class(self.item_class, &new.item_class),
                selected_class: Self::merge_class(self.selected_class, &new.selected_class),
                title_show_sep: Self::merge_class(self.title_show_sep, &new.title_show_sep),
                title_hide_sep: Self::merge_class(self.title_hide_sep, &new.title_hide_sep),
                title_drop_zone: Self::merge_class(self.title_drop_zone, &new.title_drop_zone),
                title_dropping: Self::merge_class(self.title_dropping, &new.title_dropping),
                title_drop_sep: Self::merge_class(self.title_drop_sep, &new.title_drop_sep),
            }
        }

        fn merge_class(
            base_class: &'static str,
            override_class: &Option<impl std::fmt::Display>,
        ) -> XString {
            override_class
                .as_ref()
                .map(|override_class| format!("{base_class} {override_class}").into())
                .unwrap_or(base_class.into())
        }
    }
}
