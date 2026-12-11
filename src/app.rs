//! Application state and the messages that change it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::api::{
    Api, Configs, Connection, LogLine, Proxy, ProxyProvider, Rule, RuleProvider, Snapshot, Traffic,
    Version,
};
use crate::core::{Binary, Status, Supervisor};
use crate::i18n::t;
use crate::live::Control;
use crate::others::{OtherCore, Ours, Place, Risk};
use crate::paths::Paths;
use crate::platform::{Kind, NetInfo};
use crate::profiles::Index;
use crate::settings::{ColorMode, Settings};
use crate::theme::{self, Palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Dash,
    Proxies,
    Profiles,
    Conns,
    Logs,
    Rules,
}

impl Screen {
    /// The order users see and press (1 to 6).
    pub const ALL: [Screen; 6] = [
        Screen::Dash,
        Screen::Proxies,
        Screen::Profiles,
        Screen::Conns,
        Screen::Logs,
        Screen::Rules,
    ];

    pub fn key(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0) + 1
    }

    pub fn name_id(self, long: bool) -> &'static str {
        match (self, long) {
            (Screen::Dash, true) => "dashboard",
            (Screen::Dash, false) => "dashboard-short",
            (Screen::Proxies, true) => "proxies",
            (Screen::Proxies, false) => "proxy-short",
            (Screen::Profiles, true) => "profiles",
            (Screen::Profiles, false) => "profiles-short",
            (Screen::Conns, true) => "connections",
            (Screen::Conns, false) => "connections-short",
            (Screen::Logs, _) => "logs",
            (Screen::Rules, _) => "rules",
        }
    }

    /// Screens that show data only a running core can give.
    pub fn needs_core(self) -> bool {
        matches!(
            self,
            Screen::Proxies | Screen::Conns | Screen::Logs | Screen::Rules
        )
    }
}

#[derive(Debug, Clone)]
pub enum Pending {
    StopCore,
    /// Update clashtop to this release.
    Update(crate::update::Release),
    CloseAll,
    DeleteProfile(String),
}

#[derive(Debug, Clone)]
pub struct Confirm {
    pub text: String,
    pub note: Option<String>,
    pub action: Pending,
}

#[derive(Debug, Clone)]
pub enum Popup {
    Mode(usize),
    Help,
    Settings,
    Cap,
    Confirm(Confirm),
}

/// What a click on a drawn area does. Drawing registers these (see
/// [`Hit`]); `keys::on_click` runs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// The same as pressing the key.
    Key(crossterm::event::KeyCode),
    Screen(Screen),
    /// Proxies: a group in the left panel.
    Group(usize),
    /// Proxies: a node of the current group; a second click selects it.
    Node(usize),
    /// Dashboard: a group on the proxy groups card, opened on Proxies.
    OpenGroup(usize),
    Conn(usize),
    /// Profiles: a second click uses it.
    Profile(usize),
    Rule(usize),
    Provider(usize),
    LogLevel(u8),
    /// The mode popup's entries.
    Mode(usize),
    /// Settings: a section tab, by category.
    SettingsTab(usize),
    /// Settings: an entry, by its index in `DEFS`.
    Setting(usize),
    /// Settings: the `◀` (-1) or `▶` (1) arrow of a choice.
    SettingStep(usize, i8),
    /// Settings: the `↵` mark of a text field, or an action's button.
    SettingRun(usize),
    /// Inside a popup but on nothing: keeps it open.
    Inside,
}

/// A clickable rectangle, from the last frame drawn.
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub click: Click,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputFor {
    Filter(Screen),
    AddProfile,
}

#[derive(Debug, Clone)]
pub struct Input {
    pub for_: InputFor,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub text: String,
    pub err: bool,
    pub until: Instant,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub t: i64,
    /// 0 debug, 1 info, 2 warning, 3 error
    pub level: u8,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ConnRow {
    pub c: Connection,
    pub down: f64,
    pub up: f64,
    pub start_ms: i64,
}

#[derive(Debug, Clone)]
pub struct CoreInfo {
    pub bin: Option<Binary>,
    pub version: Option<String>,
    pub sup: Supervisor,
    pub status: Status,
    pub cap_proc: Option<bool>,
    pub cap_file: Option<bool>,
    /// When the binary last changed, so a replaced file's version is read again.
    pub modified: Option<std::time::SystemTime>,
}

/// clashtop's own latest release, looked up when the settings window opens.
#[derive(Debug, Clone, Default)]
pub struct UpdateInfo {
    pub latest: Option<crate::update::Release>,
    pub err: Option<String>,
}

/// Passed to the clashtop an in-app update started.
#[derive(Debug, Clone)]
pub struct AfterUpdate {
    pub from: String,
    pub note: crate::update::CapNote,
}

#[derive(Debug, Default)]
pub struct PxState {
    pub g: usize,
    pub n: usize,
    pub nodes_focus: bool,
    pub filter: String,
    pub testing: Option<String>,
}

#[derive(Debug, Default)]
pub struct CnState {
    pub sel: usize,
    pub sort: usize,
    pub paused: bool,
    pub filter: String,
}

#[derive(Debug, Default)]
pub struct LgState {
    pub level: u8,
    pub paused: bool,
    pub scroll: usize,
    pub filter: String,
}

#[derive(Debug, Default)]
pub struct PfState {
    pub sel: usize,
}

#[derive(Debug, Default)]
pub struct RlState {
    pub sel: usize,
    pub psel: usize,
    pub providers_focus: bool,
    pub filter: String,
}

#[derive(Debug, Default)]
pub struct Edit {
    pub text: String,
    /// Cursor position in characters.
    pub cur: usize,
}

#[derive(Debug, Default)]
pub struct StState {
    /// Index into settings::DEFS.
    pub i: usize,
    pub edit: Option<Edit>,
}

/// Something that needs the terminal for itself: the TUI steps aside while it runs.
#[derive(Debug, Clone)]
pub enum External {
    Editor { file: PathBuf, then: AfterEdit },
    Setcap(PathBuf),
}

#[derive(Debug, Clone)]
pub enum AfterEdit {
    Overrides(String),
    Rules(String),
    Settings,
}

pub enum Msg {
    Online(Version),
    Offline(String),
    Traffic(Traffic),
    Memory(u64),
    Log(LogLine),
    Proxies(HashMap<String, Proxy>),
    Snapshot(Snapshot),
    Configs(Configs),
    Rules(Vec<Rule>),
    RuleProviders(Vec<RuleProvider>),
    ProxyProviders(Vec<ProxyProvider>),
    Toast(String, bool),
    Done(String),
    Core(Box<CoreInfo>),
    Latest(Result<crate::update::Release, String>),
    GroupTested(String),
    /// A profile download finished: (name, the URL when it is a new profile, result).
    Fetched(
        String,
        Option<String>,
        Result<crate::profiles::Fetched, String>,
    ),
    /// TUN preflight came back: Ok(true) can switch, Ok(false) needs the capability.
    TunPreflight(Result<bool, String>),
    TunApplied(bool, Result<bool, String>),
    /// An in-app update's files are in place, or it failed.
    Updated(Result<crate::update::Installed, String>),
    /// The core has restarted on the new files: relaunch clashtop.
    Relaunch(crate::update::Installed),
    CoreActed,
    Net(Box<NetInfo>),
    /// Other cores found in one place; replaces that place's list.
    Others(Place, Vec<OtherCore>),
}

pub const HIST: usize = 600;
pub const SORTS: [(&str, &str); 5] = [
    ("down", "down-speed"),
    ("up", "up-speed"),
    ("total", "total"),
    ("age", "age"),
    ("host", "host"),
];

pub struct App {
    pub paths: Paths,
    pub settings: Settings,
    pub pal: Palette,
    pub tx: mpsc::UnboundedSender<Msg>,
    pub ctl: Control,
    pub api: Api,
    tasks: Vec<JoinHandle<()>>,

    pub online: bool,
    pub ever_online: bool,
    pub offline_reason: String,
    pub version: String,
    pub configs: Option<Configs>,
    pub proxies: HashMap<String, Proxy>,
    pub groups: Vec<String>,
    pub conns: Vec<ConnRow>,
    /// Recent (time, down, up) samples per connection, for windowed speeds.
    prev: HashMap<String, VecDeque<(Instant, u64, u64)>>,
    pub host_totals: HashMap<String, u64>,
    pub group_traffic: HashMap<String, u64>,
    pub traffic: Traffic,
    pub hist_up: VecDeque<f64>,
    pub hist_down: VecDeque<f64>,
    pub peak_up: f64,
    pub peak_down: f64,
    pub memory: u64,
    pub logs: VecDeque<LogEntry>,
    pub rules: Vec<Rule>,
    pub rule_providers: Vec<RuleProvider>,
    pub proxy_providers: Vec<ProxyProvider>,

    pub screen: Screen,
    pub popup: Option<Popup>,
    pub input: Option<Input>,
    pub toast: Option<Toast>,
    pub px: PxState,
    pub cn: CnState,
    pub lg: LgState,
    pub pf: PfState,
    pub rl: RlState,
    pub st: StState,
    pub busy: HashSet<String>,

    pub core: CoreInfo,
    pub update: UpdateInfo,
    /// Set once an update is installed: the event loop exits and starts the new clashtop.
    pub relaunch: Option<crate::update::Installed>,
    /// Click targets of the last frame; later ones are drawn on top.
    pub hits: Vec<Hit>,
    pub platform: Kind,
    pub net: NetInfo,
    pub profiles: Index,
    pub profile_warnings: Vec<String>,
    pub tun_failed: bool,

    /// Other mihomo/Clash cores, found from outside and never contacted.
    pub others: Vec<OtherCore>,
    /// The ones already warned about, so a toast shows once per new core.
    others_seen: HashSet<(Place, u32)>,
    last_windows_check: Option<Instant>,

    pub quit: bool,
    pub external: Option<External>,
    pub started: Instant,
    last_core_check: Instant,
    last_profile_check: Instant,
}

pub fn palette(s: &Settings) -> Palette {
    let truecolor = match s.v.colors {
        ColorMode::Auto => theme::env_truecolor(),
        ColorMode::True => true,
        ColorMode::Ansi256 => false,
    };
    Palette {
        t: theme::by_name(&s.v.theme),
        truecolor,
    }
}

impl App {
    pub fn new(paths: Paths, tx: mpsc::UnboundedSender<Msg>) -> App {
        let settings = Settings::load(&paths.settings());
        crate::i18n::set_language(&settings.v.language);
        let pal = palette(&settings);
        let api = Api::new(&settings.v.controller, &settings.v.secret);
        let ctl = Control::new(settings.v.refresh_ms);
        let platform = crate::platform::detect(&settings.v.platform);
        let net = crate::platform::gather(platform);
        let profiles = Index::load(&paths);
        let bin = crate::core::locate(settings.v.core_path.as_deref());
        let core = CoreInfo {
            version: None,
            bin,
            sup: Supervisor::Background,
            status: Status::default(),
            cap_proc: None,
            cap_file: None,
            modified: None,
        };
        let mut app = App {
            paths,
            settings,
            pal,
            tx,
            ctl,
            api,
            tasks: vec![],
            online: false,
            ever_online: false,
            offline_reason: String::new(),
            version: String::new(),
            configs: None,
            proxies: HashMap::new(),
            groups: vec![],
            conns: vec![],
            prev: HashMap::new(),
            host_totals: HashMap::new(),
            group_traffic: HashMap::new(),
            traffic: Traffic::default(),
            hist_up: VecDeque::with_capacity(HIST),
            hist_down: VecDeque::with_capacity(HIST),
            peak_up: 0.0,
            peak_down: 0.0,
            memory: 0,
            logs: VecDeque::new(),
            rules: vec![],
            rule_providers: vec![],
            proxy_providers: vec![],
            screen: Screen::Dash,
            popup: None,
            input: None,
            toast: None,
            px: PxState {
                nodes_focus: true,
                ..Default::default()
            },
            cn: CnState::default(),
            lg: LgState {
                level: 1,
                ..Default::default()
            },
            pf: PfState::default(),
            rl: RlState::default(),
            st: StState::default(),
            busy: HashSet::new(),
            core,
            update: UpdateInfo::default(),
            relaunch: None,
            hits: Vec::new(),
            platform,
            net,
            profiles,
            profile_warnings: vec![],
            tun_failed: false,
            others: vec![],
            others_seen: HashSet::new(),
            last_windows_check: None,
            quit: false,
            external: None,
            started: Instant::now(),
            last_core_check: Instant::now() - Duration::from_secs(60),
            last_profile_check: Instant::now(),
        };
        if let Some(i) = app
            .profiles
            .active
            .as_ref()
            .and_then(|a| app.profiles.profiles.iter().position(|p| &p.name == a))
        {
            app.pf.sel = i;
        }
        let _ = crate::confgen::write_proxy_env(&app.paths, &app.settings.v);
        if app.settings.broken.is_some() {
            app.toast(t("settings-toml-has-an-error"), true);
        }
        app.restart_live();
        app.check_core();
        app
    }

    /// (Re)starts the live-data tasks, after the controller address or secret changed.
    pub fn restart_live(&mut self) {
        for h in self.tasks.drain(..) {
            h.abort();
        }
        self.api = Api::new(&self.settings.v.controller, &self.settings.v.secret);
        self.ctl
            .online
            .store(false, std::sync::atomic::Ordering::Relaxed);
        self.tasks = crate::live::spawn(self.api.clone(), self.tx.clone(), self.ctl.clone());
    }

    /// A toast stays up longer the more there is to read.
    pub fn toast(&mut self, text: impl Into<String>, err: bool) {
        let text = text.into();
        let ms = (1200 + 45 * crate::text::width(&text) as u64).max(if err { 5000 } else { 3200 });
        self.toast = Some(Toast {
            text,
            err,
            until: Instant::now() + Duration::from_millis(ms),
        });
    }

    // ───────────── other cores ─────────────

    /// clashtop's own ports and network, which decide what another core means.
    pub fn ours(&self) -> Ours {
        let api = crate::live::controller_port(&self.settings.v.controller).unwrap_or(9090);
        Ours {
            ports: [self.settings.v.port, api],
            mirrored: self.net.wsl_mirrored,
            tun_on: self.tun_on(),
            wsl: self.platform == Kind::Wsl,
        }
    }

    /// The other core that matters most, with what it means.
    pub fn worst_other(&self) -> Option<(&OtherCore, Risk)> {
        let ours = self.ours();
        crate::others::worst(&self.others, &ours).map(|o| (o, o.risk(&ours)))
    }

    /// Ports of clashtop's that another core holds.
    pub fn taken_by_others(&self) -> Vec<u16> {
        let ours = self.ours();
        let mut v: Vec<u16> = self.others.iter().flat_map(|o| o.taken(&ours)).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Shows the warning about the other core that matters most. False if
    /// there is none.
    pub fn warn_other(&mut self) -> bool {
        let ours = self.ours();
        let Some((o, risk)) = self.worst_other() else {
            return false;
        };
        let text = o.message(&ours);
        self.toast(text, matches!(risk, Risk::Ports(_)));
        true
    }

    fn on_others(&mut self, place: Place, found: Vec<OtherCore>) {
        self.others.retain(|o| o.place != place);
        self.others.extend(found);
        let ours = self.ours();
        // a toast for the newly found core that matters most
        let new: Vec<OtherCore> = self
            .others
            .iter()
            .filter(|o| o.place == place && !self.others_seen.contains(&(o.place, o.pid)))
            .cloned()
            .collect();
        self.others_seen.retain(|k| k.0 != place);
        self.others_seen.extend(
            self.others
                .iter()
                .filter(|o| o.place == place)
                .map(|o| (o.place, o.pid)),
        );
        if let Some(o) = crate::others::worst(&new, &ours) {
            // a lesser core doesn't replace a warning that is still showing
            let worst = self.worst_other().map(|(w, _)| (w.place, w.pid)) == Some((o.place, o.pid));
            if worst || self.toast.is_none() {
                self.toast(o.message(&ours), matches!(o.risk(&ours), Risk::Ports(_)));
            }
        }
    }

    /// Looks for cores on Windows through WSL interop, at most every 15 s:
    /// each look runs three Windows programs.
    fn check_windows_cores(&mut self) {
        if self.platform != Kind::Wsl || self.is_busy("windows-cores") {
            return;
        }
        if self
            .last_windows_check
            .is_some_and(|t| t.elapsed() < Duration::from_secs(15))
        {
            return;
        }
        self.last_windows_check = Some(Instant::now());
        self.busy.insert("windows-cores".into());
        let tx = self.tx.clone();
        tokio::task::spawn_blocking(move || {
            let _ = tx.send(Msg::Others(Place::Windows, crate::others::find_windows()));
            let _ = tx.send(Msg::Done("windows-cores".into()));
        });
    }

    pub fn is_busy(&self, k: &str) -> bool {
        self.busy.contains(k)
    }

    pub fn mode(&self) -> String {
        self.configs
            .as_ref()
            .map(|c| c.mode.to_lowercase())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| self.settings.v.mode.clone())
    }

    /// The name of mihomo's own TUN device, which isn't someone else's TUN.
    pub fn own_tun_device(&self) -> String {
        self.configs
            .as_ref()
            .map(|c| c.tun.device.clone())
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| "Meta".into())
    }

    pub fn tun_on(&self) -> bool {
        self.online && self.configs.as_ref().is_some_and(|c| c.tun.enable)
    }

    pub fn active_profile(&self) -> Option<String> {
        self.profiles.active.clone()
    }

    // ───────────── derived data ─────────────

    /// Delay of a node, or of the node a group currently uses.
    pub fn delay_of(&self, name: &str) -> Option<u32> {
        let mut cur = name;
        for _ in 0..8 {
            let p = self.proxies.get(cur)?;
            match (&p.now, p.is_group()) {
                (Some(now), true) if !now.is_empty() => cur = now,
                _ => return p.last_delay(),
            }
        }
        None
    }

    /// Group → … → node, following each group's current choice.
    pub fn path_of(&self, start: &str) -> Vec<String> {
        let mut out = vec![start.to_string()];
        let mut cur = start.to_string();
        for _ in 0..8 {
            match self
                .proxies
                .get(&cur)
                .and_then(|p| p.now.clone())
                .filter(|n| !n.is_empty())
            {
                Some(n) if !out.contains(&n) => {
                    out.push(n.clone());
                    cur = n;
                }
                _ => break,
            }
        }
        out
    }

    /// The policy of the final MATCH rule: where traffic goes by default in rule mode.
    pub fn match_policy(&self) -> Option<String> {
        self.rules
            .iter()
            .rev()
            .find(|r| r.kind.eq_ignore_ascii_case("match"))
            .map(|r| r.proxy.clone())
    }

    fn order_groups(&mut self) {
        let p = &self.proxies;
        let visible =
            |n: &str| p.get(n).is_some_and(|x| x.is_group() && !x.hidden) && n != "GLOBAL";
        let mut out: Vec<String> = vec![];
        if let Some(g) = p.get("GLOBAL") {
            for n in g.all.iter().flatten() {
                if visible(n) && !out.contains(n) {
                    out.push(n.clone());
                }
            }
        }
        let mut rest: Vec<String> = p
            .keys()
            .filter(|n| visible(n) && !out.contains(n))
            .cloned()
            .collect();
        rest.sort();
        out.extend(rest);
        if p.contains_key("GLOBAL") {
            out.push("GLOBAL".into());
        }
        self.groups = out;
    }

    /// Visible connections after the filter, sorted.
    pub fn conn_list(&self) -> Vec<&ConnRow> {
        let f = self.cn.filter.to_lowercase();
        let mut v: Vec<&ConnRow> = self
            .conns
            .iter()
            .filter(|r| {
                f.is_empty() || {
                    let c = &r.c;
                    let hay = format!(
                        "{} {} {} {}",
                        c.host(),
                        c.metadata.process,
                        c.rule_text(),
                        c.chains.join(" ")
                    );
                    crate::text::plain(&hay).to_lowercase().contains(&f)
                }
            })
            .collect();
        match SORTS[self.cn.sort].0 {
            "down" => v.sort_by(|a, b| b.down.total_cmp(&a.down).then(a.c.id.cmp(&b.c.id))),
            "up" => v.sort_by(|a, b| b.up.total_cmp(&a.up).then(a.c.id.cmp(&b.c.id))),
            "total" => v.sort_by_key(|r| std::cmp::Reverse(r.c.download + r.c.upload)),
            "age" => v.sort_by_key(|r| r.start_ms),
            _ => v.sort_by(|a, b| a.c.host().cmp(b.c.host())),
        }
        v
    }

    pub fn log_list(&self) -> Vec<&LogEntry> {
        let f = self.lg.filter.to_lowercase();
        self.logs
            .iter()
            .filter(|l| {
                l.level >= self.lg.level && (f.is_empty() || l.text.to_lowercase().contains(&f))
            })
            .collect()
    }

    /// Members of a group as the Proxies screen lists them.
    pub fn group_items(&self, group: &str) -> Vec<String> {
        let Some(g) = self.proxies.get(group) else {
            return vec![];
        };
        let f = self.px.filter.to_lowercase();
        let mut items: Vec<String> = g
            .all
            .iter()
            .flatten()
            .filter(|n| f.is_empty() || crate::text::plain(n).to_lowercase().contains(&f))
            .cloned()
            .collect();
        use crate::settings::NodeSort;
        let is_node = |n: &String| {
            self.proxies
                .get(n)
                .is_some_and(|p| !p.is_group() && p.kind != "Direct" && p.kind != "Reject")
        };
        match self.settings.v.nodes_sort {
            NodeSort::Subscription => {}
            sort => {
                let (head, mut nodes): (Vec<String>, Vec<String>) =
                    items.into_iter().partition(|n| !is_node(n));
                let key = |n: &String| match self.delay_of(n) {
                    Some(d) if d > 0 => d as u64,
                    Some(_) => 1_000_000,
                    None => 2_000_000,
                };
                if sort == NodeSort::Delay {
                    nodes.sort_by_key(key);
                } else {
                    nodes.sort_by_key(|n| crate::text::plain(n).to_lowercase());
                }
                items = head;
                items.extend(nodes);
            }
        }
        items
    }

    // ───────────── messages ─────────────

    pub fn on_msg(&mut self, m: Msg) {
        match m {
            Msg::Online(v) => {
                let was = self.online;
                self.online = true;
                self.ever_online = true;
                self.version = v.version;
                if !was {
                    self.check_core();
                }
            }
            Msg::Offline(why) => {
                if self.online {
                    self.conns.clear();
                    self.prev.clear();
                }
                self.online = false;
                self.offline_reason = why;
                self.traffic = Traffic::default();
                self.memory = 0;
            }
            Msg::Traffic(tr) => self.traffic = tr,
            Msg::Memory(m) => self.memory = m,
            Msg::Log(l) => self.push_log(l),
            Msg::Proxies(p) => {
                self.proxies = p;
                self.order_groups();
                self.px.g = self.px.g.min(self.groups.len().saturating_sub(1));
            }
            Msg::Snapshot(s) => self.on_snapshot(s),
            Msg::Configs(c) => self.configs = Some(c),
            Msg::Rules(r) => self.rules = r,
            Msg::RuleProviders(r) => self.rule_providers = r,
            Msg::ProxyProviders(r) => self.proxy_providers = r,
            Msg::Toast(text, err) => self.toast(text, err),
            Msg::Done(k) => {
                self.busy.remove(&k);
            }
            Msg::Core(c) => {
                self.ctl.set_tracked(c.status.pid);
                self.core = *c;
            }
            Msg::Latest(r) => match r {
                Ok(rel) => {
                    self.update.latest = Some(rel);
                    self.update.err = None;
                }
                Err(e) => self.update.err = Some(e),
            },
            Msg::GroupTested(g) => {
                if self.px.testing.as_deref() == Some(g.as_str()) {
                    self.px.testing = None;
                }
                self.ctl.poke.notify_one();
            }
            Msg::Fetched(name, new, r) => self.on_fetched(name, new, r),
            Msg::TunPreflight(r) => self.on_tun_preflight(r),
            Msg::TunApplied(want, r) => self.on_tun_applied(want, r),
            Msg::Updated(r) => crate::actions::on_updated(self, r),
            Msg::Relaunch(i) => self.relaunch = Some(i),
            Msg::Net(n) => self.net = *n,
            Msg::Others(place, found) => self.on_others(place, found),
            Msg::CoreActed => {
                self.check_core();
                self.ctl.poke.notify_one();
            }
        }
    }

    fn push_log(&mut self, l: LogLine) {
        let level = match l.level.as_str() {
            "debug" => 0,
            "info" => 1,
            "warning" | "warn" => 2,
            "error" | "fatal" => 3,
            _ => 1,
        };
        if level >= 3 && l.payload.contains("TUN") {
            self.tun_failed = true;
        }
        self.logs.push_back(LogEntry {
            t: crate::time::now_secs(),
            level,
            text: l.payload,
        });
        if self.logs.len() > 2000 {
            self.logs.pop_front();
        }
        if self.lg.scroll > 0 || self.lg.paused {
            self.lg.scroll += 1;
        }
    }

    fn on_snapshot(&mut self, s: Snapshot) {
        // mihomo's counters move in bursts, so speeds are measured over a few seconds
        const WINDOW: Duration = Duration::from_millis(3000);
        let now = Instant::now();
        let list = s.connections.unwrap_or_default();
        let mut next_prev = HashMap::with_capacity(list.len());
        let mut rows = Vec::with_capacity(list.len());
        for c in list {
            let is_new = !self.prev.contains_key(&c.id);
            if is_new {
                // first sight of a connection counts what it already moved
                *self.host_totals.entry(c.host().to_string()).or_default() += c.download + c.upload;
            }
            let mut hist = self.prev.remove(&c.id).unwrap_or_default();
            let (ld, lu) = hist
                .back()
                .map(|h| (h.1, h.2))
                .unwrap_or((c.download, c.upload));
            let (dd, du) = (c.download.saturating_sub(ld), c.upload.saturating_sub(lu));
            if dd + du > 0 {
                *self.host_totals.entry(c.host().to_string()).or_default() += dd + du;
                for n in &c.chains {
                    *self.group_traffic.entry(n.clone()).or_default() += dd + du;
                }
            }
            hist.push_back((now, c.download, c.upload));
            while hist.len() > 2
                && hist
                    .get(1)
                    .is_some_and(|h| now.duration_since(h.0) >= WINDOW)
            {
                hist.pop_front();
            }
            let (down, up) = match hist.front() {
                Some(&(t0, d0, u0)) if hist.len() > 1 => {
                    let dt = now.duration_since(t0).as_secs_f64().max(0.001);
                    (
                        (c.download.saturating_sub(d0)) as f64 / dt,
                        (c.upload.saturating_sub(u0)) as f64 / dt,
                    )
                }
                _ => (0.0, 0.0),
            };
            let start_ms = crate::time::parse_rfc3339(&c.start).unwrap_or_else(crate::time::now_ms);
            next_prev.insert(c.id.clone(), hist);
            rows.push(ConnRow {
                down,
                up,
                start_ms,
                c,
            });
        }
        self.prev = next_prev;
        if !self.cn.paused {
            self.conns = rows;
        }
        if self.host_totals.len() > 5000 {
            let mut v: Vec<_> = self.host_totals.drain().collect();
            v.sort_by_key(|e| std::cmp::Reverse(e.1));
            v.truncate(1000);
            self.host_totals = v.into_iter().collect();
        }
    }

    /// Called once per refresh step: one graph sample, timers.
    pub fn on_refresh(&mut self) {
        let (u, d) = if self.online {
            (self.traffic.up as f64, self.traffic.down as f64)
        } else {
            (0.0, 0.0)
        };
        self.hist_up.push_back(u);
        self.hist_down.push_back(d);
        while self.hist_up.len() > HIST {
            self.hist_up.pop_front();
            self.hist_down.pop_front();
        }
        self.peak_up = self.peak_up.max(u);
        self.peak_down = self.peak_down.max(d);
        if self
            .toast
            .as_ref()
            .is_some_and(|t| t.until < Instant::now())
        {
            self.toast = None;
        }
        if self.last_core_check.elapsed() > Duration::from_secs(5) {
            self.check_core();
        }
        self.check_windows_cores();
        if self.last_profile_check.elapsed() > Duration::from_secs(60) {
            self.last_profile_check = Instant::now();
            self.update_due_profiles();
        }
        self.ctl.want_rules.store(
            self.screen == Screen::Rules,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    /// Re-reads the core's state off the UI thread.
    pub fn check_core(&mut self) {
        self.last_core_check = Instant::now();
        let paths = self.paths.clone();
        let core_path = self.settings.v.core_path.clone();
        let platform = self.platform;
        let tx = self.tx.clone();
        let known = (
            self.core.bin.clone(),
            self.core.version.clone(),
            self.core.modified,
        );
        tokio::task::spawn_blocking(move || {
            let bin = crate::core::locate(core_path.as_deref());
            let modified = bin
                .as_ref()
                .and_then(|b| std::fs::metadata(&b.path).ok()?.modified().ok());
            let version = match (&bin, known) {
                // `mihomo -v` once per file, not every few seconds
                (Some(b), (Some(kb), Some(v), km)) if kb.path == b.path && km == modified => {
                    Some(v)
                }
                (Some(b), _) => crate::core::binary_version(&b.path),
                _ => None,
            };
            let sup = crate::core::supervisor();
            // with the file gone, a core started from it still counts as running
            let bundled = crate::core::bundled_path();
            let track = bin
                .as_ref()
                .map(|b| b.path.as_path())
                .or(bundled.as_deref());
            let status = crate::core::status(sup, &paths, track);
            let cap_proc = if crate::core::is_root() {
                Some(true)
            } else {
                status.pid.and_then(crate::core::proc_has_net_admin)
            };
            let cap_file = bin
                .as_ref()
                .and_then(|b| crate::core::file_has_net_admin(&b.path));
            let info = CoreInfo {
                bin,
                version,
                sup,
                status,
                cap_proc,
                cap_file,
                modified,
            };
            let tracked = info.status.pid;
            let _ = tx.send(Msg::Core(Box::new(info)));
            let _ = tx.send(Msg::Others(
                Place::Local,
                crate::others::find_local(tracked),
            ));
            // interfaces come and go (TUN, VPNs), so the network card is re-read too
            let _ = tx.send(Msg::Net(Box::new(crate::platform::gather(platform))));
        });
    }

    pub fn refresh_label(&self) -> String {
        self.settings.v.refresh_label()
    }

    /// Applies settings that take effect at once.
    pub fn apply_settings(&mut self, key: &str) {
        match key {
            "refresh" => self.ctl.refresh_ms.store(
                self.settings.v.refresh_ms,
                std::sync::atomic::Ordering::Relaxed,
            ),
            "theme" | "colors" => self.pal = palette(&self.settings),
            "language" => crate::i18n::set_language(&self.settings.v.language),
            "controller.address" | "controller.secret" => {
                self.regenerate(true);
                self.restart_live();
            }
            "proxy.port" | "proxy.bind" | "env.no_proxy" => {
                let _ = crate::confgen::write_proxy_env(&self.paths, &self.settings.v);
                self.regenerate(true);
            }
            _ => {}
        }
    }

    /// Writes a setting, reports what was written, and applies it.
    pub fn save_setting(&mut self, key: &str, literal: &str) -> bool {
        match self.settings.set(key, literal) {
            // the new value shows where it was changed; only a failure gets a toast
            Ok(_) => {
                self.apply_settings(key);
                true
            }
            Err(e) => {
                self.toast(e.to_string(), true);
                false
            }
        }
    }

    /// Writes run/config.yaml again, and reloads the core when asked and it runs.
    pub fn regenerate(&mut self, reload: bool) {
        let active = self.active_profile();
        match crate::confgen::generate(&self.paths, &self.settings.v, active.as_deref()) {
            Ok(r) => {
                self.profile_warnings = r.warnings;
                if reload && self.online {
                    let api = self.api.clone();
                    let path = self.paths.run_config().display().to_string();
                    let tx = self.tx.clone();
                    let ctl = self.ctl.clone();
                    tokio::spawn(async move {
                        if let Err(e) = api.reload(&path).await {
                            let _ = tx.send(Msg::Toast(format!("reload failed: {e}"), true));
                        }
                        ctl.poke.notify_one();
                    });
                }
            }
            Err(e) => self.toast(format!("{e:#}"), true),
        }
    }

    // implemented in actions.rs
    fn on_fetched(
        &mut self,
        name: String,
        new: Option<String>,
        r: Result<crate::profiles::Fetched, String>,
    ) {
        crate::actions::on_fetched(self, name, new, r)
    }
    fn on_tun_preflight(&mut self, r: Result<bool, String>) {
        crate::actions::on_tun_preflight(self, r)
    }
    fn on_tun_applied(&mut self, want: bool, r: Result<bool, String>) {
        crate::actions::on_tun_applied(self, want, r)
    }
    fn update_due_profiles(&mut self) {
        crate::actions::update_due_profiles(self)
    }
}
