//! Visor's client networking on `visor:channel` (`ClientNetworking`, `ClientPacketHandler`,
//! `VRClientPlayers`' bookkeeping, `VRServerSettings` as the client sees it).

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use horizon_protocol::packets::{configuration::CustomPayload, play::Serverbound as S};

use super::Game;
use super::visor_proto::{self as proto, PoseData, PoseElement, PoseHands, PoseTrackers, ToClient, ToServer};

/// `VRPlayer.DEFAULT_FULL_HEIGHT` / `DEFAULT_GUN_ANGLE`.
const DEFAULT_FULL_HEIGHT: f32 = 1.52;
const DEFAULT_GUN_ANGLE: f32 = 60.0;
/// `ModLoader.getModVersion("visor")`: the Visor release this port follows.
const VISOR_VERSION: &str = "0.6.1";
/// `deferStartTracking`: a start for a player not spawned yet waits this many ticks.
const PENDING_TICKS: u32 = 100;

/// `SupportedMovement` / `SupportedHeightMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Supported {
    First,
    Second,
    Both,
}

/// `VRServerSettings`, the parts a client reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ServerSettings {
    pub vr_only: bool,
    pub two_handed: bool,
    pub better_swinging: bool,
    pub roomscale_shield: bool,
    pub attacks_while_blocking: bool,
    pub room_crawling: bool,
    pub room_climbing: bool,
    /// `swingingRepairDelay` (ticks): not sent, the client keeps its default.
    pub swinging_repair_delay: u32,
    /// `supportedMovement`: `First` CONTROLLER, `Second` TELEPORT.
    pub movement: Supported,
    pub teleport_up: i32,
    pub teleport_down: i32,
    pub teleport_forward: i32,
    /// `supportedHeightMode`: `First` MATCH_MODEL, `Second` REAL_SIZE.
    pub height_mode: Supported,
    pub body_trackers: bool,
    pub hand_trackers: bool,
}

impl ServerSettings {
    /// `resetToDefaults`.
    const DEFAULTS: Self = Self {
        vr_only: false,
        two_handed: true,
        better_swinging: true,
        roomscale_shield: true,
        attacks_while_blocking: true,
        room_crawling: true,
        room_climbing: true,
        swinging_repair_delay: 400,
        movement: Supported::Both,
        teleport_up: 1,
        teleport_down: 4,
        teleport_forward: 16,
        height_mode: Supported::Both,
        body_trackers: true,
        hand_trackers: true,
    };

    /// `joinedDedicatedServer`: what a server without Visor allows, until its handshake says
    /// otherwise.
    const WITHOUT_VISOR: Self = Self {
        vr_only: false,
        two_handed: false,
        better_swinging: false,
        roomscale_shield: false,
        attacks_while_blocking: true,
        room_crawling: false,
        room_climbing: false,
        movement: Supported::First,
        height_mode: Supported::First,
        body_trackers: false,
        hand_trackers: false,
        ..Self::DEFAULTS
    };

    /// `ServerConfig.updateSettings`: the server's YAML (`key: value` lines).
    fn apply_yaml(&mut self, yaml: &str) {
        for line in yaml.lines() {
            let Some((key, value)) = line.split_once(':') else { continue };
            let value = value.trim().trim_matches(['"', '\'']);
            let flag = value.eq_ignore_ascii_case("true");
            let supported = || match value {
                "CONTROLLER" | "MATCH_MODEL" => Some(Supported::First),
                "TELEPORT" | "REAL_SIZE" => Some(Supported::Second),
                "BOTH" => Some(Supported::Both),
                _ => None,
            };
            match key.trim() {
                "vrOnly" => self.vr_only = flag,
                "twoHandedVR" => self.two_handed = flag,
                "betterSwinging" => self.better_swinging = flag,
                "roomscaleShieldBlocking" => self.roomscale_shield = flag,
                "attacksWhileBlocking" => self.attacks_while_blocking = flag,
                "roomCrawlingSupported" => self.room_crawling = flag,
                "roomClimbingSupported" => self.room_climbing = flag,
                "supportedMovement" => self.movement = supported().unwrap_or(self.movement),
                "supportedHeightMode" => self.height_mode = supported().unwrap_or(self.height_mode),
                "teleportUpLimit" => self.teleport_up = value.parse().unwrap_or(self.teleport_up),
                "teleportDownLimit" => self.teleport_down = value.parse().unwrap_or(self.teleport_down),
                "teleportForwardLimit" => self.teleport_forward = value.parse().unwrap_or(self.teleport_forward),
                "bodyTrackersSupported" => self.body_trackers = flag,
                "handTrackersSupported" => self.hand_trackers = flag,
                _ => {}
            }
        }
    }
}

/// `ServerSettingsFileStore`'s file: the settings of this player's own worlds.
fn world_file() -> std::path::PathBuf {
    horizon_client::logging::player_dir().join("config/visor/server_settings.yml")
}

/// `ServerSettingsFileStore.reloadIntoStatics`.
fn world_settings() -> ServerSettings {
    let mut s = ServerSettings::DEFAULTS;
    s.apply_yaml(&std::fs::read_to_string(world_file()).unwrap_or_default());
    s
}

/// The World page's option `k` (`WORLD_KEYS`) pressed, or all of them back to their defaults:
/// saved, and used at once by the player's own world.
pub(crate) fn press_world(k: Option<u8>) {
    let file = world_file();
    let written = match std::fs::read_to_string(&file) {
        Ok(yaml) => Ok(yaml),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
    .and_then(|yaml| {
        std::fs::create_dir_all(file.parent().expect("in a folder"))?;
        std::fs::write(&file, pressed_yaml(&yaml, k))
    });
    if let Err(e) = written {
        log::warn!("Visor: world settings not saved: {e}");
    }
    net().settings = world_settings();
}

/// `yaml` after the press; its other lines stay as they are.
fn pressed_yaml(yaml: &str, k: Option<u8>) -> String {
    let mut s = ServerSettings::DEFAULTS;
    if let Some(k) = k {
        s.apply_yaml(yaml);
        let next = |v: &mut Supported| {
            *v = match *v {
                Supported::First => Supported::Second,
                Supported::Second => Supported::Both,
                Supported::Both => Supported::First,
            }
        };
        match k {
            0 => s.two_handed ^= true,
            1 => s.better_swinging ^= true,
            2 => s.roomscale_shield ^= true,
            3 => s.attacks_while_blocking ^= true,
            4 => s.room_crawling ^= true,
            5 => s.room_climbing ^= true,
            6 => next(&mut s.movement),
            _ => next(&mut s.height_mode),
        }
    }
    let pick = |v: Supported, names: [&str; 3]| names[v as usize].to_owned();
    let values = [
        ("twoHandedVR", s.two_handed.to_string()),
        ("betterSwinging", s.better_swinging.to_string()),
        ("roomscaleShieldBlocking", s.roomscale_shield.to_string()),
        ("attacksWhileBlocking", s.attacks_while_blocking.to_string()),
        ("roomCrawlingSupported", s.room_crawling.to_string()),
        ("roomClimbingSupported", s.room_climbing.to_string()),
        ("supportedMovement", pick(s.movement, ["CONTROLLER", "TELEPORT", "BOTH"])),
        ("supportedHeightMode", pick(s.height_mode, ["MATCH_MODEL", "REAL_SIZE", "BOTH"])),
    ];
    let mut lines: Vec<String> = yaml
        .lines()
        .filter(|l| !l.split_once(':').is_some_and(|(key, _)| values.iter().any(|v| v.0 == key.trim())))
        .map(str::to_owned)
        .collect();
    lines.extend(values.map(|(key, value)| format!("{key}: {value}")));
    lines.join("\n") + "\n"
}

#[test]
fn vr_visor_world_options_are_kept() {
    let off = pressed_yaml("vrOnly: true\ntwoHandedVR: true\n", Some(0));
    let mut s = ServerSettings::DEFAULTS;
    s.apply_yaml(&off);
    assert_eq!(s, ServerSettings { vr_only: true, two_handed: false, ..ServerSettings::DEFAULTS });
    let moved = pressed_yaml(&off, Some(6));
    s.apply_yaml(&moved);
    assert!(!s.two_handed && s.movement == Supported::First);
    s.apply_yaml(&pressed_yaml(&moved, None));
    assert_eq!(s, ServerSettings { vr_only: true, ..ServerSettings::DEFAULTS });
}

/// `VRRemotePlayerImpl`'s received state: another Visor player.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RemoteVr {
    /// The last pose and the one before it (the tick's interpolation).
    pub pose: PoseData,
    pub prev_pose: PoseData,
    pub body_type: String,
    pub left_handed: bool,
    pub rotation_y: f32,
    pub world_scale: f32,
    pub full_height: f32,
    pub gun_angle: f32,
    pub overlay_focused: bool,
}

/// What was last sent (`ClientNetworking.*LastSent`).
#[derive(Clone, Debug, PartialEq)]
struct LastSent {
    height: f32,
    world_scale: f32,
    rotation_y: f32,
    left_handed: bool,
    active_main: bool,
    offhand_slot: i32,
    gun_angle: f32,
    body_type: Option<&'static str>,
    overlay_focused: bool,
}

impl Default for LastSent {
    /// `resetLastSent`.
    fn default() -> Self {
        Self {
            height: DEFAULT_FULL_HEIGHT,
            world_scale: 1.0,
            rotation_y: 0.0,
            left_handed: false,
            active_main: true,
            offhand_slot: -1,
            gun_angle: DEFAULT_GUN_ANGLE,
            body_type: None,
            overlay_focused: false,
        }
    }
}

struct VisorNet {
    /// `serverSupportsVisor`.
    supports: bool,
    settings: ServerSettings,
    last: LastSent,
    /// `VRClientPlayers.remotePlayers`.
    players: BTreeMap<u128, RemoteVr>,
    /// `pendingStartTracking`: the start and the ticks it still waits.
    pending: BTreeMap<u128, (ToClient, u32)>,
    /// Server rotation / offhand slot waiting for the game (`ROTATION_Y`, `OFFHAND_SLOT`).
    rotation_y: Option<f32>,
    offhand_slot: Option<i32>,
}

static NET: LazyLock<Mutex<VisorNet>> = LazyLock::new(|| Mutex::new(VisorNet {
    supports: false,
    settings: ServerSettings::WITHOUT_VISOR,
    last: LastSent {
        height: DEFAULT_FULL_HEIGHT,
        world_scale: 1.0,
        rotation_y: 0.0,
        left_handed: false,
        active_main: true,
        offhand_slot: -1,
        gun_angle: DEFAULT_GUN_ANGLE,
        body_type: None,
        overlay_focused: false,
    },
    players: BTreeMap::new(),
    pending: BTreeMap::new(),
    rotation_y: None,
    offhand_slot: None,
}));

/// A block this window's player is swinging at (`visor$blockDamage`, `visor$blockDamageStart`).
pub(super) struct SwingCrack {
    /// Ticks until it heals.
    pub delay: u32,
    pub damage: f32,
    pub since: u64,
}

/// `VRServerPlayerImpl` of this window's player on their own server (`lan_actions/visor.rs`).
pub(super) struct VisorServer {
    pub active_off: bool,
    pub offhand_slot: i32,
    /// The off hand attacks or digs right now (`visor$swingHand`).
    pub off_hand_acts: bool,
    pub cracks: BTreeMap<[i32; 3], SwingCrack>,
}

impl Default for VisorServer {
    fn default() -> Self {
        Self { active_off: false, offhand_slot: -1, off_hand_acts: false, cracks: BTreeMap::new() }
    }
}

static SERVER: LazyLock<Mutex<VisorServer>> = LazyLock::new(Default::default);

pub(super) fn visor_server() -> MutexGuard<'static, VisorServer> {
    SERVER.lock().unwrap_or_else(|e| e.into_inner())
}

fn net() -> MutexGuard<'static, VisorNet> {
    NET.lock().unwrap_or_else(|e| e.into_inner())
}

/// `VRServerSettings` as this client sees them now.
pub(crate) fn server_settings() -> ServerSettings {
    net().settings
}

/// LevelRendererSwingDamageMixin.visor$betterSwinging expires after delay ticks.
pub(super) fn visor_swing_crack_live(age: std::time::Duration, delay: u32) -> bool {
    age <= std::time::Duration::from_millis(u64::from(delay) * 50)
}

#[test]
fn vr_visor_swing_repair_delay_is_strict() {
    use std::time::Duration;
    assert!(visor_swing_crack_live(Duration::from_millis(100), 2));
    assert!(!visor_swing_crack_live(Duration::from_millis(101), 2));
}

/// `ClientNetworking.isServerSupportsVisor`.
pub(crate) fn server_supports_visor() -> bool {
    net().supports
}

/// `VRClientPlayers.getPlayer`: another Visor player's received state.
pub(crate) fn remote_vr(uuid: u128) -> Option<RemoteVr> {
    net().players.get(&uuid).cloned()
}

/// The server's `ROTATION_Y` (radians), once.
pub(crate) fn take_rotation_y() -> Option<f32> {
    net().rotation_y.take()
}

/// The server's `OFFHAND_SLOT`, once.
pub(crate) fn take_offhand_slot() -> Option<i32> {
    net().offhand_slot.take()
}

/// `ClientNetworking.dispose` (with `VRClientPlayers.dispose`); `reset_settings` is the
/// connection's `close` (`resetToDefaults`, then `joinedDedicatedServer` on the next join).
fn dispose(n: &mut VisorNet) {
    n.supports = false;
    n.last = LastSent::default();
    n.players.clear();
    n.pending.clear();
    n.rotation_y = None;
    n.offhand_slot = None;
}

/// `VROtherStartTrackingPayloadToClient` as a remote player.
fn start(payload: &ToClient) -> Option<(u128, RemoteVr)> {
    let ToClient::OtherVrStartTracking {
        player_uuid,
        pose,
        body_type,
        left_handed,
        rotation_y,
        world_scale,
        full_height,
        gun_angle,
        overlay_focused,
    } = payload
    else {
        return None;
    };
    Some((
        *player_uuid,
        RemoteVr {
            pose: pose.clone(),
            prev_pose: pose.clone(),
            body_type: body_type.clone(),
            left_handed: *left_handed,
            rotation_y: *rotation_y,
            world_scale: *world_scale,
            full_height: *full_height,
            gun_angle: *gun_angle,
            overlay_focused: *overlay_focused,
        },
    ))
}

impl Game<'_> {
    fn visor_send(&self, payload: &ToServer) {
        self.send(S::CustomPayload(CustomPayload { channel: proto::CHANNEL.into(), data: payload.encode() }));
    }

    /// `sendVRPacket`: only to a server that answered the handshake.
    fn visor_send_vr(&self, payload: &ToServer) {
        // The integrated server reads the headset itself: only what the player does goes to it.
        let does = matches!(
            payload,
            ToServer::ActiveHand { .. }
                | ToServer::OffhandSlot { .. }
                | ToServer::RotationY { .. }
                | ToServer::Teleport { .. }
                | ToServer::SwingAttack { .. }
                | ToServer::SwingBlock { .. }
        );
        if (does || self.integrated.is_none()) && net().supports {
            self.visor_send(payload);
        }
    }

    fn visor_remote(&self) -> bool {
        self.remote.is_some() && self.serving.is_none()
    }

    /// `ClientPacketListenerMixin.visor$onLogin`: dispose, then the handshake (VR on or not) and
    /// `joinedDedicatedServer`.
    pub(crate) fn visor_net_join(&mut self) {
        let mut n = net();
        dispose(&mut n);
        self.visor_active_hand = super::Hand::Main;
        n.settings = ServerSettings::WITHOUT_VISOR;
        // This window's own server runs Visor's half itself (`lan_actions/visor.rs`).
        let own = self.integrated.is_some() && (horizon_vr::requested() || horizon_vr::sim_mode());
        if own {
            n.supports = true;
            n.settings = world_settings();
            n.last = LastSent::default();
        }
        drop(n);
        if !self.visor_remote() {
            return;
        }
        self.send(S::CustomPayload(CustomPayload { channel: "minecraft:register".into(), data: proto::CHANNEL.into() }));
        self.visor_send(&ToServer::Handshake {
            vr_active: horizon_vr::requested(),
            network_version: proto::NETWORK_VERSION,
            visor_version: VISOR_VERSION.into(),
        });
    }

    /// `visor$cleanup` (the connection closed): dispose and `resetToDefaults`.
    pub(crate) fn visor_net_close() {
        let mut n = net();
        dispose(&mut n);
        n.settings = ServerSettings::WITHOUT_VISOR;
    }

    /// `ClientPacketHandler.handlePacket`.
    pub(crate) fn visor_net_receive(&mut self, data: &[u8]) {
        let Some(payload) = ToClient::decode(data) else {
            log::warn!("Visor: unreadable payload ({} bytes)", data.len());
            return;
        };
        let own = self.remote.as_ref().map(|r| r.profile);
        // `getValidPacketReceiverMc`: another player in the level.
        let in_level = |uuid: u128| {
            Some(uuid) != own && self.remote.as_ref().is_some_and(|r| r.level_players.values().any(|u| *u == uuid))
        };
        match payload {
            ToClient::Handshake => {
                // `receivedHandShake`.
                if self.visor_remote() {
                    self.chat_line(horizon_client::text::Text::translate("visor.messages.server_supports", &[]));
                }
                let mut n = net();
                n.supports = true;
                n.last = LastSent::default();
            }
            ToClient::ServerSettings { config } => {
                let mut n = net();
                // `ServerConfig.updateSettings` loads over the defaults.
                let mut s = ServerSettings::DEFAULTS;
                s.apply_yaml(&config);
                n.settings = s;
            }
            ToClient::RotationY { rotation_y } => net().rotation_y = Some(rotation_y),
            ToClient::OffhandSlot { slot } => net().offhand_slot = Some(slot),
            ToClient::BlockDamage { player_uuid, block_pos, destroy_stage } => {
                let id = if own == Some(player_uuid) {
                    Some(self.own_entity_id())
                } else {
                    self.remote.as_ref().and_then(|r| {
                        r.level_players.iter().find_map(|(&id, &uuid)| (uuid == player_uuid).then_some(id))
                    })
                };
                if let Some(id) = id {
                    self.visor_damage_block(id, [block_pos.x, block_pos.y, block_pos.z], destroy_stage);
                }
            }
            start_payload @ ToClient::OtherVrStartTracking { .. } => {
                let Some((uuid, player)) = start(&start_payload) else { return };
                let mut n = net();
                if in_level(uuid) {
                    n.players.insert(uuid, player);
                } else if Some(uuid) != own && self.remote.is_some() {
                    // The player may not be spawned yet.
                    n.pending.insert(uuid, (start_payload, PENDING_TICKS));
                }
            }
            ToClient::OtherVrPoseData { player_uuid, pose } => {
                if in_level(player_uuid)
                    && let Some(p) = net().players.get_mut(&player_uuid)
                {
                    p.prev_pose = std::mem::replace(&mut p.pose, pose);
                }
            }
            ToClient::OtherVrRotationY { player_uuid, rotation_y } => {
                net().players.get_mut(&player_uuid).map(|p| p.rotation_y = rotation_y);
            }
            ToClient::OtherVrLeftHanded { player_uuid, left_handed } => {
                net().players.get_mut(&player_uuid).map(|p| p.left_handed = left_handed);
            }
            ToClient::OtherVrBodyType { player_uuid, body_type } => {
                net().players.get_mut(&player_uuid).map(|p| p.body_type = body_type);
            }
            ToClient::OtherVrWorldScale { player_uuid, world_scale } => {
                net().players.get_mut(&player_uuid).map(|p| p.world_scale = world_scale);
            }
            ToClient::OtherGunAngle { player_uuid, gun_angle } => {
                net().players.get_mut(&player_uuid).map(|p| p.gun_angle = gun_angle);
            }
            ToClient::OtherVrFullHeight { player_uuid, full_height } => {
                net().players.get_mut(&player_uuid).map(|p| p.full_height = full_height);
            }
            ToClient::OtherVrOverlayFocused { player_uuid, overlay_focused } => {
                net().players.get_mut(&player_uuid).map(|p| p.overlay_focused = overlay_focused);
            }
            ToClient::Unknown(_) => {}
        }
    }

    pub(super) fn visor_better_swinging(&self) -> bool {
        self.visor_remote()
            && self.vr_running()
            && super::vr_settings::vr_settings().visor
            && server_supports_visor()
            && server_settings().better_swinging
    }

    /// TaskSwing.mineBetter uses a new prediction sequence for each hit.
    pub(super) fn visor_mine_better(
        &mut self,
        hit: super::Hit,
        state: super::BlockStateId,
        hits: u32,
        hand: super::Hand,
    ) {
        let face = match hit.face {
            [0, -1, 0] => proto::Direction::Down,
            [0, 1, 0] => proto::Direction::Up,
            [0, 0, -1] => proto::Direction::North,
            [0, 0, 1] => proto::Direction::South,
            [-1, 0, 0] => proto::Direction::West,
            _ => proto::Direction::East,
        };
        self.visor_sync_swing_slots();
        for _ in 0..hits {
            let sequence = self.next_sequence();
            self.visor_net_swing_block(hit.pos, face, hand == super::Hand::Main, sequence);
        }
        self.visor_pending_breaks.insert(hit.pos, (state, self.visor_swing_tick));
        self.play_mining_hit_sound(state, hit.pos, hit.face, false);
        self.visor_swing_dust(hit, state, 3 * hits);
    }

    /// TaskSwing.confirmPendingBreaks waits for a change of block type for up to 40 ticks.
    pub(super) fn visor_confirm_pending_breaks(&mut self) {
        let mut confirmed = Vec::new();
        self.visor_pending_breaks.retain(|&pos, &mut (state, tick)| {
            if self.visor_swing_tick - tick > 40 {
                return false;
            }
            let current = self.world.block(pos[0], pos[1], pos[2]);
            if self.res.facts().get(current).name == self.res.facts().get(state).name {
                return true;
            }
            confirmed.push((pos, state));
            false
        });
        for (pos, state) in confirmed {
            self.destroy_particles(pos, state);
        }
    }

    /// `LevelRendererExtension.visor$damageBlockProgress`: a VR player's swing crack, the only
    /// crack on that block.
    fn visor_damage_block(&mut self, breaker: i32, pos: [i32; 3], stage: i32) {
        if !self.visor_better_swinging() {
            return;
        }
        if !(0..10).contains(&stage) {
            // -2 forgets the swing but keeps the crack under vanilla expiry.
            if stage == -2 {
                if let Some((stage, _)) = self.visor_swing_cracks.remove(&pos) {
                    self.destroy_block_progress(breaker, pos, i32::from(stage));
                }
            } else {
                self.visor_swing_cracks.remove(&pos);
                self.destroying.retain(|_, (p, _, _)| *p != pos);
            }
            return;
        }
        self.destroying.retain(|_, (p, _, _)| *p != pos);
        self.visor_swing_cracks.insert(pos, (stage as u8, std::time::Instant::now()));
    }

    /// `VRClientPlayers.tick`: deferred starts for players who spawned since, and players who
    /// left the level dropped.
    pub(crate) fn visor_net_players_tick(&mut self) {
        let Some(remote) = self.remote.as_ref() else { return };
        let present = |uuid: &u128| remote.level_players.values().any(|u| u == uuid);
        let mut n = net();
        let mut started = Vec::new();
        n.pending.retain(|uuid, (payload, ticks)| {
            if present(uuid) {
                started.extend(start(payload));
                return false;
            }
            *ticks = ticks.saturating_sub(1);
            *ticks > 0
        });
        n.players.extend(started);
        n.players.retain(|uuid, _| present(uuid));
    }

    /// `ClientNetworking.sendVRPlayerState` (each `postTick`): what changed, then the pose.
    pub(crate) fn visor_net_tick(&mut self) {
        if !self.visor_remote() || !net().supports {
            return;
        }
        let Some(poses) = horizon_vr::poses() else { return };
        let Some(feet) = self.player.as_ref().map(|p| p.position) else { return };
        let (data, world_scale, rotation_y) = {
            let guard = super::vr_player::vr_player();
            let Some(vr) = guard.as_ref() else { return };
            (vr.data(poses), vr.world_scale, vr.world_rotation.to_radians())
        };
        let height = (DEFAULT_FULL_HEIGHT * super::vr_height::model_scale() * 100.0).round() / 100.0;
        let left_handed = horizon_vr::reversed();
        // VRLocalPlayerImpl.getActiveHand is independent of a held use in two-handed mode.
        let active_main = if self.visor_two_handed() {
            self.visor_active_hand() == super::Hand::Main
        } else {
            self.used_hand() != Some(super::Hand::Off)
        };
        let offhand_slot = super::vr_hotbar::vr_offhand_slot();
        let gun_angle = poses.grip[0].zip(poses.aim[0]).map_or(DEFAULT_GUN_ANGLE, |(g, a)| {
            a.direction().dot(g.direction()).abs().min(1.0).acos().to_degrees()
        });
        let body_type = if super::vr_settings::vr_settings().full_body { "full_body" } else { proto::HANDS_ONLY_BODY_TYPE };
        let overlay_focused = horizon_vr::gui_open() || (0..2).any(|h| horizon_vr::cursor_focus(h).is_some());
        let mut out = Vec::new();
        {
            let mut n = net();
            let last = &mut n.last;
            if height != last.height {
                out.push(ToServer::FullHeight { full_height: height });
                last.height = height;
            }
            if world_scale != last.world_scale {
                out.push(ToServer::WorldScale { world_scale });
                last.world_scale = world_scale;
            }
            if rotation_y != last.rotation_y {
                out.push(ToServer::RotationY { rotation_y });
                last.rotation_y = rotation_y;
            }
            if left_handed != last.left_handed {
                out.push(ToServer::LeftHanded { left_handed });
                last.left_handed = left_handed;
            }
            if active_main != last.active_main {
                out.push(ToServer::ActiveHand { active_hand_main: active_main });
                last.active_main = active_main;
            }
            if offhand_slot != last.offhand_slot {
                out.push(ToServer::OffhandSlot { slot: offhand_slot });
                last.offhand_slot = offhand_slot;
            }
            if gun_angle != last.gun_angle {
                out.push(ToServer::GunAngle { gun_angle });
                last.gun_angle = gun_angle;
            }
            if last.body_type != Some(body_type) {
                out.push(ToServer::VrBodyType { body_type: body_type.into() });
                last.body_type = Some(body_type);
            }
            if overlay_focused != last.overlay_focused {
                out.push(ToServer::OverlayFocused { overlay_focused });
                last.overlay_focused = overlay_focused;
            }
        }
        // `PoseDataBuffer.create`: positions from the player's feet, orientations in the world.
        let rel = |p: [f64; 3]| glam::Vec3::new((p[0] - feet.x) as f32, (p[1] - feet.y) as f32, (p[2] - feet.z) as f32);
        let turn = data.room.turn();
        let element = |kind, position, rotation: glam::Quat| PoseElement { kind, position, orientation: (turn * rotation).normalize() };
        let hand = |c: usize, kind| element(kind, rel(data.controller_pos(c)), poses.aim[c].map_or(poses.hmd.rotation(), |p| p.rotation()));
        let pose = PoseData {
            hmd: element(proto::BodyPart::Head, rel(data.hmd_pos()), poses.hmd.rotation()),
            main_hand: hand(0, proto::BodyPart::MainHand),
            offhand: hand(1, proto::BodyPart::Offhand),
            trackers: pose_trackers(&rel, &data),
            hands: pose_hands(&rel, &data),
        };
        out.push(ToServer::PoseData { pose });
        for payload in &out {
            self.visor_send_vr(payload);
        }
    }

    /// `ClimbingPayloadToServer` (`TaskRoomClimb`: held on, no fall damage).
    pub(crate) fn visor_net_climbing(&self) {
        self.visor_send_vr(&ToServer::Climbing);
    }

    /// `CrawlingPayloadToServer`.
    pub(crate) fn visor_net_crawling(&self, crawling: bool) {
        self.visor_send_vr(&ToServer::Crawling { crawling });
    }

    /// `TeleportMovePayloadToServer`.
    pub(crate) fn visor_net_teleport(&self, to: [f64; 3]) {
        self.visor_send_vr(&ToServer::Teleport { x: to[0] as f32, y: to[1] as f32, z: to[2] as f32 });
    }

    /// Sync the TaskHotBar selections before a swing or hand change can use them.
    pub(super) fn visor_sync_swing_slots(&self) {
        self.remote_send_carried();
        if self.visor_two_handed() {
            let slot = super::vr_hotbar::vr_offhand_slot();
            let changed = {
                let mut n = net();
                std::mem::replace(&mut n.last.offhand_slot, slot) != slot
            };
            if changed {
                self.visor_send_vr(&ToServer::OffhandSlot { slot });
            }
        }
    }

    /// VRLocalPlayerImpl.setActiveHand sends the change before the interaction.
    pub(super) fn visor_net_active_hand(&self, active_hand_main: bool) {
        net().last.active_main = active_hand_main;
        self.visor_send_vr(&ToServer::ActiveHand { active_hand_main });
    }

    /// `SwingAttackPayloadToServer` (`betterSwinging`).
    pub(crate) fn visor_net_swing_attack(&self, entity_id: i32, main_hand: bool) {
        let shift_key_down = self.player.as_ref().is_some_and(|p| p.shift_key_down);
        self.visor_send_vr(&ToServer::SwingAttack { entity_id, shift_key_down, main_hand });
    }

    /// `SwingBlockPayloadToServer` (`betterSwinging`).
    pub(crate) fn visor_net_swing_block(&self, pos: [i32; 3], face: proto::Direction, main_hand: bool, sequence: i32) {
        let block_pos = proto::BlockPos { x: pos[0], y: pos[1], z: pos[2] };
        self.visor_send_vr(&ToServer::SwingBlock { block_pos, direction: face, main_hand, sequence });
    }
}

/// `PoseTrackersBuffer.create`: each body tracker, with FBT on and the server taking them.
fn pose_trackers(rel: &dyn Fn([f64; 3]) -> glam::Vec3, data: &super::vr_player::VrData) -> PoseTrackers {
    let vs = super::vr_settings::vr_settings();
    if !vs.fbt || !server_settings().body_trackers {
        return PoseTrackers::default();
    }
    use proto::BodyPart as B;
    const KINDS: [proto::BodyPart; 14] = [
        B::Waist, B::Chest, B::LeftFoot, B::RightFoot, B::LeftAnkle, B::RightAnkle, B::LeftKnee, B::RightKnee,
        B::LeftWrist, B::RightWrist, B::LeftElbow, B::RightElbow, B::LeftShoulder, B::RightShoulder,
    ];
    let turn = data.room.turn();
    let mut e = horizon_vr::body_trackers()
        .into_iter()
        .zip(KINDS)
        .map(|(t, kind)| t.map(|(at, q)| PoseElement { kind, position: rel(data.room.to_world(at)), orientation: (turn * q).normalize() }));
    let mut next = || e.next().flatten();
    PoseTrackers {
        waist: next(),
        chest: next(),
        left_foot: next(),
        right_foot: next(),
        left_ankle: next(),
        right_ankle: next(),
        left_knee: next(),
        right_knee: next(),
        left_wrist: next(),
        right_wrist: next(),
        left_elbow: next(),
        right_elbow: next(),
        left_shoulder: next(),
        right_shoulder: next(),
    }
}

/// `PoseHandsBuffer.create`: each tracked hand's joints, with hand tracking on and the server
/// taking them.
fn pose_hands(rel: &dyn Fn([f64; 3]) -> glam::Vec3, data: &super::vr_player::VrData) -> PoseHands {
    let vs = super::vr_settings::vr_settings();
    if !vs.hand_tracking || !server_settings().hand_trackers {
        return PoseHands::default();
    }
    let turn = data.room.turn();
    let [left, right] = horizon_vr::hand_joints().map(|hand| proto::PoseHand {
        joints: hand.map_or_else(Vec::new, |joints| {
            joints
                .into_iter()
                .zip(proto::HandJoint::ALL)
                .filter_map(|(j, kind)| {
                    j.map(|(at, q)| proto::PoseHandJoint { kind, position: rel(data.room.to_world(at)), orientation: (turn * q).normalize() })
                })
                .collect()
        }),
    });
    PoseHands { left_hand: left, right_hand: right }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vr_visor_net_settings_yaml() {
        let mut s = ServerSettings::DEFAULTS;
        s.apply_yaml("twoHandedVR: false\nsupportedMovement: TELEPORT\nteleportUpLimit: 3\nroomClimbingSupported: false\n");
        assert!(!s.two_handed && !s.room_climbing && s.room_crawling);
        assert_eq!((s.movement, s.teleport_up), (Supported::Second, 3));
        assert!(!ServerSettings::WITHOUT_VISOR.better_swinging);
    }
}
