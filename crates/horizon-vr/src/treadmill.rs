use glam::{Vec2, Vec3};

/// The most recent treadmill sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct TreadmillView {
    /// Whether the selected provider currently reports an active device, even at rest.
    pub active: bool,
    /// Horizontal gait speed in meters per second.
    pub speed: f32,
    /// Unit gait direction in treadmill body space (right, forward), or zero at rest.
    pub motion: Vec2,
    /// Y-up physical-space velocity in meters per second, before any game-world
    /// rotation. Forward is -Z before sensor yaw is applied. None until the
    /// provider has supplied an orientation, or while disabled.
    pub velocity: Option<Vec3>,
}

pub struct Treadmill {
    #[cfg(windows)]
    provider: Option<windows::Provider>,
    #[cfg(windows)]
    enabled: bool,
    #[cfg(windows)]
    sample: Sample,
}

impl Default for Treadmill {
    fn default() -> Self {
        Self::new()
    }
}

impl Treadmill {
    /// Detects a provider once, in Visor's priority order. Starts enabled.
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            provider: windows::Provider::detect(),
            #[cfg(windows)]
            enabled: true,
            #[cfg(windows)]
            sample: Sample::default(),
        }
    }

    pub fn set_enabled(&mut self, on: bool) {
        #[cfg(windows)]
        if self.enabled != on {
            self.enabled = on;
            if let Some(provider) = &self.provider {
                if on {
                    provider.attach();
                } else {
                    provider.detach();
                    self.sample.idle();
                }
            }
        }
        #[cfg(not(windows))]
        let _ = on;
    }

    /// Updates the selected provider once per frame while enabled.
    pub fn poll(&mut self) {
        #[cfg(windows)]
        if self.enabled
            && let Some(provider) = &mut self.provider
        {
            provider.poll(&mut self.sample);
        }
    }

    pub fn view(&self) -> TreadmillView {
        #[cfg(windows)]
        if self.enabled {
            return self.sample.view();
        }
        // shortcut: non-Windows has no native provider, add bindings when vendor SDKs support it
        TreadmillView::default()
    }
}

#[cfg(windows)]
impl Drop for Treadmill {
    fn drop(&mut self) {
        self.set_enabled(false);
    }
}

#[cfg(any(windows, test))]
#[derive(Default)]
struct Sample {
    active: bool,
    speed: f32,
    motion: Vec2,
    yaw: Option<f32>,
}

#[cfg(any(windows, test))]
impl Sample {
    fn idle(&mut self) {
        self.active = false;
        self.speed = 0.0;
        self.motion = Vec2::ZERO;
    }

    fn view(&self) -> TreadmillView {
        TreadmillView {
            active: self.active,
            speed: self.speed,
            motion: self.motion,
            velocity: self.yaw.map(|yaw| {
                let local = Vec3::new(self.motion.x, 0.0, -self.motion.y) * self.speed;
                glam::Quat::from_rotation_y(yaw) * local
            }),
        }
    }

    fn read_kat(&mut self, data: &KatWalkStatus) {
        if data.connected == 0 {
            self.idle();
            return;
        }
        let x = data.speed_x;
        let z = data.speed_z;
        let magnitude = f64::from(x * x + z * z).sqrt() as f32;
        let (qx, qy, qz, qw) = (data.qx, data.qy, data.qz, data.qw);
        let sin_yaw = 2.0 * (qx * qz + qw * qy);
        let cos_yaw = 1.0 - 2.0 * (qx * qx + qy * qy);
        let yaw = -(f64::from(sin_yaw).atan2(f64::from(cos_yaw)) as f32);
        let (speed, motion) = if magnitude > 1e-4 {
            (magnitude, Vec2::new(x, z) * magnitude.recip())
        } else {
            (0.0, Vec2::ZERO)
        };
        self.read_gait(speed, motion, yaw);
    }

    fn read_legacy(&mut self, data: &WalkerData) {
        let direction = data.direction.wrapping_neg();
        let power = (data.power / 3000.0) as f32;
        let (speed, motion) = if data.moving == 1 && power > 0.0 && direction != 0 {
            (
                power.min(1.0) * 4.0,
                Vec2::new(0.0, direction.signum() as f32),
            )
        } else {
            (0.0, Vec2::ZERO)
        };
        let yaw = -(data.yaw as f32 / 1024.0) * std::f32::consts::TAU;
        self.read_gait(speed, motion, yaw);
    }

    fn read_infinadeck(&mut self, magnitude: f64, running: bool, angle: f64) {
        let (speed, motion) = if running && magnitude > 1e-4 {
            (magnitude as f32, Vec2::Y)
        } else {
            (0.0, Vec2::ZERO)
        };
        self.read_gait(speed, motion, -(angle as f32));
    }

    fn read_gait(&mut self, speed: f32, motion: Vec2, yaw: f32) {
        self.active = true;
        self.speed = speed;
        self.motion = motion;
        // shortcut: sensor yaw uses its original origin, add a yaw offset when wiring recenter
        self.yaw = Some(yaw);
    }
}

#[cfg(any(windows, test))]
// Both KAT records use JNA ALIGN_NONE.
#[repr(C, packed)]
struct KatDeviceDescription {
    device_name: [u8; 64],
    serial_number: [u8; 64],
    pid: i32,
    vid: i32,
    device_type: i32,
    reserved: [u8; 116],
}

#[cfg(any(windows, test))]
#[repr(C, packed)]
struct KatWalkStatus {
    device_name: [u8; 64],
    connected: u8,
    last_update_time_point: f64,
    qx: f32,
    qy: f32,
    qz: f32,
    qw: f32,
    speed_x: f32,
    speed_y: f32,
    speed_z: f32,
    sensor_data: [u8; 21],
    extra_data: [u8; 128],
    reserved: [u8; 134],
}

#[cfg(any(windows, test))]
impl KatWalkStatus {
    fn empty() -> Self {
        // Safety: all fields are integers, floats or arrays of bytes and accept zero bits.
        unsafe { std::mem::zeroed() }
    }
}

// WalkerBase takes five separate out pointers. This is Rust-only storage.
#[cfg(any(windows, test))]
#[derive(Default)]
struct WalkerData {
    yaw: i32,
    power: f64,
    direction: i32,
    moving: i32,
    #[cfg(windows)]
    extra: f32,
}

#[cfg(windows)]
mod windows {
    use super::{KatDeviceDescription, KatWalkStatus, Sample, WalkerData};
    use libloading::Library;

    // JNA Library uses cdecl and maps Java boolean to a 32-bit native integer.
    type JnaBool = i32;

    macro_rules! symbol {
        ($dll:expr, $name:literal, $signature:ty) => {{
            // Safety: the declared signature matches this vendor export's JNA binding.
            // The owning Library stays alive for every call through the copied pointer.
            unsafe { $dll.get::<$signature>($name).ok().map(|symbol| *symbol) }
        }};
    }

    pub(super) enum Provider {
        Kat(Kat),
        Legacy(Legacy),
        Infinadeck(Infinadeck),
    }

    impl Provider {
        pub(super) fn detect() -> Option<Self> {
            // shortcut: system DLL search only, add explicit paths if a vendor install needs them
            // Safety: these names identify installed vendor SDKs whose load hooks may run.
            let kat = unsafe { Library::new("KATNativeSDK.dll") }.ok();
            // shortcut: stop probing at the first supported SDK, probe the rest if
            // provider diagnostics need to report every installed device
            if let Some(kat) = kat.and_then(Kat::detect) {
                return Some(Self::Kat(kat));
            }
            // Safety: WalkerBase is the installed legacy vendor SDK.
            let legacy = unsafe { Library::new("WalkerBase.dll") }.ok();
            if let Some(legacy) = legacy.and_then(Legacy::detect) {
                return Some(Self::Legacy(legacy));
            }
            // Safety: InfinadeckAPI is the installed Infinadeck vendor SDK.
            let infinadeck = unsafe { Library::new("InfinadeckAPI.dll") }.ok()?;
            Infinadeck::detect(infinadeck).map(Self::Infinadeck)
        }

        pub(super) fn poll(&mut self, sample: &mut Sample) {
            // shortcut: native faults lack JNA's exception boundary, use a helper
            // process if a vendor SDK needs crash isolation
            match self {
                Self::Kat(kat) => kat.poll(sample),
                Self::Legacy(legacy) => legacy.poll(sample),
                Self::Infinadeck(infinadeck) => infinadeck.poll(sample),
            }
        }

        pub(super) fn attach(&self) {
            match self {
                Self::Kat(_) => {}
                Self::Legacy(legacy) => legacy.launch(),
                Self::Infinadeck(infinadeck) => {
                    infinadeck.init();
                }
            }
        }

        pub(super) fn detach(&self) {
            match self {
                Self::Kat(kat) => kat.clear_outputs(),
                Self::Legacy(legacy) => {
                    // Safety: Halt takes no arguments and the SDK is still loaded.
                    unsafe { (legacy.halt)() }
                }
                Self::Infinadeck(infinadeck) => {
                    // Safety: DeInitInternal takes no arguments and the SDK is still loaded.
                    unsafe { (infinadeck.deinit)() };
                }
            }
        }
    }

    pub(super) struct Kat {
        dll: Library,
        get_walk_status: unsafe extern "C" fn(*mut KatWalkStatus, *mut u8),
        serial: Box<[u8]>,
        data: KatWalkStatus,
    }

    impl Kat {
        fn detect(dll: Library) -> Option<Self> {
            let count = symbol!(dll, b"DeviceCount", unsafe extern "C" fn() -> i32)?;
            let describe = symbol!(
                dll,
                b"GetDevicesDesc",
                unsafe extern "C" fn(*mut KatDeviceDescription, i32)
            )?;
            let get_walk_status = symbol!(
                dll,
                b"GetWalkStatus",
                unsafe extern "C" fn(*mut KatWalkStatus, *mut u8)
            )?;
            // Safety: all description fields accept zero bits.
            let mut description: KatDeviceDescription = unsafe { std::mem::zeroed() };
            // Safety: DeviceCount takes no arguments and the SDK is loaded.
            let count = unsafe { count() };
            for index in 0..count {
                // Safety: the record is writable and the index is within DeviceCount.
                unsafe { describe(&mut description, index) };
                if description.device_type == 1 {
                    let serial = description
                        .serial_number
                        .into_iter()
                        .take_while(|&byte| byte != 0)
                        .map(|byte| if byte.is_ascii() { byte } else { b'?' })
                        .chain(std::iter::once(0))
                        .collect();
                    return Some(Self {
                        dll,
                        get_walk_status,
                        serial,
                        data: KatWalkStatus::empty(),
                    });
                }
            }
            None
        }

        fn poll(&mut self, sample: &mut Sample) {
            // Safety: the record and NUL-terminated serial stay live for the native call.
            unsafe { (self.get_walk_status)(&mut self.data, self.serial.as_mut_ptr()) };
            sample.read_kat(&self.data);
        }

        fn clear_outputs(&self) {
            let Some(vibrate) = symbol!(self.dll, b"VibrateConst", unsafe extern "C" fn(f32))
            else {
                return;
            };
            // Safety: zero disables vibration on this loaded SDK.
            unsafe { vibrate(0.0) };
            if let Some(led) = symbol!(self.dll, b"LEDConst", unsafe extern "C" fn(f32)) {
                // Safety: zero disables the LED on this loaded SDK.
                unsafe { led(0.0) };
            }
        }
    }

    type GetWalkerData =
        unsafe extern "C" fn(i32, *mut i32, *mut f64, *mut i32, *mut i32, *mut f32) -> JnaBool;

    pub(super) struct Legacy {
        _dll: Library,
        init: unsafe extern "C" fn(i32),
        launch: unsafe extern "C" fn() -> i32,
        halt: unsafe extern "C" fn(),
        get_walker_data: GetWalkerData,
        data: WalkerData,
    }

    impl Legacy {
        fn detect(dll: Library) -> Option<Self> {
            let check = symbol!(dll, b"CheckForLaunch", unsafe extern "C" fn() -> JnaBool)?;
            let provider = Self {
                init: symbol!(dll, b"Init", unsafe extern "C" fn(i32))?,
                launch: symbol!(dll, b"Launch", unsafe extern "C" fn() -> i32)?,
                halt: symbol!(dll, b"Halt", unsafe extern "C" fn())?,
                get_walker_data: symbol!(dll, b"GetWalkerData", GetWalkerData)?,
                data: WalkerData::default(),
                _dll: dll,
            };
            provider.launch();
            // Safety: CheckForLaunch requires no arguments and follows Init/Launch.
            (unsafe { check() } != 0).then_some(provider)
        }

        fn launch(&self) {
            // Safety: Init(1) and Launch are the legacy SDK startup sequence.
            unsafe {
                (self.init)(1);
                (self.launch)();
            }
        }

        fn poll(&mut self, sample: &mut Sample) {
            let data = &mut self.data;
            // Safety: walker 0 is the legacy provider's slot and each out pointer
            // refers to live, writable storage of the correct type.
            // AtumVR deliberately ignores the returned boolean.
            unsafe {
                (self.get_walker_data)(
                    0,
                    &mut data.yaw,
                    &mut data.power,
                    &mut data.direction,
                    &mut data.moving,
                    &mut data.extra,
                );
            }
            sample.read_legacy(data);
        }
    }

    pub(super) struct Infinadeck {
        _dll: Library,
        init: unsafe extern "C" fn(*mut i32, JnaBool) -> i32,
        deinit: unsafe extern "C" fn() -> i32,
        connected: unsafe extern "C" fn() -> JnaBool,
        running: unsafe extern "C" fn() -> JnaBool,
        angle: unsafe extern "C" fn() -> f64,
        magnitude: unsafe extern "C" fn() -> f64,
    }

    impl Infinadeck {
        fn detect(dll: Library) -> Option<Self> {
            let provider = Self {
                init: symbol!(
                    dll,
                    b"InitInternal",
                    unsafe extern "C" fn(*mut i32, JnaBool) -> i32
                )?,
                deinit: symbol!(dll, b"DeInitInternal", unsafe extern "C" fn() -> i32)?,
                connected: symbol!(dll, b"CheckConnection", unsafe extern "C" fn() -> JnaBool)?,
                running: symbol!(
                    dll,
                    b"GetTreadmillRunState",
                    unsafe extern "C" fn() -> JnaBool
                )?,
                angle: symbol!(dll, b"GetFloorSpeedAngle", unsafe extern "C" fn() -> f64)?,
                magnitude: symbol!(
                    dll,
                    b"GetFloorSpeedMagnitude",
                    unsafe extern "C" fn() -> f64
                )?,
                _dll: dll,
            };
            provider.init().then_some(provider)
        }

        fn init(&self) -> bool {
            let mut error = 0;
            // Safety: InitInternal receives a writable error code and a JNA boolean.
            unsafe { (self.init)(&mut error, 0) };
            if error != 0 {
                // Safety: the same error slot remains writable for the fallback call.
                unsafe { (self.init)(&mut error, -1) };
            }
            error == 0
        }

        fn poll(&self, sample: &mut Sample) {
            // Safety: the loaded connection query takes no arguments.
            if unsafe { (self.connected)() } == 0 {
                sample.idle();
                return;
            }
            // Safety: the loaded read-only queries take no arguments and follow a connection check.
            let (magnitude, running, angle) =
                unsafe { ((self.magnitude)(), (self.running)() != 0, (self.angle)()) };
            sample.read_infinadeck(magnitude, running, angle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn vr_treadmill_kat_layout() {
        assert_eq!(size_of::<KatDeviceDescription>(), 256);
        assert_eq!(align_of::<KatDeviceDescription>(), 1);
        assert_eq!(offset_of!(KatDeviceDescription, serial_number), 64);
        assert_eq!(offset_of!(KatDeviceDescription, pid), 128);
        assert_eq!(offset_of!(KatDeviceDescription, vid), 132);
        assert_eq!(offset_of!(KatDeviceDescription, device_type), 136);
        assert_eq!(offset_of!(KatDeviceDescription, reserved), 140);

        assert_eq!(size_of::<KatWalkStatus>(), 384);
        assert_eq!(align_of::<KatWalkStatus>(), 1);
        assert_eq!(offset_of!(KatWalkStatus, connected), 64);
        assert_eq!(offset_of!(KatWalkStatus, last_update_time_point), 65);
        assert_eq!(offset_of!(KatWalkStatus, qx), 73);
        assert_eq!(offset_of!(KatWalkStatus, qw), 85);
        assert_eq!(offset_of!(KatWalkStatus, speed_x), 89);
        assert_eq!(offset_of!(KatWalkStatus, speed_z), 97);
        assert_eq!(offset_of!(KatWalkStatus, sensor_data), 101);
        assert_eq!(offset_of!(KatWalkStatus, extra_data), 122);
        assert_eq!(offset_of!(KatWalkStatus, reserved), 250);
    }

    #[test]
    fn vr_treadmill_kat_gait_and_disconnect() {
        let mut sample = Sample::default();
        assert_eq!(sample.view().velocity, None);
        let mut data = KatWalkStatus {
            connected: 1,
            qw: 1.0,
            speed_x: 3.0,
            speed_y: 8.0,
            speed_z: 4.0,
            ..KatWalkStatus::empty()
        };
        sample.read_kat(&data);
        let view = sample.view();
        assert!(view.active);
        assert_eq!(view.speed, 5.0);
        assert!(view.motion.abs_diff_eq(Vec2::new(0.6, 0.8), 1e-6));
        assert!(
            view.velocity
                .unwrap()
                .abs_diff_eq(Vec3::new(3.0, 0.0, -4.0), 1e-6)
        );

        data.connected = 0;
        sample.read_kat(&data);
        let view = sample.view();
        assert!(!view.active);
        assert_eq!(view.speed, 0.0);
        assert_eq!(view.motion, Vec2::ZERO);
        assert_eq!(view.velocity, Some(Vec3::ZERO));
    }

    #[test]
    fn vr_treadmill_legacy_power_direction_and_yaw() {
        let mut sample = Sample::default();
        sample.read_legacy(&WalkerData {
            yaw: 256,
            power: 6000.0,
            direction: -1,
            moving: 1,
            ..WalkerData::default()
        });
        let view = sample.view();
        assert!(view.active);
        assert_eq!(view.speed, 4.0);
        assert_eq!(view.motion, Vec2::Y);
        assert!(view.velocity.unwrap().abs_diff_eq(Vec3::X * 4.0, 1e-6));
    }

    #[test]
    fn vr_treadmill_infinadeck_run_state_and_angle() {
        let mut sample = Sample::default();
        let angle = std::f64::consts::FRAC_PI_2;
        sample.read_infinadeck(2.0, true, angle);
        let view = sample.view();
        assert!(view.active);
        assert_eq!(view.speed, 2.0);
        assert_eq!(view.motion, Vec2::Y);
        assert!(view.velocity.unwrap().abs_diff_eq(Vec3::X * 2.0, 1e-6));

        sample.read_infinadeck(2.0, false, angle);
        let view = sample.view();
        assert!(view.active);
        assert_eq!(view.speed, 0.0);
        assert_eq!(view.motion, Vec2::ZERO);
        assert_eq!(view.velocity, Some(Vec3::ZERO));
    }
}
