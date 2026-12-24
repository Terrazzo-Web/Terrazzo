use server_fn::Http;
use server_fn::ServerFnError;
use server_fn::codec::Json;
use terrazzo::server;

use crate::api::client_address::ClientAddress;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Geometry {
    pub points: Vec<Point>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[server(protocol = Http<Json, Json>)]
pub async fn get_geometry(remote: ClientAddress) -> Result<Geometry, ServerFnError> {
    Ok(geometry2::service::EMPTY_GEOMETRY_FN
        .call(remote, ())
        .await?)
}
