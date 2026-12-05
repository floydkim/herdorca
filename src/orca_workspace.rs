use crate::{hc::Core, model::{Model, Tab}, mods, spawn};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc};

const PREFIX: &str = "orca:";

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Binding {
    host: String,
    worktree: String,
    tab: String,
    terminal: String,
    pub(crate) title: String,
    pub(crate) folder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) worktree_name: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct RemoteTab {
    pub(crate) tab: String,
    terminal: String,
    title: String,
    worktree: String,
    folder: String,
    worktree_name: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(crate) struct RemoteWorktree {
    id: String,
    folder: String,
    name: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(crate) struct Catalog {
    pub(crate) tabs: Vec<RemoteTab>,
    worktrees: Vec<RemoteWorktree>,
    skipped: usize,
    truncated: bool,
}

#[derive(Default, Serialize)]
pub(crate) struct ImportResult {
    pub(crate) worktrees_added: usize,
    pub(crate) tabs_added: usize,
    pub(crate) tabs_existing: usize,
    pub(crate) tabs_unavailable: usize,
}

pub(crate) struct Workspace {
    pub(crate) binding: Binding,
    pub(crate) catalog_core: Arc<Core>,
    pub(crate) catalog: Option<Catalog>,
    bridge: PathBuf,
}

pub(crate) fn is_address(address: &str) -> bool {
    address.starts_with(PREFIX)
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

impl Binding {
    pub(crate) fn address(&self) -> String {
        format!("{PREFIX}{}:{}", self.host, self.tab)
    }

    fn valid(&self) -> bool {
        valid_id(&self.host)
            && valid_id(&self.tab)
            && self.terminal.starts_with("term_")
            && valid_id(&self.terminal)
    }
}

impl Workspace {
    #[cfg(test)]
    pub(crate) fn test_catalog(binding: Binding, tabs: Vec<RemoteTab>) -> Self {
        Self {
            binding,
            catalog_core: crate::hc::offline(),
            catalog: Some(Catalog { tabs, worktrees: vec![], skipped: 0, truncated: false }),
            bridge: PathBuf::from("/nonexistent-orca-test-bridge"),
        }
    }

    pub(crate) fn load() -> Option<Self> {
        let bridge = PathBuf::from(std::env::var_os("HERDR_ORCA_BRIDGE")?);
        match Self::connect(bridge) {
            Ok(workspace) => Some(workspace),
            Err(error) => {
                tracing::warn!("Orca workspace unavailable: {error:#}");
                None
            }
        }
    }

    fn connect(bridge: PathBuf) -> Result<Self> {
        let binding: Binding =
            serde_json::from_slice(&std::fs::read(mods::app_dir().join("orca-workspace.json"))?)?;
        if !binding.valid() {
            bail!("invalid Orca workspace binding");
        }
        let mut command = spawn::command(&bridge);
        command.env_remove("ORCA_WORKSPACE_TERMINAL");
        command.env("ORCA_WORKSPACE_WORKTREE", &binding.worktree);
        let catalog_core = Core::connect_command(command)?;
        Ok(Self {
            binding,
            catalog_core,
            catalog: None,
            bridge,
        })
    }

    fn space_id(&self, model: &Model, worktree: &str) -> Option<String> {
        model.spaces.iter().find(|space| {
            space.machine.is_none() && (
                space.rest.get("orca_worktree").is_some_and(|source|
                    source["host"] == self.binding.host && source["id"] == worktree)
                || space.tabs.iter().any(|tab| tab.rest.get("orca")
                    .and_then(|data| self.persisted(data))
                    .is_some_and(|binding| binding.worktree == worktree))
            )
        }).map(|space| space.id.clone())
    }

    fn make_space(&self, model: &mut Model, worktree: &RemoteWorktree) -> String {
        let id = model.fresh_id("sp");
        model.add_empty_space(&id, &worktree.name, &worktree.folder);
        let space = model.space_mut(&id).expect("space was just inserted");
        space.rest.insert("orca_worktree".into(), json!({ "host": self.binding.host, "id": worktree.id }));
        id
    }

    pub(crate) fn attach(&self, model: &mut Model, id: Option<&str>) -> Result<String, String> {
        if let Some(pane) = model.pane_of(&self.address_for(id)) {
            model.focus_pane(&pane);
            return Ok(pane);
        }
        let binding = self.select(id).ok_or("Orca tab was not found on the configured host")?;
        let space = self.space_id(model, &binding.worktree).unwrap_or_else(|| {
            self.make_space(model, &RemoteWorktree {
                id: binding.worktree.clone(),
                name: binding.worktree_name.clone().unwrap_or_else(|| binding.title.clone()),
                folder: binding.folder.clone(),
            })
        });
        let pane = Self::add_tab(model, &space, &binding, true);
        model.active = Some(space);
        Ok(pane)
    }

    fn add_tab(model: &mut Model, space: &str, binding: &Binding, focus: bool) -> String {
        let (tab, pane) = (model.fresh_id("tb"), model.fresh_id("p"));
        let mut tab = Tab::new(&tab, &binding.title, &pane, &binding.address());
        tab.rest.insert("orca".into(), json!(binding));
        if focus || model.space(space).is_some_and(|space| space.tabs.is_empty()) {
            model.add_tab(space, tab);
        } else {
            model.add_tab_unselected(space, tab);
        }
        pane
    }

    pub(crate) fn import(&self, model: &mut Model) -> Result<ImportResult, String> {
        let catalog = self.catalog.as_ref().ok_or("Orca worktree list is unavailable")?;
        if catalog.truncated {
            return Err("Orca returned an incomplete worktree list".into());
        }
        let mut result = ImportResult { tabs_unavailable: catalog.skipped, ..Default::default() };
        for worktree in &catalog.worktrees {
            let space = self.space_id(model, &worktree.id).unwrap_or_else(|| {
                result.worktrees_added += 1;
                self.make_space(model, worktree)
            });
            for row in catalog.tabs.iter().filter(|row| row.worktree == worktree.id) {
                if model.pane_of(&self.address_for(Some(&row.tab))).is_some() {
                    result.tabs_existing += 1;
                    continue;
                }
                let Some(binding) = self.binding_for(row) else {
                    result.tabs_unavailable += 1;
                    continue;
                };
                Self::add_tab(model, &space, &binding, false);
                result.tabs_added += 1;
            }
        }
        Ok(result)
    }

    fn persisted(&self, data: &Value) -> Option<Binding> {
        let binding: Binding = serde_json::from_value(data.clone()).ok()?;
        (binding.valid() && binding.host == self.binding.host).then_some(binding)
    }

    pub(crate) fn view_core(&self, address: &str, data: &Value) -> Option<Arc<Core>> {
        let binding = self.persisted(data)?;
        if binding.address() != address {
            return None;
        }
        let mut command = spawn::command(&self.bridge);
        command.env("ORCA_WORKSPACE_TERMINAL", binding.terminal);
        command.env("ORCA_WORKSPACE_TAB", binding.tab);
        command.env("ORCA_WORKSPACE_WORKTREE", binding.worktree);
        match Core::connect_command(command) {
            Ok(core) => Some(core),
            Err(error) => {
                tracing::warn!("Orca terminal view could not connect: {error:#}");
                None
            }
        }
    }

    pub(crate) fn address_for(&self, id: Option<&str>) -> String {
        format!(
            "{PREFIX}{}:{}",
            self.binding.host,
            id.unwrap_or(&self.binding.tab)
        )
    }

    pub(crate) fn select(&self, id: Option<&str>) -> Option<Binding> {
        let Some(id) = id else {
            return Some(self.binding.clone());
        };
        let row = self.catalog.as_ref()?.tabs.iter().find(|row| row.tab == id)?;
        self.binding_for(row)
    }

    fn binding_for(&self, row: &RemoteTab) -> Option<Binding> {
        let binding = Binding {
            tab: row.tab.clone(),
            terminal: row.terminal.clone(),
            title: row.title.clone(),
            worktree: row.worktree.clone(),
            folder: row.folder.clone(),
            worktree_name: Some(row.worktree_name.clone()),
            ..self.binding.clone()
        };
        binding.valid().then_some(binding)
    }

    pub(crate) fn title(&self, data: &Value) -> Option<String> {
        let binding = self.persisted(data)?;
        let Some(catalog) = &self.catalog else {
            return Some("Loading".into());
        };
        let title = catalog.tabs
            .iter()
            .find(|row| {
                row.tab == binding.tab
                    && row.worktree == binding.worktree
            })
            .map(|row| crate::terminal::shown_title(&row.title).into_owned())
            .unwrap_or_else(|| "Unavailable".into());
        Some(title)
    }
}
