//! Plugins and mods, from Modrinth or a file.

use serde_json::{Value, json};
use wisp_core::HttpClient;
use wisp_core::hosting::content;
use wisp_core::hosting::software::Software;
use wisp_core::instances::Loader;
use wisp_core::modrinth::{self, ProjectType, SearchQuery};

use super::{Host, STOP_FIRST, blocking, give, lock, now_ms};
use crate::value;

/// The build of a mod loader to use for a Minecraft version.
pub(super) async fn newest_loader(client: &HttpClient, loader: Loader, game_version: &str) -> Result<Option<String>, String> {
    // A phone's first try often lands while its connection is waking up.
    let found = match wisp_core::loaders::recommended(client, loader, game_version).await {
        Ok(found) => found,
        Err(_) => wisp_core::loaders::recommended(client, loader, game_version).await.map_err(|error| error.to_string())?,
    };
    found.map(Some).ok_or(format!("{} has no build for Minecraft {game_version} yet.", loader.display_name()))
}

impl Host {
    pub(super) fn content(&self, id: &str) -> Result<Value, String> {
        let (server, dir) = self.record(id)?;
        Ok(json!({ "kind": content::folder_of(&server), "items": content::list(&server, &dir), "instanceName": null, "instanceId": null }))
    }

    pub(super) async fn search_content(&self, params: &Value) -> Result<Value, String> {
        let (server, _) = self.record(&value::<String>(params, "id")?)?;
        let (project_type, loaders) = content::kind_of(&server).ok_or("This server takes neither plugins nor mods.")?;
        let search = SearchQuery {
            source: Default::default(),
            query: value(params, "query")?,
            project_type,
            sort: value::<Option<_>>(params, "sort")?.unwrap_or_default(),
            loaders: loaders.iter().map(|loader| loader.to_string()).collect(),
            categories: value::<Option<Vec<String>>>(params, "categories")?.unwrap_or_default().into_iter().take(8).collect(),
            game_version: Some(server.game_version.clone()),
            environment: (project_type == ProjectType::Mod).then(|| "server".to_string()),
            offset: value(params, "offset")?,
            limit: 24,
        };
        give(modrinth::search(&self.0.client, &search).await.map_err(|error| error.to_string())?)
    }

    pub(super) async fn install_content(&self, id: &str, project: &str) -> Result<Value, String> {
        let (server, dir) = self.record(id)?;
        content::install(&self.0.downloads, &server, &dir, project).await?;
        self.changed(id);
        Ok(json!({ "content": self.content(id)?, "wentTo": "server" }))
    }

    pub(super) async fn content_updates(&self, id: &str) -> Result<Value, String> {
        let (server, dir) = self.record(id)?;
        give(content::updates(&self.0.client, &server, &dir).await?)
    }

    pub(super) async fn update_content(&self, id: &str, files: Option<Vec<String>>) -> Result<Value, String> {
        let (server, dir) = self.record(id)?;
        let mut failed = Vec::new();
        for update in content::updates(&self.0.client, &server, &dir).await?.iter().filter(|update| files.as_ref().is_none_or(|files| files.contains(&update.file))) {
            if let Err(error) = content::apply_update(&self.0.downloads, &server, &dir, update).await {
                failed.push(format!("{}: {error}", update.file));
            }
        }
        self.changed(id);
        if failed.is_empty() { self.content(id) } else { Err(failed.join(" ")) }
    }

    pub(super) fn enable_content(&self, id: &str, file: &str, enabled: bool) -> Result<Value, String> {
        let (server, dir) = self.record(id)?;
        content::set_enabled(&server, &dir, file, enabled).map_err(|error| error.to_string())?;
        self.changed(id);
        self.content(id)
    }

    pub(super) fn remove_content(&self, id: &str, file: &str) -> Result<Value, String> {
        let (server, dir) = self.record(id)?;
        let path = content::path_of(&server, &dir, file).ok_or("That's not there anymore.")?;
        std::fs::remove_file(&path).map_err(|error| format!("Couldn't remove it: {error}"))?;
        content::forget(&dir, file);
        self.changed(id);
        self.content(id)
    }

    pub(super) async fn add_file(&self, params: &Value) -> Result<Value, String> {
        use base64::Engine as _;
        let (id, name, data): (String, String, String) = (value(params, "id")?, value(params, "name")?, value(params, "data")?);
        if !name.ends_with(".jar") || name.len() > 200 || name.starts_with('.') || name.contains(['/', '\\', ':']) || name.contains("..") {
            return Err("Pick a mod or plugin file (.jar).".into());
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "That file didn't arrive whole. Try again.")?;
        let (server, dir) = self.record(&id)?;
        let folder = self.0.root.join("adding").join(now_ms().to_string());
        let added = blocking(move || {
            let path = folder.join(&name);
            let added = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, bytes)).map_err(|error| format!("Couldn't save it: {error}")).and_then(|()| content::add_file(&server, &dir, &path));
            let _ = std::fs::remove_dir_all(&folder);
            added
        })
        .await?;
        self.changed(&id);
        give(added)
    }

    /// Changes what a server runs (its world and settings stay). Set up the next time it starts.
    pub(super) async fn set_platform(&self, id: &str, platform: &str) -> Result<Value, String> {
        let (server, _) = self.record(id)?;
        if self.is_live(id) {
            return Err(STOP_FIRST.into());
        }
        let (loader, software) = match platform {
            "vanilla" => (Loader::Vanilla, None),
            "paper" => (Loader::Vanilla, Some(Software::Paper)),
            "purpur" => (Loader::Vanilla, Some(Software::Purpur)),
            "folia" => (Loader::Vanilla, Some(Software::Folia)),
            "fabric" => (Loader::Fabric, None),
            "quilt" => (Loader::Quilt, None),
            "neoforge" => (Loader::NeoForge, None),
            _ => return Err("That kind of server only runs on a computer.".into()),
        };
        if let Some(software) = software {
            let versions = software.versions(&self.0.client).await.map_err(|error| format!("Couldn't check {}'s versions: {error}", software.display_name()))?;
            if !versions.is_empty() && !versions.contains(&server.game_version) {
                return Err(format!("{} has no build for Minecraft {} yet.", software.display_name(), server.game_version));
            }
        }
        let version = match loader {
            Loader::Vanilla => None,
            _ if loader == server.loader && server.software.is_none() => server.loader_version.clone(),
            _ => newest_loader(&self.0.client, loader, &server.game_version).await?,
        };
        self.store()
            .update(id, |server| {
                server.loader = loader;
                server.loader_version = version;
                server.software = software;
            })
            .map_err(|error| error.to_string())?;
        lock(&self.0.ended).remove(id);
        self.changed(id);
        self.view_of(id)
    }
}
