use std::future::ready;

use super::api::Geometry;
use crate::backend::client_service::remote_fn_service;

remote_fn_service::unary::declare_remote_fn!(
    EMPTY_GEOMETRY_FN,
    "empty_geometry",
    (),
    Geometry,
    |_server, ()| ready(Ok::<_, tonic::Status>(Geometry::default()))
);
