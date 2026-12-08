use std::collections::BTreeMap;

use futures::StreamExt as _;
use futures::future::AbortHandle;
use futures::future::Abortable;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use wasm_bindgen_futures::spawn_local;

use super::api::MetricDeltas;
use super::api::stream_metrics;
use crate::frontend::menu::menu;
use crate::frontend::remotes::Remote;
use crate::frontend::remotes_ui::show_remote;
use crate::tiles::APP_COLLAPSIBLE_CONTENT;
use crate::tiles::signals::TilePtr;
use crate::utils::ndjson::NdjsonBuffer;

terrazzo_css::import_style!(style, "metrics.scss");

#[html]
#[template(tag = div)]
pub fn metrics(tile: TilePtr) -> XElement {
    tag(
        class = style::OUTER,
        div(
            class = style::INNER,
            key = "metrics",
            div(
                class = style::HEADER,
                menu(tile.clone()),
                h2(class = style::TITLE, "Metrics"),
                show_remote(tile.remote.clone()),
            ),
            metrics_body(tile.remote.clone()),
        ),
    )
}

#[html]
#[template(tag = div)]
fn metrics_body(#[signal] remote: Remote) -> XElement {
    let values = XSignal::new("metrics", BTreeMap::<String, i64>::new());
    let (abort, registration) = AbortHandle::new_pair();
    let lifetime = scopeguard::guard(abort, |abort| abort.abort());
    let updates = values.clone();
    spawn_local(async move {
        let result = Abortable::new(
            async move {
                let mut stream = stream_metrics(remote).await?.into_inner();
                let mut parser = NdjsonBuffer::<MetricDeltas>::default();
                while let Some(chunk) = stream.next().await {
                    let deltas = parser
                        .push_chunk(&chunk?)
                        .into_iter()
                        .collect::<Result<Vec<_>, _>>()?;
                    updates.update(|values| {
                        let mut values = values.clone();
                        for deltas in deltas {
                            for (name, delta) in deltas {
                                *values.entry(name).or_default() += i64::from(delta);
                            }
                        }
                        Some(values)
                    });
                }
                Ok::<_, server_fn::ServerFnError>(())
            },
            registration,
        )
        .await;
        if let Ok(Err(error)) = result {
            diagnostics::warn!(%error, "Metrics stream failed");
        }
    });
    tag(
        class = style::BODY,
        class = APP_COLLAPSIBLE_CONTENT,
        metrics_table(values),
        after_render = move |_| {
            let _keep = &lifetime;
        },
    )
}

#[html]
#[template(tag = table)]
fn metrics_table(#[signal] values: BTreeMap<String, i64>) -> XElement {
    let rows = values.iter().map(|(name, value)| {
        let value = format_value(*value);
        tr(td("{name}"), td(class = style::VALUE, "{value}"))
    });
    tag(
        class = style::TABLE,
        thead(tr(th("Metric"), th("Value"))),
        tbody(rows..),
    )
}

fn format_value(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut formatted = String::new();
    if value < 0 {
        formatted.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push(',');
        }
        formatted.push(digit);
    }
    formatted
}
