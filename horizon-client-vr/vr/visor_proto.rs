//! Wire codec for VisorCorePayloadID and the shared Visor VRDataBuffer records.

use glam::{Quat, Vec3};

/// VisorNetwork.CORE_CHANNEL_ID.
pub const CHANNEL: &str = "visor:channel";
/// VisorNetwork.CORE_NETWORK_VERSION.
pub const NETWORK_VERSION: i32 = 5;
/// VRBodyTypeHandsOnly.ID, carried as a string by VRBodyTypePayloadToServer.
pub const HANDS_ONLY_BODY_TYPE: &str = "hands_only";
/// VRBodyTypeFull.ID, carried as a string by VRBodyTypePayloadToServer.
pub const FULL_BODY_TYPE: &str = "full_body";

/// VisorCorePayloadID in byteOrdinal order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum PayloadId {
    Handshake,
    RotationY,
    OffhandSlot,
    ServerSettings,
    BlockDamage,
    OtherVrStartTracking,
    OtherVrPoseData,
    OtherVrRotationY,
    OtherVrLeftHanded,
    OtherVrBodyType,
    OtherVrWorldScale,
    OtherGunAngle,
    OtherVrFullHeight,
    FullHeight,
    PoseData,
    VrBodyType,
    LeftHanded,
    ActiveHand,
    WorldScale,
    GunAngle,
    Crawling,
    Climbing,
    Teleport,
    SwingAttack,
    SwingBlock,
    OverlayFocused,
    OtherVrOverlayFocused,
}

impl PayloadId {
    /// Ports VisorCorePayloadID.fromOrdinal with a checked lookup.
    pub fn from_u8(id: u8) -> Option<Self> {
        const IDS: &[PayloadId] = &[
            PayloadId::Handshake,
            PayloadId::RotationY,
            PayloadId::OffhandSlot,
            PayloadId::ServerSettings,
            PayloadId::BlockDamage,
            PayloadId::OtherVrStartTracking,
            PayloadId::OtherVrPoseData,
            PayloadId::OtherVrRotationY,
            PayloadId::OtherVrLeftHanded,
            PayloadId::OtherVrBodyType,
            PayloadId::OtherVrWorldScale,
            PayloadId::OtherGunAngle,
            PayloadId::OtherVrFullHeight,
            PayloadId::FullHeight,
            PayloadId::PoseData,
            PayloadId::VrBodyType,
            PayloadId::LeftHanded,
            PayloadId::ActiveHand,
            PayloadId::WorldScale,
            PayloadId::GunAngle,
            PayloadId::Crawling,
            PayloadId::Climbing,
            PayloadId::Teleport,
            PayloadId::SwingAttack,
            PayloadId::SwingBlock,
            PayloadId::OverlayFocused,
            PayloadId::OtherVrOverlayFocused,
        ];
        IDS.get(usize::from(id)).copied()
    }
}

/// Visor HandType for the main and offhand controllers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum HandType {
    Main,
    Offhand,
}

/// VRBodyPartType as assigned by PoseElementBuffer.deserialize.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum BodyPart {
    Head,
    MainHand,
    Offhand,
    Waist,
    Chest,
    LeftFoot,
    RightFoot,
    LeftAnkle,
    RightAnkle,
    LeftKnee,
    RightKnee,
    LeftWrist,
    RightWrist,
    LeftElbow,
    RightElbow,
    LeftShoulder,
    RightShoulder,
}

/// VRHandJointType in OpenXR bit order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum HandJoint {
    Palm,
    Wrist,
    ThumbMetacarpal,
    ThumbProximal,
    ThumbDistal,
    ThumbTip,
    IndexMetacarpal,
    IndexProximal,
    IndexIntermediate,
    IndexDistal,
    IndexTip,
    MiddleMetacarpal,
    MiddleProximal,
    MiddleIntermediate,
    MiddleDistal,
    MiddleTip,
    RingMetacarpal,
    RingProximal,
    RingIntermediate,
    RingDistal,
    RingTip,
    LittleMetacarpal,
    LittleProximal,
    LittleIntermediate,
    LittleDistal,
    LittleTip,
}

impl HandJoint {
    /// VRHandJointType.values in fromIndex order.
    pub const ALL: [Self; 26] = [
        Self::Palm,
        Self::Wrist,
        Self::ThumbMetacarpal,
        Self::ThumbProximal,
        Self::ThumbDistal,
        Self::ThumbTip,
        Self::IndexMetacarpal,
        Self::IndexProximal,
        Self::IndexIntermediate,
        Self::IndexDistal,
        Self::IndexTip,
        Self::MiddleMetacarpal,
        Self::MiddleProximal,
        Self::MiddleIntermediate,
        Self::MiddleDistal,
        Self::MiddleTip,
        Self::RingMetacarpal,
        Self::RingProximal,
        Self::RingIntermediate,
        Self::RingDistal,
        Self::RingTip,
        Self::LittleMetacarpal,
        Self::LittleProximal,
        Self::LittleIntermediate,
        Self::LittleDistal,
        Self::LittleTip,
    ];
}

/// Minecraft Direction in get3DDataValue order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

/// Minecraft BlockPos coordinates packed by FriendlyByteBuf.writeBlockPos.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// FriendlyByteBuf write primitives used by Visor.
#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    /// Ports FriendlyByteBuf.writeByte.
    pub fn byte(&mut self, value: u8) {
        self.0.push(value);
    }

    /// Ports FriendlyByteBuf.writeBoolean.
    pub fn boolean(&mut self, value: bool) {
        self.byte(u8::from(value));
    }

    /// Ports FriendlyByteBuf.writeInt.
    pub fn int(&mut self, value: i32) {
        self.0.extend(value.to_be_bytes());
    }

    /// Ports FriendlyByteBuf.writeFloat.
    pub fn float(&mut self, value: f32) {
        self.0.extend(value.to_be_bytes());
    }

    /// Ports FriendlyByteBuf.writeVarInt.
    pub fn var_int(&mut self, value: i32) {
        let mut bits = value as u32;
        while bits >= 0x80 {
            self.byte((bits as u8 & 0x7f) | 0x80);
            bits >>= 7;
        }
        self.byte(bits as u8);
    }

    /// Ports FriendlyByteBuf.writeUUID with a UUID held as two big-endian longs.
    pub fn uuid(&mut self, value: u128) {
        self.0.extend(value.to_be_bytes());
    }

    /// Ports FriendlyByteBuf.writeBlockPos.
    pub fn block_pos(&mut self, pos: BlockPos) {
        let packed = ((i64::from(pos.x) & 0x3ff_ffff) << 38)
            | ((i64::from(pos.z) & 0x3ff_ffff) << 12)
            | (i64::from(pos.y) & 0xfff);
        self.0.extend(packed.to_be_bytes());
    }

    /// Ports FriendlyByteBuf.writeBytes for the raw UTF-8 fields in Visor.
    pub fn raw_string(&mut self, value: &str) {
        self.0.extend(value.as_bytes());
    }

    /// Ports FriendlyByteBuf.writeUtf with its default length limit.
    pub fn utf(&mut self, value: &str) {
        assert!(value.encode_utf16().count() <= 32767);
        self.var_int(value.len() as i32);
        self.raw_string(value);
    }

    /// Ports PoseElementBuffer.serializeVec.
    fn vec3(&mut self, value: Vec3) {
        for component in value.to_array() {
            self.float(component);
        }
    }

    /// Ports PoseElementBuffer.serializeQuat.
    fn quat(&mut self, value: Quat) {
        for component in value.to_array() {
            self.float(component);
        }
    }
}

/// FriendlyByteBuf read primitives used by Visor.
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    /// Ports FriendlyByteBuf.readBytes with a checked slice.
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (bytes, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(bytes)
    }

    /// Ports FriendlyByteBuf.readByte as unsigned wire bits.
    pub fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    /// Ports FriendlyByteBuf.readBoolean.
    pub fn boolean(&mut self) -> Option<bool> {
        Some(self.byte()? != 0)
    }

    /// Ports FriendlyByteBuf.readInt.
    pub fn int(&mut self) -> Option<i32> {
        Some(i32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    /// Ports FriendlyByteBuf.readFloat.
    pub fn float(&mut self) -> Option<f32> {
        Some(f32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    /// Ports FriendlyByteBuf.readVarInt with a five-byte limit.
    pub fn var_int(&mut self) -> Option<i32> {
        let mut value = 0u32;
        for shift in (0..32).step_by(7) {
            let byte = self.byte()?;
            value |= u32::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value as i32);
            }
        }
        None
    }

    /// Ports FriendlyByteBuf.readUUID as two big-endian longs combined into a u128.
    pub fn uuid(&mut self) -> Option<u128> {
        Some(u128::from_be_bytes(self.take(16)?.try_into().ok()?))
    }

    /// Ports FriendlyByteBuf.readBlockPos.
    pub fn block_pos(&mut self) -> Option<BlockPos> {
        let packed = i64::from_be_bytes(self.take(8)?.try_into().ok()?);
        Some(BlockPos {
            x: (packed >> 38) as i32,
            y: ((packed << 52) >> 52) as i32,
            z: ((packed << 26) >> 38) as i32,
        })
    }

    /// Ports VisorPayload.readString, consuming all remaining bytes.
    pub fn raw_string(&mut self) -> String {
        decode_utf8(std::mem::take(&mut self.0))
    }

    /// Ports FriendlyByteBuf.readUtf with its default UTF-16 length limit.
    pub fn utf(&mut self) -> Option<String> {
        let len = usize::try_from(self.var_int()?).ok()?;
        if len > 32767 * 3 {
            return None;
        }
        let value = decode_utf8(self.take(len)?);
        (value.encode_utf16().count() <= 32767).then_some(value)
    }

    /// Ports PoseElementBuffer.deserializeVec.
    fn vec3(&mut self) -> Option<Vec3> {
        Some(Vec3::new(self.float()?, self.float()?, self.float()?))
    }

    /// Ports PoseElementBuffer.deserializeVRQuaternion.
    fn quat(&mut self) -> Option<Quat> {
        Some(Quat::from_xyzw(
            self.float()?,
            self.float()?,
            self.float()?,
            self.float()?,
        ))
    }
}

/// Ports Java's UTF-8 replacement behavior for FriendlyByteBuf string reads.
fn decode_utf8(mut bytes: &[u8]) -> String {
    let mut result = String::new();
    loop {
        match std::str::from_utf8(bytes) {
            Ok(valid) => {
                result.push_str(valid);
                return result;
            }
            Err(error) => {
                let (valid, invalid) = bytes.split_at(error.valid_up_to());
                result.push_str(std::str::from_utf8(valid).expect("validated UTF-8 prefix"));
                result.push('\u{fffd}');
                // Java treats the UTF-8 prefix of a surrogate as a single malformed unit.
                let skip = match invalid {
                    [0xed, 0xa0..=0xbf, 0x80..=0xbf, ..] => 3,
                    [0xed, 0xa0..=0xbf, ..] => 2,
                    _ => error.error_len().unwrap_or(invalid.len()),
                };
                bytes = &invalid[skip..];
            }
        }
    }
}

/// VRDataBuffer.serialize and toBytes for the shared pose records.
pub trait VRDataBuffer {
    /// Ports VRDataBuffer.serialize.
    fn write(&self, buffer: &mut Writer);

    /// Ports VRDataBuffer.toBytes.
    fn to_bytes(&self) -> Vec<u8> {
        let mut buffer = Writer::default();
        self.write(&mut buffer);
        buffer.0
    }
}

/// PoseElementBuffer with the type supplied by the enclosing wire record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoseElement {
    pub kind: BodyPart,
    pub position: Vec3,
    pub orientation: Quat,
}

impl VRDataBuffer for PoseElement {
    /// Ports PoseElementBuffer.serialize.
    fn write(&self, buffer: &mut Writer) {
        buffer.vec3(self.position);
        buffer.quat(self.orientation);
    }
}

impl PoseElement {
    /// Ports PoseElementBuffer.deserialize.
    pub fn read(kind: BodyPart, buffer: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            kind,
            position: buffer.vec3()?,
            orientation: buffer.quat()?,
        })
    }
}

/// PoseHandJointBuffer with the type supplied by the enclosing wire record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoseHandJoint {
    pub kind: HandJoint,
    pub position: Vec3,
    pub orientation: Quat,
}

impl VRDataBuffer for PoseHandJoint {
    /// Ports PoseHandJointBuffer.serialize.
    fn write(&self, buffer: &mut Writer) {
        buffer.vec3(self.position);
        buffer.quat(self.orientation);
    }
}

impl PoseHandJoint {
    /// Ports PoseHandJointBuffer.deserialize.
    pub fn read(kind: HandJoint, buffer: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            kind,
            position: buffer.vec3()?,
            orientation: buffer.quat()?,
        })
    }
}

/// PoseHandBuffer with joints indexed by VRHandJointType on the wire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoseHand {
    pub joints: Vec<PoseHandJoint>,
}

impl VRDataBuffer for PoseHand {
    /// Ports PoseHandBuffer.serialize, using the last joint for a duplicate type.
    fn write(&self, buffer: &mut Writer) {
        let mut by_index = [None; HandJoint::ALL.len()];
        let mut mask = 0;
        for joint in &self.joints {
            let index = joint.kind as usize;
            by_index[index] = Some(joint);
            mask |= 1 << index;
        }
        buffer.var_int(mask);
        for joint in by_index.into_iter().flatten() {
            joint.write(buffer);
        }
    }
}

impl PoseHand {
    /// Ports PoseHandBuffer.deserialize.
    pub fn read(buffer: &mut Reader<'_>) -> Option<Self> {
        let mask = buffer.var_int()?;
        let mut joints = Vec::new();
        for kind in HandJoint::ALL {
            if mask & (1 << kind as usize) != 0 {
                joints.push(PoseHandJoint::read(kind, buffer)?);
            }
        }
        Some(Self { joints })
    }
}

/// PoseHandsBuffer in physical left/right order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoseHands {
    pub left_hand: PoseHand,
    pub right_hand: PoseHand,
}

impl VRDataBuffer for PoseHands {
    /// Ports PoseHandsBuffer.serialize.
    fn write(&self, buffer: &mut Writer) {
        self.left_hand.write(buffer);
        self.right_hand.write(buffer);
    }
}

impl PoseHands {
    /// Ports PoseHandsBuffer.deserialize.
    pub fn read(buffer: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            left_hand: PoseHand::read(buffer)?,
            right_hand: PoseHand::read(buffer)?,
        })
    }
}

/// PoseTrackersBuffer with the optional VRPoseTrackers and RawTrackers roles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseTrackers {
    pub waist: Option<PoseElement>,
    pub chest: Option<PoseElement>,
    pub left_foot: Option<PoseElement>,
    pub right_foot: Option<PoseElement>,
    pub left_ankle: Option<PoseElement>,
    pub right_ankle: Option<PoseElement>,
    pub left_knee: Option<PoseElement>,
    pub right_knee: Option<PoseElement>,
    pub left_wrist: Option<PoseElement>,
    pub right_wrist: Option<PoseElement>,
    pub left_elbow: Option<PoseElement>,
    pub right_elbow: Option<PoseElement>,
    pub left_shoulder: Option<PoseElement>,
    pub right_shoulder: Option<PoseElement>,
}

impl VRDataBuffer for PoseTrackers {
    /// Ports PoseTrackersBuffer.serialize in tracker bit order.
    fn write(&self, buffer: &mut Writer) {
        let elements = [
            self.waist,
            self.chest,
            self.left_foot,
            self.right_foot,
            self.left_ankle,
            self.right_ankle,
            self.left_knee,
            self.right_knee,
            self.left_wrist,
            self.right_wrist,
            self.left_elbow,
            self.right_elbow,
            self.left_shoulder,
            self.right_shoulder,
        ];
        let mut mask = 0;
        for (i, element) in elements.iter().enumerate() {
            if element.is_some() {
                mask |= 1 << i;
            }
        }
        buffer.var_int(mask);
        for element in elements.into_iter().flatten() {
            element.write(buffer);
        }
    }
}

impl PoseTrackers {
    /// Ports PoseTrackersBuffer.deserialize in tracker bit order.
    pub fn read(buffer: &mut Reader<'_>) -> Option<Self> {
        let mask = buffer.var_int()?;
        let mut read = |index, kind| {
            if mask & (1i32 << index) != 0 {
                Some(Some(PoseElement::read(kind, buffer)?))
            } else {
                Some(None)
            }
        };
        Some(Self {
            waist: read(0, BodyPart::Waist)?,
            chest: read(1, BodyPart::Chest)?,
            left_foot: read(2, BodyPart::LeftFoot)?,
            right_foot: read(3, BodyPart::RightFoot)?,
            left_ankle: read(4, BodyPart::LeftAnkle)?,
            right_ankle: read(5, BodyPart::RightAnkle)?,
            left_knee: read(6, BodyPart::LeftKnee)?,
            right_knee: read(7, BodyPart::RightKnee)?,
            left_wrist: read(8, BodyPart::LeftWrist)?,
            right_wrist: read(9, BodyPart::RightWrist)?,
            left_elbow: read(10, BodyPart::LeftElbow)?,
            right_elbow: read(11, BodyPart::RightElbow)?,
            left_shoulder: read(12, BodyPart::LeftShoulder)?,
            right_shoulder: read(13, BodyPart::RightShoulder)?,
        })
    }
}

/// PoseDataBuffer containing HMD, controller poses, body trackers and hand skeletons.
#[derive(Clone, Debug, PartialEq)]
pub struct PoseData {
    pub hmd: PoseElement,
    pub main_hand: PoseElement,
    pub offhand: PoseElement,
    pub trackers: PoseTrackers,
    pub hands: PoseHands,
}

impl VRDataBuffer for PoseData {
    /// Ports PoseDataBuffer.serialize.
    fn write(&self, buffer: &mut Writer) {
        self.hmd.write(buffer);
        self.main_hand.write(buffer);
        self.offhand.write(buffer);
        self.trackers.write(buffer);
        self.hands.write(buffer);
    }
}

impl PoseData {
    /// Ports PoseDataBuffer.deserialize.
    pub fn read(buffer: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            hmd: PoseElement::read(BodyPart::Head, buffer)?,
            main_hand: PoseElement::read(BodyPart::MainHand, buffer)?,
            offhand: PoseElement::read(BodyPart::Offhand, buffer)?,
            trackers: PoseTrackers::read(buffer)?,
            hands: PoseHands::read(buffer)?,
        })
    }
}

/// VisorPayloadToServer variants dispatched by VisorCorePayloadID.readToServer.
#[derive(Clone, Debug, PartialEq)]
pub enum ToServer {
    /// HandshakePayloadToServer.
    Handshake {
        vr_active: bool,
        network_version: i32,
        visor_version: String,
    },
    /// RotationYPayloadToServer.
    RotationY { rotation_y: f32 },
    /// OffhandSlotPayloadToServer.
    OffhandSlot { slot: i32 },
    /// FullHeightPayloadToServer.
    FullHeight { full_height: f32 },
    /// PoseDataPayloadToServer.
    PoseData { pose: PoseData },
    /// VRBodyTypePayloadToServer.
    VrBodyType { body_type: String },
    /// LeftHandedPayloadToServer.
    LeftHanded { left_handed: bool },
    /// ActiveHandPayloadToServer.
    ActiveHand { active_hand_main: bool },
    /// WorldScalePayloadToServer.
    WorldScale { world_scale: f32 },
    /// GunAnglePayloadToServer.
    GunAngle { gun_angle: f32 },
    /// CrawlingPayloadToServer.
    Crawling { crawling: bool },
    /// ClimbingPayloadToServer.
    Climbing,
    /// TeleportMovePayloadToServer.
    Teleport { x: f32, y: f32, z: f32 },
    /// SwingAttackPayloadToServer.
    SwingAttack {
        entity_id: i32,
        shift_key_down: bool,
        main_hand: bool,
    },
    /// SwingBlockPayloadToServer.
    SwingBlock {
        block_pos: BlockPos,
        direction: Direction,
        main_hand: bool,
        sequence: i32,
    },
    /// OverlayFocusedPayloadToServer.
    OverlayFocused { overlay_focused: bool },
    /// UnknownPayloadToServer.
    Unknown,
}
/// `RotationYPayloadToClient` and `OffhandSlotPayloadToClient` as bytes: what the integrated
/// server remembers of its player.
pub fn remembered((rotation_y, slot): (f32, i32)) -> [Vec<u8>; 2] {
    // Both ways these payloads are the same bytes.
    [ToServer::RotationY { rotation_y }.encode(), ToServer::OffhandSlot { slot }.encode()]
}

/// `BlockDamagePayloadToClient` as bytes: the integrated server's own swing cracks.
pub fn block_damage(player_uuid: u128, block_pos: BlockPos, destroy_stage: i32) -> Vec<u8> {
    let mut buffer = Writer::default();
    buffer.byte(PayloadId::BlockDamage as u8);
    buffer.uuid(player_uuid);
    buffer.block_pos(block_pos);
    buffer.int(destroy_stage);
    buffer.0
}

impl ToServer {
    /// Ports VisorPayload.write and the ToServer onWrite methods.
    pub fn encode(&self) -> Vec<u8> {
        let mut buffer = Writer::default();
        match self {
            Self::Handshake {
                vr_active,
                network_version,
                visor_version,
            } => {
                buffer.byte(PayloadId::Handshake as u8);
                buffer.boolean(*vr_active);
                buffer.int(*network_version);
                buffer.raw_string(visor_version);
            }
            Self::RotationY { rotation_y } => {
                buffer.byte(PayloadId::RotationY as u8);
                buffer.float(*rotation_y);
            }
            Self::OffhandSlot { slot } => {
                buffer.byte(PayloadId::OffhandSlot as u8);
                buffer.int(*slot);
            }
            Self::FullHeight { full_height } => {
                buffer.byte(PayloadId::FullHeight as u8);
                buffer.float(*full_height);
            }
            Self::PoseData { pose } => {
                buffer.byte(PayloadId::PoseData as u8);
                pose.write(&mut buffer);
            }
            Self::VrBodyType { body_type } => {
                buffer.byte(PayloadId::VrBodyType as u8);
                buffer.raw_string(body_type);
            }
            Self::LeftHanded { left_handed } => {
                buffer.byte(PayloadId::LeftHanded as u8);
                buffer.boolean(*left_handed);
            }
            Self::ActiveHand { active_hand_main } => {
                buffer.byte(PayloadId::ActiveHand as u8);
                buffer.boolean(*active_hand_main);
            }
            Self::WorldScale { world_scale } => {
                buffer.byte(PayloadId::WorldScale as u8);
                buffer.float(*world_scale);
            }
            Self::GunAngle { gun_angle } => {
                buffer.byte(PayloadId::GunAngle as u8);
                buffer.float(*gun_angle);
            }
            Self::Crawling { crawling } => {
                buffer.byte(PayloadId::Crawling as u8);
                buffer.boolean(*crawling);
            }
            Self::Climbing => buffer.byte(PayloadId::Climbing as u8),
            Self::Teleport { x, y, z } => {
                buffer.byte(PayloadId::Teleport as u8);
                buffer.float(*x);
                buffer.float(*y);
                buffer.float(*z);
            }
            Self::SwingAttack {
                entity_id,
                shift_key_down,
                main_hand,
            } => {
                buffer.byte(PayloadId::SwingAttack as u8);
                buffer.int(*entity_id);
                buffer.boolean(*shift_key_down);
                buffer.boolean(*main_hand);
            }
            Self::SwingBlock {
                block_pos,
                direction,
                main_hand,
                sequence,
            } => {
                buffer.byte(PayloadId::SwingBlock as u8);
                buffer.block_pos(*block_pos);
                buffer.byte(*direction as u8);
                buffer.boolean(*main_hand);
                buffer.int(*sequence);
            }
            Self::OverlayFocused { overlay_focused } => {
                buffer.byte(PayloadId::OverlayFocused as u8);
                buffer.boolean(*overlay_focused);
            }
            Self::Unknown => {}
        }
        buffer.0
    }

    /// Ports VisorCorePayloadID.readToServer to verify outgoing packets.
    pub fn decode(data: &[u8]) -> Option<Self> {
        let mut buffer = Reader(data);
        let id = buffer.byte()?;
        Some(match PayloadId::from_u8(id) {
            Some(PayloadId::Handshake) => Self::Handshake {
                vr_active: buffer.boolean()?,
                network_version: buffer.int()?,
                visor_version: buffer.raw_string(),
            },
            Some(PayloadId::RotationY) => Self::RotationY {
                rotation_y: buffer.float()?,
            },
            Some(PayloadId::OffhandSlot) => Self::OffhandSlot {
                slot: buffer.int()?,
            },
            Some(PayloadId::FullHeight) => Self::FullHeight {
                full_height: buffer.float()?,
            },
            Some(PayloadId::PoseData) => Self::PoseData {
                pose: PoseData::read(&mut buffer)?,
            },
            Some(PayloadId::VrBodyType) => Self::VrBodyType {
                body_type: buffer.raw_string(),
            },
            Some(PayloadId::LeftHanded) => Self::LeftHanded {
                left_handed: buffer.boolean()?,
            },
            Some(PayloadId::ActiveHand) => Self::ActiveHand {
                active_hand_main: buffer.boolean()?,
            },
            Some(PayloadId::WorldScale) => Self::WorldScale {
                world_scale: buffer.float()?,
            },
            Some(PayloadId::GunAngle) => Self::GunAngle {
                gun_angle: buffer.float()?,
            },
            Some(PayloadId::Crawling) => Self::Crawling {
                crawling: buffer.boolean()?,
            },
            Some(PayloadId::Climbing) => Self::Climbing,
            Some(PayloadId::Teleport) => Self::Teleport {
                x: buffer.float()?,
                y: buffer.float()?,
                z: buffer.float()?,
            },
            Some(PayloadId::SwingAttack) => Self::SwingAttack {
                entity_id: buffer.int()?,
                shift_key_down: buffer.boolean()?,
                main_hand: buffer.boolean()?,
            },
            Some(PayloadId::SwingBlock) => Self::SwingBlock {
                block_pos: buffer.block_pos()?,
                direction: [
                    Direction::Down,
                    Direction::Up,
                    Direction::North,
                    Direction::South,
                    Direction::West,
                    Direction::East,
                ][usize::from(buffer.byte()?) % 6],
                main_hand: buffer.boolean()?,
                sequence: buffer.int()?,
            },
            Some(PayloadId::OverlayFocused) => Self::OverlayFocused {
                overlay_focused: buffer.boolean()?,
            },
            _ => Self::Unknown,
        })
    }
}

/// VisorPayloadToClient variants dispatched by VisorCorePayloadID.readToClient.
#[derive(Clone, Debug, PartialEq)]
pub enum ToClient {
    /// HandshakePayloadToClient.
    Handshake,
    /// RotationYPayloadToClient.
    RotationY { rotation_y: f32 },
    /// OffhandSlotPayloadToClient.
    OffhandSlot { slot: i32 },
    /// SettingsPayloadToClient.
    ServerSettings {
        /// Plain UTF-8 YAML from ServerConfig.getSettingsForClient.
        /// VRServerSettings declares these transmitted keys in this order.
        /// YAML keys have no fixed wire positions.
        ///
        /// - `serverDebug`: server debug mode.
        /// - `vrOnly`: requires VR clients.
        /// - `twoHandedVR`: enables two-handed VR interactions.
        /// - `betterSwinging`: enables Visor swing attacks and block hits.
        /// - `roomscaleShieldBlocking`: blocks with a raised shield without holding use.
        /// - `attacksWhileBlocking`: allows attacks while blocking.
        /// - `roomCrawlingSupported`: permits room-scale crawling.
        /// - `roomClimbingSupported`: permits room-scale climbing.
        /// - `pvpVRvsVanilla`: permits PvP between VR and vanilla players.
        /// - `pvpVRvsVR`: permits PvP between VR players.
        /// - `notifyPvpBlocked`: notifies players when PvP is blocked.
        /// - `creeperSwellDistance`: distance at which a creeper starts swelling.
        /// - `supportedMovement`: CONTROLLER, TELEPORT, or BOTH.
        /// - `teleportUpLimit`: upward teleport limit in blocks.
        /// - `teleportDownLimit`: downward teleport limit in blocks.
        /// - `teleportForwardLimit`: forward teleport limit in blocks.
        /// - `supportedHeightMode`: MATCH_MODEL, REAL_SIZE, or BOTH.
        /// - `bodyTrackersSupported`: accepts body tracker poses.
        /// - `handTrackersSupported`: accepts hand skeleton poses.
        config: String,
    },
    /// BlockDamagePayloadToClient.
    BlockDamage {
        player_uuid: u128,
        block_pos: BlockPos,
        destroy_stage: i32,
    },
    /// VROtherStartTrackingPayloadToClient.
    OtherVrStartTracking {
        player_uuid: u128,
        pose: PoseData,
        body_type: String,
        left_handed: bool,
        rotation_y: f32,
        world_scale: f32,
        full_height: f32,
        gun_angle: f32,
        overlay_focused: bool,
    },
    /// VROtherPoseDataPayloadToClient.
    OtherVrPoseData { player_uuid: u128, pose: PoseData },
    /// VROtherRotationYPayloadToClient.
    OtherVrRotationY { player_uuid: u128, rotation_y: f32 },
    /// VROtherLeftHandedPayloadToClient.
    OtherVrLeftHanded {
        player_uuid: u128,
        left_handed: bool,
    },
    /// VROtherBodyTypePayloadToClient.
    OtherVrBodyType {
        player_uuid: u128,
        body_type: String,
    },
    /// VROtherWorldScalePayloadToClient.
    OtherVrWorldScale { player_uuid: u128, world_scale: f32 },
    /// VROtherGunAnglePayloadToClient.
    OtherGunAngle { player_uuid: u128, gun_angle: f32 },
    /// VROtherFullHeightPayloadToClient.
    OtherVrFullHeight { player_uuid: u128, full_height: f32 },
    /// VROtherOverlayFocusedPayloadToClient.
    OtherVrOverlayFocused {
        player_uuid: u128,
        overlay_focused: bool,
    },
    /// UnknownPayloadToClient with the received ID retained.
    Unknown(u8),
}
impl ToClient {
    /// Ports VisorChannel.handleToClient's ID read and VisorCorePayloadID.readToClient.
    pub fn decode(data: &[u8]) -> Option<Self> {
        let mut buffer = Reader(data);
        let id = buffer.byte()?;
        Some(match PayloadId::from_u8(id) {
            Some(PayloadId::Handshake) => Self::Handshake,
            Some(PayloadId::RotationY) => Self::RotationY {
                rotation_y: buffer.float()?,
            },
            Some(PayloadId::OffhandSlot) => Self::OffhandSlot {
                slot: buffer.int()?,
            },
            Some(PayloadId::ServerSettings) => Self::ServerSettings {
                config: buffer.raw_string(),
            },
            Some(PayloadId::BlockDamage) => Self::BlockDamage {
                player_uuid: buffer.uuid()?,
                block_pos: buffer.block_pos()?,
                destroy_stage: buffer.int()?,
            },
            Some(PayloadId::OtherVrStartTracking) => Self::OtherVrStartTracking {
                player_uuid: buffer.uuid()?,
                pose: PoseData::read(&mut buffer)?,
                body_type: buffer.utf()?,
                left_handed: buffer.boolean()?,
                rotation_y: buffer.float()?,
                world_scale: buffer.float()?,
                full_height: buffer.float()?,
                gun_angle: buffer.float()?,
                overlay_focused: buffer.boolean()?,
            },
            Some(PayloadId::OtherVrPoseData) => Self::OtherVrPoseData {
                player_uuid: buffer.uuid()?,
                pose: PoseData::read(&mut buffer)?,
            },
            Some(PayloadId::OtherVrRotationY) => Self::OtherVrRotationY {
                player_uuid: buffer.uuid()?,
                rotation_y: buffer.float()?,
            },
            Some(PayloadId::OtherVrLeftHanded) => Self::OtherVrLeftHanded {
                player_uuid: buffer.uuid()?,
                left_handed: buffer.boolean()?,
            },
            Some(PayloadId::OtherVrBodyType) => Self::OtherVrBodyType {
                player_uuid: buffer.uuid()?,
                body_type: buffer.utf()?,
            },
            Some(PayloadId::OtherVrWorldScale) => Self::OtherVrWorldScale {
                player_uuid: buffer.uuid()?,
                world_scale: buffer.float()?,
            },
            Some(PayloadId::OtherGunAngle) => Self::OtherGunAngle {
                player_uuid: buffer.uuid()?,
                gun_angle: buffer.float()?,
            },
            Some(PayloadId::OtherVrFullHeight) => Self::OtherVrFullHeight {
                player_uuid: buffer.uuid()?,
                full_height: buffer.float()?,
            },
            Some(PayloadId::OtherVrOverlayFocused) => Self::OtherVrOverlayFocused {
                player_uuid: buffer.uuid()?,
                overlay_focused: buffer.boolean()?,
            },
            _ => Self::Unknown(id),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exercises VisorPayload.write and the VisorCorePayloadID.readToServer dispatch.
    #[test]
    fn vr_visor_proto_to_server_round_trip() {
        let pose = PoseData::read(&mut Reader(&[0; 87])).unwrap();
        let packets = [
            (
                0,
                ToServer::Handshake {
                    vr_active: true,
                    network_version: 5,
                    visor_version: "0.5.0 β".into(),
                },
            ),
            (1, ToServer::RotationY { rotation_y: -45.0 }),
            (2, ToServer::OffhandSlot { slot: 8 }),
            (13, ToServer::FullHeight { full_height: 1.75 }),
            (14, ToServer::PoseData { pose }),
            (
                15,
                ToServer::VrBodyType {
                    body_type: FULL_BODY_TYPE.into(),
                },
            ),
            (16, ToServer::LeftHanded { left_handed: false }),
            (
                17,
                ToServer::ActiveHand {
                    active_hand_main: true,
                },
            ),
            (18, ToServer::WorldScale { world_scale: 2.0 }),
            (19, ToServer::GunAngle { gun_angle: 17.5 }),
            (20, ToServer::Crawling { crawling: true }),
            (21, ToServer::Climbing),
            (
                22,
                ToServer::Teleport {
                    x: 4.0,
                    y: -1.0,
                    z: 2.5,
                },
            ),
            (
                23,
                ToServer::SwingAttack {
                    entity_id: 420,
                    shift_key_down: true,
                    main_hand: false,
                },
            ),
            (
                24,
                ToServer::SwingBlock {
                    block_pos: BlockPos {
                        x: -33554432,
                        y: -64,
                        z: 33554431,
                    },
                    direction: Direction::East,
                    main_hand: true,
                    sequence: 334,
                },
            ),
            (
                25,
                ToServer::OverlayFocused {
                    overlay_focused: true,
                },
            ),
        ];
        for (id, packet) in packets {
            let bytes = packet.encode();
            assert_eq!(bytes[0], id);
            assert_eq!(ToServer::decode(&bytes), Some(packet));
        }
        assert!(ToServer::Unknown.encode().is_empty());
        assert_eq!(ToServer::decode(&[3, 42]), Some(ToServer::Unknown));
        assert_eq!(
            ToServer::Handshake {
                vr_active: true,
                network_version: 5,
                visor_version: "0.5".into()
            }
            .encode(),
            [0, 1, 0, 0, 0, 5, b'0', b'.', b'5']
        );
    }

    /// Exercises SettingsPayloadToClient.read and the ID-only HandshakePayloadToClient.read.
    #[test]
    fn vr_visor_proto_server_settings() {
        let packet = b"\x03twoHandedVR: true\nsupportedMovement: BOTH\nteleportUpLimit: 1\n";
        assert_eq!(
            ToClient::decode(packet),
            Some(ToClient::ServerSettings {
                config: "twoHandedVR: true\nsupportedMovement: BOTH\nteleportUpLimit: 1\n".into(),
            })
        );
        assert_eq!(ToClient::decode(&[0]), Some(ToClient::Handshake));
        assert_eq!(ToClient::decode(&[255, 1]), Some(ToClient::Unknown(255)));
        assert_eq!(ToClient::decode(&[] as &[u8]), None);
    }

    /// Exercises VROtherPoseDataPayloadToClient.read using literal float and mask encodings.
    #[test]
    fn vr_visor_proto_other_vr_pose_data() {
        let mut packet = vec![
            6, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54,
            0x32, 0x10,
        ];
        // x=1, y=0, z=-2, quaternion x=0, y=0.5, z=0, w=1.
        let sample = [
            0x3f, 0x80, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0, 0x3f, 0, 0, 0, 0, 0, 0, 0,
            0x3f, 0x80, 0, 0,
        ];
        for _ in 0..3 {
            packet.extend(sample);
        }
        packet.extend([0x81, 0x40]); // Tracker bits 0 and 13.
        packet.extend(sample);
        packet.extend(sample);
        packet.extend([0x80, 0x80, 0x80, 0x10]); // Left hand bit 25.
        packet.extend(sample);
        packet.push(0); // Right hand has no joints.

        let position = Vec3::new(1.0, 0.0, -2.0);
        let orientation = Quat::from_xyzw(0.0, 0.5, 0.0, 1.0);
        let element = |kind| PoseElement {
            kind,
            position,
            orientation,
        };
        let pose = PoseData {
            hmd: element(BodyPart::Head),
            main_hand: element(BodyPart::MainHand),
            offhand: element(BodyPart::Offhand),
            trackers: PoseTrackers {
                waist: Some(element(BodyPart::Waist)),
                right_shoulder: Some(element(BodyPart::RightShoulder)),
                ..PoseTrackers::default()
            },
            hands: PoseHands {
                left_hand: PoseHand {
                    joints: vec![PoseHandJoint {
                        kind: HandJoint::LittleTip,
                        position,
                        orientation,
                    }],
                },
                right_hand: PoseHand::default(),
            },
        };
        assert_eq!(pose.to_bytes(), &packet[17..]);
        assert_eq!(
            ToClient::decode(&packet),
            Some(ToClient::OtherVrPoseData {
                player_uuid: 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
                pose
            })
        );
        for len in 0..packet.len() {
            assert_eq!(ToClient::decode(&packet[..len]), None);
        }
    }

    /// Exercises FriendlyByteBuf.writeVarInt and readVarInt at the signed-width boundary.
    #[test]
    fn vr_visor_proto_var_int_edge() {
        let mut buffer = Writer::default();
        buffer.var_int(i32::MIN);
        assert_eq!(buffer.0, [0x80, 0x80, 0x80, 0x80, 0x08]);
        assert_eq!(Reader(&buffer.0).var_int(), Some(i32::MIN));
        assert_eq!(Reader(&[0x80; 4]).var_int(), None);
        assert_eq!(Reader(&[0x80, 0x80, 0x80, 0x80, 0x80, 0]).var_int(), None);
    }
}
