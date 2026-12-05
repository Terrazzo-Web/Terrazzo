#![cfg(feature = "server")]

use std::sync::Arc;

use terrazzo::axum::Router;
use trz_gateway_common::dynamic_config::DynamicConfig;

use crate::api::server::common::login::login_routes;
use crate::api::server::common::remotes::remotes_routes;
use crate::backend::Server;
use crate::backend::auth::AuthConfig;
use crate::backend::config::DynConfig;

mod common;

pub fn api_routes(
    config: &Arc<DynConfig>,
    auth_config: &Arc<DynamicConfig<Arc<AuthConfig>>>,
    server: &Arc<Server>,
) -> Router {
    let router = Router::new()
        .merge(login_routes(config, auth_config))
        .merge(remotes_routes(config, auth_config, server));

    #[cfg(feature = "text-editor")]
    let router = router.merge(crate::text_editor::fsio::api::fsio_routes(
        auth_config,
        server,
    ));

    return router;
}
