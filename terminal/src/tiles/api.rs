use std::sync::Arc;

use server_fn::Http;
use server_fn::ServerFnError;
use server_fn::codec::Json;
use terrazzo::server;

use super::app::App;
use super::id::TileId;
use crate::api::client_address::ClientAddress;

mod add;
mod add_tab;
mod drop;
mod float;
mod move_child;
mod mutate;
mod remove;
mod select_child;
mod set_tab_title;
pub(crate) mod state;
mod tests;
mod transform;

#[server]
pub async fn get() -> Result<Arc<Tiles>, ServerFnError> {
    Ok(state::TREE.lock()?.clone().unwrap_or_default())
}

#[server]
pub async fn add(
    with_direction: Direction,
    next_to: TileId,
    side: Side,
) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(add::add_node(with_direction, next_to, side)?)
}

#[server]
pub async fn add_tab(
    array_id: TileId,
    after_child: Option<TileId>,
) -> Result<(Arc<Tiles>, TileId), ServerFnError> {
    Ok(add_tab::add_tab(array_id, after_child)?)
}

#[server]
pub async fn move_child(
    array_id: TileId,
    after_child: Option<TileId>,
    moved_child: TileId,
) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(move_child::move_child(array_id, after_child, moved_child)?)
}

#[server]
pub async fn set_tab_title(array_id: TileId, title: String) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(set_tab_title::set_tab_title(array_id, title)?)
}

#[server]
pub async fn select_child(
    array_id: TileId,
    selected: Option<TileId>,
) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(select_child::select_child(array_id, selected)?)
}

#[server]
pub async fn remove(id: TileId) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(remove::remove_node(id)?)
}

#[server]
pub async fn float(id: TileId) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(float::float_node(id)?)
}

#[server]
pub async fn raise_floating(
    array_id: TileId,
    floating_id: TileId,
) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(float::raise_floating(array_id, floating_id)?)
}

#[server]
pub async fn set_floating_position(
    array_id: TileId,
    floating_id: TileId,
    x: i32,
    y: i32,
) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(float::set_floating_position(array_id, floating_id, x, y)?)
}

#[server]
pub async fn set_floating_size(
    array_id: TileId,
    floating_id: TileId,
    width: i32,
    height: i32,
) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(float::set_floating_size(
        array_id,
        floating_id,
        width,
        height,
    )?)
}

#[server]
pub async fn set_floating_collapsed(
    array_id: TileId,
    floating_id: TileId,
    collapsed: bool,
) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(float::set_floating_collapsed(
        array_id,
        floating_id,
        collapsed,
    )?)
}

#[server]
pub async fn set_app(id: TileId, app: App) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(mutate::mutate_node(id, |tile| Tile {
        id: tile.id,
        favorite: tile.favorite && app != App::Favorites,
        app,
        app_config: tile.app_config.clone(),
        remote: tile.remote.clone(),
        title: tile.title.clone(),
    })?)
}

#[server]
pub async fn set_favorite(id: TileId, favorite: bool) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(mutate::mutate_node(id, |tile| Tile {
        id: tile.id,
        favorite: favorite && tile.app != App::Favorites,
        app: tile.app,
        app_config: tile.app_config.clone(),
        remote: tile.remote.clone(),
        title: tile.title.clone(),
    })?)
}

#[server]
pub async fn set_title(id: TileId, title: Arc<str>) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(mutate::mutate_node(id, |tile| Tile {
        id: tile.id,
        favorite: tile.favorite,
        app: tile.app,
        app_config: tile.app_config.clone(),
        remote: tile.remote.clone(),
        title: title.clone(),
    })?)
}

#[server(protocol = Http<Json, Json>)]
pub async fn set_remote(id: TileId, remote: ClientAddress) -> Result<Arc<Tiles>, ServerFnError> {
    Ok(mutate::mutate_node(id, |tile| Tile {
        id: tile.id,
        favorite: tile.favorite,
        app: tile.app,
        app_config: if remote == tile.remote {
            tile.app_config.clone()
        } else {
            Default::default()
        },
        remote,
        title: tile.title.clone(),
    })?)
}

#[cfg(feature = "text-editor")]
#[server(protocol = Http<Json, Json>)]
pub async fn set_editor_path(
    id: TileId,
    remote: ClientAddress,
    path: crate::text_editor::file_path::FilePath<Arc<std::path::Path>>,
) -> Result<(), ServerFnError> {
    mutate::mutate_node(id, |tile| Tile {
        id: tile.id,
        favorite: tile.favorite,
        app: tile.app,
        remote: tile.remote.clone(),
        title: tile.title.clone(),
        // A request from an editor that was replaced by a remote change is stale.
        app_config: {
            let mut config = tile.app_config.clone();
            if tile.remote == remote {
                config.editor_path = Some(path);
            }
            config
        },
    })?;
    Ok(())
}

#[cfg(feature = "rdp")]
#[server(protocol = Http<Json, Json>)]
pub async fn set_rdp_config(
    id: TileId,
    remote: ClientAddress,
    config: crate::rdp::RdpConfigPtr,
) -> Result<Arc<Tiles>, ServerFnError> {
    if config.host.trim().is_empty() || config.port == 0 {
        return Err(ServerFnError::new(
            "Enter a host and a port between 1 and 65535",
        ));
    }
    let mut config = config.as_ref().clone();
    config.password = crate::rdp::password::obfuscate(
        &config.password,
        crate::rdp::password::server_hash().as_deref(),
    );
    let config = crate::rdp::RdpConfigPtr::from(config);
    let mut stale = false;
    let tree = mutate::mutate_node(id, |tile| {
        let mut app_config = tile.app_config.clone();
        if tile.remote != remote {
            stale = true;
        } else {
            app_config.rdp = Some(config);
        }
        Tile {
            id: tile.id,
            favorite: tile.favorite,
            app: tile.app,
            app_config,
            remote: tile.remote.clone(),
            title: tile.title.clone(),
        }
    })?;
    if stale {
        return Err(ServerFnError::new("Remote changed; reload RDP settings"));
    }
    Ok(tree)
}

// Basic
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// Serde
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Direction {
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "H"))]
    Horizontal,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "V"))]
    Vertical,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "T"))]
    Tabbed,
}

// Basic
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// Serde
#[derive(serde::Serialize, serde::Deserialize)]
#[cfg_attr(not(feature = "server"), allow(dead_code))]
pub enum Side {
    Before,
    After,
}

// Basic
#[derive(Debug, PartialEq, Eq)]
// Serde
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Tiles {
    Tile(Tile),
    Array {
        id: TileId,
        direction: Direction,
        title: Arc<str>,
        #[serde(default)]
        selected: Option<TileId>,
        nodes: Vec<Arc<Tiles>>,
        #[serde(default)]
        floating_nodes: Vec<Arc<FloatingTile>>,
    },
}

impl Tiles {
    pub fn id(&self) -> TileId {
        match self {
            Tiles::Tile(tile) => tile.id,
            Tiles::Array { id, .. } => *id,
        }
    }
}

// Basic
#[derive(Debug, PartialEq, Eq)]
// Serde
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Tile {
    pub id: TileId,
    pub app: App,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub app_config: super::app::AppConfig,
    #[serde(default)]
    pub remote: ClientAddress,
    #[serde(default)]
    pub title: Arc<str>,
}

// Basic
#[derive(Clone, Debug, PartialEq, Eq)]
// Serde
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FloatingTile {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub z_index: i32,
    pub tile: Arc<Tiles>,
    pub collapsed: bool,
}

impl Default for Tiles {
    fn default() -> Self {
        Tile {
            id: TileId::first_tile_id(),
            favorite: false,
            app: Default::default(),
            app_config: Default::default(),
            remote: Default::default(),
            title: "New tile".into(),
        }
        .into()
    }
}

impl From<Tile> for Tiles {
    fn from(tile: Tile) -> Self {
        Self::Tile(tile)
    }
}
