//! Modelo de dados persistido em `~/.config/regente/state.json`.
//!
//! Workspace > Andar > (terminais, notas, portais, árvores de arquivos, conexões).
//! Os três layouts (canvas, mosaico e colmeia) ficam salvos ao mesmo tempo em cada
//! terminal; trocar de modo só muda qual deles a interface desenha.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const STATE_VERSION: u32 = 1;
pub const GROUND: &str = "Térreo";

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Canvas,
    #[default]
    Mosaico,
    Colmeia,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s.trim().to_lowercase().as_str() {
            "canvas" => Some(Mode::Canvas),
            "mosaico" | "mosaic" | "tiling" => Some(Mode::Mosaico),
            "colmeia" | "honeycomb" | "hive" => Some(Mode::Colmeia),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Canvas => "canvas",
            Mode::Mosaico => "mosaico",
            Mode::Colmeia => "colmeia",
        }
    }
}

/// Presets de área do mosaico e da colmeia, com quantas áreas de foco cada um tem.
pub const AREA_PRESETS_MOSAICO: &[(&str, u8)] =
    &[("foco-esquerda", 1), ("foco-topo", 1), ("dois-focos", 2), ("dois-focos-topo", 2), ("quatro-focos", 4), ("so-mosaico", 0)];
pub const AREA_PRESETS_COLMEIA: &[(&str, u8)] =
    &[("foco-centro", 1), ("foco-esquerda", 1), ("so-colmeia", 0)];

/// Tamanhos do mosaico (colunas × linhas da grade) e da colmeia.
pub const SIZES_MOSAICO: &[&str] = &["1x1", "2x1", "1x2", "2x2", "3x2", "cheio"];
pub const SIZES_COLMEIA: &[&str] = &["compacto", "normal", "foco"];

pub fn colmeia_for_mosaico(size: &str) -> &'static str {
    match size {
        "1x1" | "2x1" | "1x2" => "compacto",
        "cheio" | "3x2" => "foco",
        _ => "normal",
    }
}

pub fn mosaico_for_colmeia(size: &str) -> &'static str {
    match size {
        "compacto" => "1x1",
        "foco" => "cheio",
        _ => "2x2",
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Preset {
    pub name: String,
    /// Linha de comando. Vazia = shell do usuário.
    pub command: String,
    pub color: String,
    pub icon: String,
    /// Terminais criados com este preset nascem como Maestro.
    pub maestro: bool,
    pub quick_start: bool,
    /// O Maestro pode recrutar com este preset.
    pub recruitable: bool,
}

impl Default for Preset {
    fn default() -> Preset {
        Preset {
            name: String::new(),
            command: String::new(),
            color: "#8E8E93".into(),
            icon: "terminal".into(),
            maestro: false,
            quick_start: true,
            recruitable: true,
        }
    }
}

pub fn default_presets() -> Vec<Preset> {
    let p = |name: &str, command: &str, color: &str, icon: &str| Preset {
        name: name.into(),
        command: command.into(),
        color: color.into(),
        icon: icon.into(),
        ..Preset::default()
    };
    vec![
        p("Claude Code", "claude", "#F2A77F", "claude"),
        p("Claude Code · Opus", "claude --model opus --effort max", "#FF9F0A", "claude"),
        p("Codex", "codex", "#30D158", "codex"),
        p("Kiro CLI", "kiro-cli", "#BF5AF2", "kiro"),
        p("Shell", "", "#8E8E93", "terminal"),
    ]
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub prompt: String,
    /// `None` = global; `Some(id)` = só naquele workspace.
    pub workspace: Option<String>,
    pub color: String,
    pub icon: String,
    pub updated: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Terminal {
    pub id: String,
    pub name: String,
    pub preset: Option<String>,
    pub role: Option<String>,
    pub command: String,
    /// Pasta do projeto (o terminal com role roda dentro de `.maestri/roles/<id>`).
    pub dir: String,
    pub color: String,
    pub maestro: bool,
    pub size_mosaico: String,
    pub size_colmeia: String,
    pub order: i64,
    /// Área de foco onde está fixado (1 ou 2).
    pub pinned: Option<u8>,
    pub canvas: Rect,
    pub recruited_by: Option<String>,
    pub created: u64,
}

impl Default for Terminal {
    fn default() -> Terminal {
        Terminal {
            id: new_id(),
            name: String::new(),
            preset: None,
            role: None,
            command: String::new(),
            dir: String::new(),
            color: "#F2A77F".into(),
            maestro: false,
            size_mosaico: "1x1".into(),
            size_colmeia: "normal".into(),
            order: 0,
            pinned: None,
            canvas: Rect::new(80.0, 80.0, 640.0, 400.0),
            recruited_by: None,
            created: now_ms(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Note {
    pub id: String,
    pub name: String,
    /// Nome fixo: não muda com a primeira linha.
    pub fixed_name: bool,
    /// Arquivo markdown no disco.
    pub path: String,
    pub color: String,
    pub locked: bool,
    pub stack: Option<String>,
    pub canvas: Rect,
}

impl Default for Note {
    fn default() -> Note {
        Note {
            id: new_id(),
            name: String::new(),
            fixed_name: false,
            path: String::new(),
            color: "#FFD60A".into(),
            locked: false,
            stack: None,
            canvas: Rect::new(80.0, 520.0, 320.0, 260.0),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Portal {
    pub id: String,
    pub name: String,
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub canvas: Rect,
}

impl Default for Portal {
    fn default() -> Portal {
        Portal {
            id: new_id(),
            name: "Portal".into(),
            url: "about:blank".into(),
            width: 1280,
            height: 800,
            canvas: Rect::new(760.0, 80.0, 560.0, 380.0),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FileTree {
    pub id: String,
    pub dir: String,
    pub canvas: Rect,
}

impl Default for FileTree {
    fn default() -> FileTree {
        FileTree { id: new_id(), dir: String::new(), canvas: Rect::new(80.0, 820.0, 300.0, 360.0) }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub a: String,
    pub b: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct FloorStatus {
    pub text: String,
    /// working | blocked | review | done
    pub state: String,
    pub progress: Option<String>,
    pub updated: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CanvasView {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for CanvasView {
    fn default() -> CanvasView {
        CanvasView { x: 0.0, y: 0.0, zoom: 1.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Floor {
    pub id: String,
    pub name: String,
    pub dir: String,
    /// Pasta fixada para os próximos terminais deste andar (se vazia, usa `dir`).
    pub term_dir: Option<String>,
    pub branch: Option<String>,
    /// Repositório de onde saiu a worktree deste andar.
    pub worktree_of: Option<String>,
    pub mode: Mode,
    pub area_mosaico: String,
    pub area_colmeia: String,
    pub terminals: Vec<Terminal>,
    pub notes: Vec<Note>,
    pub portals: Vec<Portal>,
    pub filetrees: Vec<FileTree>,
    pub connections: Vec<Connection>,
    pub status: Option<FloorStatus>,
    pub view: CanvasView,
}

impl Default for Floor {
    fn default() -> Floor {
        Floor {
            id: new_id(),
            name: GROUND.into(),
            dir: String::new(),
            term_dir: None,
            branch: None,
            worktree_of: None,
            mode: Mode::Mosaico,
            area_mosaico: "foco-esquerda".into(),
            area_colmeia: "foco-centro".into(),
            terminals: Vec::new(),
            notes: Vec::new(),
            portals: Vec::new(),
            filetrees: Vec::new(),
            connections: Vec::new(),
            status: None,
            view: CanvasView::default(),
        }
    }
}

impl Floor {
    pub fn is_ground(&self) -> bool {
        is_ground_name(&self.name)
    }
    pub fn area_preset(&self) -> &str {
        match self.mode {
            Mode::Colmeia => &self.area_colmeia,
            _ => &self.area_mosaico,
        }
    }
    /// Quantas áreas de foco o preset atual tem.
    pub fn focus_areas(&self) -> u8 {
        let (list, name) = match self.mode {
            Mode::Colmeia => (AREA_PRESETS_COLMEIA, self.area_colmeia.as_str()),
            _ => (AREA_PRESETS_MOSAICO, self.area_mosaico.as_str()),
        };
        list.iter().find(|(n, _)| *n == name).map(|(_, a)| *a).unwrap_or(1)
    }
    pub fn next_order(&self) -> i64 {
        self.terminals.iter().map(|t| t.order).max().unwrap_or(-1) + 1
    }
    pub fn connected(&self, id: &str) -> Vec<String> {
        self.connections
            .iter()
            .filter_map(|c| {
                if c.a == id {
                    Some(c.b.clone())
                } else if c.b == id {
                    Some(c.a.clone())
                } else {
                    None
                }
            })
            .collect()
    }
    pub fn is_connected(&self, a: &str, b: &str) -> bool {
        self.connections.iter().any(|c| (c.a == a && c.b == b) || (c.a == b && c.b == a))
    }
    pub fn connect(&mut self, a: &str, b: &str) -> bool {
        if a == b || self.is_connected(a, b) {
            return false;
        }
        self.connections.push(Connection { a: a.into(), b: b.into() });
        true
    }
    pub fn disconnect_node(&mut self, id: &str) {
        self.connections.retain(|c| c.a != id && c.b != id);
    }
    /// Fixa um terminal numa área; quem estava nela volta para a grade.
    pub fn pin(&mut self, term_id: &str, area: u8) -> Result<(), String> {
        if !(1..=4).contains(&area) {
            return Err("a área precisa ser de 1 a 4".into());
        }
        if !self.terminals.iter().any(|t| t.id == term_id) {
            return Err("terminal não está neste andar".into());
        }
        for t in &mut self.terminals {
            if t.pinned == Some(area) || t.id == term_id {
                t.pinned = None;
            }
        }
        if let Some(t) = self.terminals.iter_mut().find(|t| t.id == term_id) {
            t.pinned = Some(area);
        }
        Ok(())
    }
    pub fn unpin(&mut self, term_id: &str) -> bool {
        match self.terminals.iter_mut().find(|t| t.id == term_id) {
            Some(t) if t.pinned.is_some() => {
                t.pinned = None;
                true
            }
            _ => false,
        }
    }
    /// Troca posição e fixação de dois terminais.
    pub fn swap(&mut self, a: &str, b: &str) -> Result<(), String> {
        let ia = self.terminals.iter().position(|t| t.id == a).ok_or("terminal A não está neste andar")?;
        let ib = self.terminals.iter().position(|t| t.id == b).ok_or("terminal B não está neste andar")?;
        let (oa, pa, ca) = (self.terminals[ia].order, self.terminals[ia].pinned, self.terminals[ia].canvas);
        let (ob, pb, cb) = (self.terminals[ib].order, self.terminals[ib].pinned, self.terminals[ib].canvas);
        self.terminals[ia].order = ob;
        self.terminals[ia].pinned = pb;
        self.terminals[ia].canvas = cb;
        self.terminals[ib].order = oa;
        self.terminals[ib].pinned = pa;
        self.terminals[ib].canvas = ca;
        Ok(())
    }
    /// Terminais na ordem em que aparecem no mosaico e na colmeia.
    pub fn ordered(&self) -> Vec<&Terminal> {
        let mut list: Vec<&Terminal> = self.terminals.iter().collect();
        list.sort_by_key(|t| (t.pinned.map(|p| p as i64).unwrap_or(i64::MAX), t.order));
        list
    }
}

pub fn is_ground_name(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n == "térreo" || n == "terreo" || n == "ground"
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub dir: String,
    pub icon: String,
    pub floors: Vec<Floor>,
    pub active_floor: String,
}

impl Default for Workspace {
    fn default() -> Workspace {
        let ground = Floor::default();
        Workspace {
            id: new_id(),
            name: "Pessoal".into(),
            dir: String::new(),
            icon: String::new(),
            floors: vec![],
            active_floor: ground.id.clone(),
        }
        .with_floor(ground)
    }
}

impl Workspace {
    fn with_floor(mut self, mut floor: Floor) -> Workspace {
        if floor.dir.is_empty() {
            floor.dir = self.dir.clone();
        }
        self.active_floor = floor.id.clone();
        self.floors.push(floor);
        self
    }
    pub fn new(name: &str, dir: &str) -> Workspace {
        let mut ws = Workspace { name: name.into(), dir: dir.into(), ..Workspace::default() };
        for f in &mut ws.floors {
            f.dir = dir.into();
        }
        ws
    }
    pub fn floor(&self, name: &str) -> Option<&Floor> {
        if is_ground_name(name) {
            return self.floors.first();
        }
        self.floors.iter().find(|f| f.name.eq_ignore_ascii_case(name.trim()) || f.id == name)
    }
    pub fn floor_mut(&mut self, name: &str) -> Option<&mut Floor> {
        if is_ground_name(name) {
            return self.floors.first_mut();
        }
        self.floors.iter_mut().find(|f| f.name.eq_ignore_ascii_case(name.trim()) || f.id == name)
    }
    pub fn floor_by_id(&self, id: &str) -> Option<&Floor> {
        self.floors.iter().find(|f| f.id == id)
    }
    pub fn floor_by_id_mut(&mut self, id: &str) -> Option<&mut Floor> {
        self.floors.iter_mut().find(|f| f.id == id)
    }
    pub fn terminals(&self) -> impl Iterator<Item = (&Floor, &Terminal)> {
        self.floors.iter().flat_map(|f| f.terminals.iter().map(move |t| (f, t)))
    }
    /// Todos os nomes de nós (terminais, notas e portais) do workspace.
    pub fn node_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for f in &self.floors {
            out.extend(f.terminals.iter().map(|t| t.name.clone()));
            out.extend(f.notes.iter().map(|n| n.name.clone()));
            out.extend(f.portals.iter().map(|p| p.name.clone()));
        }
        out
    }
    /// Nome livre no workspace: `Nome`, `Nome (2)`, `Nome (3)`...
    pub fn unique_name(&self, wanted: &str) -> String {
        let wanted = if wanted.trim().is_empty() { "Terminal" } else { wanted.trim() };
        let names = self.node_names();
        if !names.iter().any(|n| n == wanted) {
            return wanted.to_string();
        }
        (2..)
            .map(|i| format!("{wanted} ({i})"))
            .find(|c| !names.iter().any(|n| n == c))
            .unwrap()
    }
}

/// Onde um nó está: índice do workspace, do andar e do item na lista certa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Terminal,
    Note,
    Portal,
    FileTree,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeRef {
    pub ws: usize,
    pub floor: usize,
    pub index: usize,
    pub kind: NodeKind,
    pub id: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct State {
    pub version: u32,
    pub workspaces: Vec<Workspace>,
    pub active_workspace: String,
    pub presets: Vec<Preset>,
    pub roles: Vec<Role>,
    pub shortcuts: BTreeMap<String, String>,
    /// dark | light | auto
    pub theme: String,
    /// Gravar trocas de modo e focos em stats.jsonl.
    pub stats_log: bool,
    /// Tamanhos de um terminal novo quando não se escolhe nenhum.
    pub default_size_mosaico: String,
    pub default_size_colmeia: String,
}

pub fn default_shortcuts() -> BTreeMap<String, String> {
    [
        ("palette", "Ctrl+K"),
        ("new-terminal", "Ctrl+Shift+T"),
        ("cycle-mode", "Ctrl+Alt+M"),
        ("mode-canvas", "Ctrl+Alt+C"),
        ("mode-mosaico", "Ctrl+Alt+G"),
        ("mode-colmeia", "Ctrl+Alt+H"),
        ("pin-focused", "Ctrl+Alt+P"),
        ("unpin-focused", "Ctrl+Alt+U"),
        ("focus-1", "Ctrl+Alt+1"),
        ("next-floor", "Ctrl+Alt+PageDown"),
        ("prev-floor", "Ctrl+Alt+PageUp"),
        ("settings", "Ctrl+,"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect()
}

impl Default for State {
    fn default() -> State {
        let ws = Workspace::new("Pessoal", &crate::paths::pretty(&crate::paths::home_dir()));
        State {
            version: STATE_VERSION,
            active_workspace: ws.id.clone(),
            workspaces: vec![ws],
            presets: default_presets(),
            roles: Vec::new(),
            shortcuts: default_shortcuts(),
            theme: "dark".into(),
            stats_log: false,
            default_size_mosaico: "1x1".into(),
            default_size_colmeia: "normal".into(),
        }
    }
}

impl State {
    /// Completa campos que faltam em arquivos antigos.
    pub fn normalize(&mut self) {
        if self.workspaces.is_empty() {
            *self = State { presets: std::mem::take(&mut self.presets), roles: std::mem::take(&mut self.roles), ..State::default() };
        }
        if self.presets.is_empty() {
            self.presets = default_presets();
        }
        for (k, v) in default_shortcuts() {
            self.shortcuts.entry(k).or_insert(v);
        }
        if self.theme.is_empty() {
            self.theme = "dark".into();
        }
        if !SIZES_MOSAICO.contains(&self.default_size_mosaico.as_str()) {
            self.default_size_mosaico = "1x1".into();
        }
        if !SIZES_COLMEIA.contains(&self.default_size_colmeia.as_str()) {
            self.default_size_colmeia = "normal".into();
        }
        if !self.workspaces.iter().any(|w| w.id == self.active_workspace) {
            self.active_workspace = self.workspaces[0].id.clone();
        }
        for ws in &mut self.workspaces {
            if ws.floors.is_empty() {
                ws.floors.push(Floor { dir: ws.dir.clone(), ..Floor::default() });
            }
            if !ws.floors.iter().any(|f| f.id == ws.active_floor) {
                ws.active_floor = ws.floors[0].id.clone();
            }
            for f in &mut ws.floors {
                if f.dir.is_empty() {
                    f.dir = ws.dir.clone();
                }
                for t in &mut f.terminals {
                    if !SIZES_MOSAICO.contains(&t.size_mosaico.as_str()) {
                        t.size_mosaico = "1x1".into();
                    }
                    if !SIZES_COLMEIA.contains(&t.size_colmeia.as_str()) {
                        t.size_colmeia = "normal".into();
                    }
                }
            }
        }
        self.version = STATE_VERSION;
    }

    pub fn ws_index(&self, name_or_id: &str) -> Option<usize> {
        let n = name_or_id.trim();
        self.workspaces.iter().position(|w| w.id == n || w.name.eq_ignore_ascii_case(n))
    }
    pub fn active_ws_index(&self) -> usize {
        self.ws_index(&self.active_workspace.clone()).unwrap_or(0)
    }

    pub fn find_terminal(&self, id: &str) -> Option<NodeRef> {
        for (wi, ws) in self.workspaces.iter().enumerate() {
            for (fi, f) in ws.floors.iter().enumerate() {
                if let Some(ti) = f.terminals.iter().position(|t| t.id == id) {
                    return Some(NodeRef { ws: wi, floor: fi, index: ti, kind: NodeKind::Terminal, id: id.into() });
                }
            }
        }
        None
    }

    pub fn terminal(&self, r: &NodeRef) -> &Terminal {
        &self.workspaces[r.ws].floors[r.floor].terminals[r.index]
    }
    pub fn terminal_mut(&mut self, r: &NodeRef) -> &mut Terminal {
        &mut self.workspaces[r.ws].floors[r.floor].terminals[r.index]
    }

    /// Acha um nó pelo nome. Aceita `Nome @ Workspace`. Sem workspace no nome,
    /// procura primeiro em `prefer_ws` e depois nos outros.
    pub fn find_node(&self, name: &str, prefer_ws: Option<usize>) -> Option<NodeRef> {
        let (name, ws_name) = match name.rsplit_once(" @ ") {
            Some((n, w)) => (n.trim(), Some(w.trim())),
            None => (name.trim(), None),
        };
        let mut order: Vec<usize> = (0..self.workspaces.len()).collect();
        if let Some(w) = ws_name {
            order = self.ws_index(w).into_iter().collect();
        } else if let Some(p) = prefer_ws {
            order.retain(|i| *i != p);
            order.insert(0, p);
        }
        for wi in order {
            let ws = &self.workspaces[wi];
            for (fi, f) in ws.floors.iter().enumerate() {
                let found = f
                    .terminals
                    .iter()
                    .position(|t| t.name == name || t.id == name)
                    .map(|i| (i, NodeKind::Terminal, f.terminals[i].id.clone()))
                    .or_else(|| {
                        f.notes.iter().position(|n| n.name == name || n.id == name).map(|i| (i, NodeKind::Note, f.notes[i].id.clone()))
                    })
                    .or_else(|| {
                        f.portals.iter().position(|p| p.name == name || p.id == name).map(|i| (i, NodeKind::Portal, f.portals[i].id.clone()))
                    })
                    .or_else(|| f.filetrees.iter().position(|t| t.id == name).map(|i| (i, NodeKind::FileTree, f.filetrees[i].id.clone())));
                if let Some((index, kind, id)) = found {
                    return Some(NodeRef { ws: wi, floor: fi, index, kind, id });
                }
            }
        }
        None
    }

    pub fn find_node_by_id(&self, id: &str) -> Option<NodeRef> {
        for (wi, ws) in self.workspaces.iter().enumerate() {
            for (fi, f) in ws.floors.iter().enumerate() {
                let found = f
                    .terminals
                    .iter()
                    .position(|t| t.id == id)
                    .map(|i| (i, NodeKind::Terminal))
                    .or_else(|| f.notes.iter().position(|n| n.id == id).map(|i| (i, NodeKind::Note)))
                    .or_else(|| f.portals.iter().position(|p| p.id == id).map(|i| (i, NodeKind::Portal)))
                    .or_else(|| f.filetrees.iter().position(|t| t.id == id).map(|i| (i, NodeKind::FileTree)));
                if let Some((index, kind)) = found {
                    return Some(NodeRef { ws: wi, floor: fi, index, kind, id: id.into() });
                }
            }
        }
        None
    }

    pub fn node_name(&self, r: &NodeRef) -> String {
        let f = &self.workspaces[r.ws].floors[r.floor];
        match r.kind {
            NodeKind::Terminal => f.terminals[r.index].name.clone(),
            NodeKind::Note => f.notes[r.index].name.clone(),
            NodeKind::Portal => f.portals[r.index].name.clone(),
            NodeKind::FileTree => f.filetrees[r.index].dir.clone(),
        }
    }

    /// Nome como outro terminal enxerga: com `@ Workspace` quando está em outro.
    pub fn display_name(&self, r: &NodeRef, from_ws: usize) -> String {
        let name = self.node_name(r);
        if r.ws == from_ws {
            name
        } else {
            format!("{name} @ {}", self.workspaces[r.ws].name)
        }
    }

    /// Conexões são guardadas no andar de cada ponta; agentes podem se ligar entre
    /// andares e workspaces. Devolve os ids ligados a `id` em qualquer lugar.
    pub fn connections_of(&self, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        for ws in &self.workspaces {
            for f in &ws.floors {
                for other in f.connected(id) {
                    if !out.contains(&other) {
                        out.push(other);
                    }
                }
            }
        }
        out
    }

    pub fn is_connected(&self, a: &str, b: &str) -> bool {
        self.workspaces.iter().flat_map(|w| &w.floors).any(|f| f.is_connected(a, b))
    }

    /// Liga dois nós. A conexão fica no andar do primeiro.
    pub fn connect(&mut self, a: &NodeRef, b: &NodeRef) -> bool {
        if self.is_connected(&a.id, &b.id) {
            return false;
        }
        self.workspaces[a.ws].floors[a.floor].connect(&a.id, &b.id)
    }

    pub fn disconnect_everywhere(&mut self, id: &str) {
        for ws in &mut self.workspaces {
            for f in &mut ws.floors {
                f.disconnect_node(id);
            }
        }
    }

    pub fn role(&self, name_or_id: &str, ws_id: Option<&str>) -> Option<&Role> {
        let n = name_or_id.trim();
        // papel do workspace ganha do global com o mesmo nome
        self.roles
            .iter()
            .filter(|r| r.id == n || r.name.eq_ignore_ascii_case(n))
            .filter(|r| r.workspace.is_none() || r.workspace.as_deref() == ws_id)
            .max_by_key(|r| r.workspace.is_some())
    }

    pub fn preset(&self, name: &str) -> Option<&Preset> {
        self.presets.iter().find(|p| p.name.eq_ignore_ascii_case(name.trim()))
    }
}

/// Primeira linha não vazia sem `#` vira o nome da nota.
pub fn note_name_from(content: &str) -> String {
    let line = content
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .unwrap_or("Nota");
    line.chars().take(48).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floor_with(n: usize) -> Floor {
        let mut f = Floor::default();
        for i in 0..n {
            f.terminals.push(Terminal { name: format!("T{i}"), order: i as i64, ..Terminal::default() });
        }
        f
    }

    #[test]
    fn pin_moves_previous_back_to_grid() {
        let mut f = floor_with(3);
        let (a, b) = (f.terminals[0].id.clone(), f.terminals[1].id.clone());
        f.pin(&a, 1).unwrap();
        f.pin(&b, 1).unwrap();
        assert_eq!(f.terminals[0].pinned, None);
        assert_eq!(f.terminals[1].pinned, Some(1));
        assert_eq!(f.ordered()[0].id, b);
    }

    #[test]
    fn swap_exchanges_order_and_pin() {
        let mut f = floor_with(3);
        let (a, c) = (f.terminals[0].id.clone(), f.terminals[2].id.clone());
        f.pin(&a, 1).unwrap();
        f.swap(&a, &c).unwrap();
        assert_eq!(f.terminals[2].pinned, Some(1));
        assert_eq!(f.terminals[0].pinned, None);
        assert_eq!(f.terminals[0].order, 2);
    }

    #[test]
    fn unique_names_get_suffix() {
        let mut ws = Workspace::new("W", "/tmp");
        ws.floors[0].terminals.push(Terminal { name: "Revisor".into(), ..Terminal::default() });
        assert_eq!(ws.unique_name("Revisor"), "Revisor (2)");
        assert_eq!(ws.unique_name("Outro"), "Outro");
    }

    #[test]
    fn find_node_with_workspace_suffix() {
        let mut s = State::default();
        let mut other = Workspace::new("Frontend", "/tmp");
        other.floors[0].terminals.push(Terminal { name: "Hawk".into(), ..Terminal::default() });
        s.workspaces.push(other);
        let r = s.find_node("Hawk @ Frontend", Some(0)).unwrap();
        assert_eq!(r.ws, 1);
        assert_eq!(s.display_name(&r, 0), "Hawk @ Frontend");
        assert!(s.find_node("Hawk @ Pessoal", None).is_none());
    }

    #[test]
    fn workspace_role_wins_over_global() {
        let mut s = State::default();
        s.roles.push(Role { id: "g".into(), name: "Revisor".into(), prompt: "global".into(), ..Role::default() });
        s.roles.push(Role { id: "w".into(), name: "Revisor".into(), prompt: "local".into(), workspace: Some("ws1".into()), ..Role::default() });
        assert_eq!(s.role("Revisor", Some("ws1")).unwrap().prompt, "local");
        assert_eq!(s.role("Revisor", Some("ws2")).unwrap().prompt, "global");
    }

    #[test]
    fn ground_aliases() {
        let ws = Workspace::new("W", "/tmp");
        assert!(ws.floor("Ground").is_some());
        assert!(ws.floor("térreo").is_some());
    }
}
