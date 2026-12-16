use super::{RUNNING, xr};
use glam::{Quat, Vec3};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use xr::sys::{self, Handle};

type Joint = Option<(Vec3, Quat)>;
type Hands = [Option<[Joint; 26]>; 2];
type Body = [Joint; 14];
type Session = xr::Session<xr::Vulkan>;

static HAND_ENABLED: AtomicBool = AtomicBool::new(false);
static BODY_ENABLED: AtomicBool = AtomicBool::new(false);

// Visor's network order. FB's lower-body indices exist only in the META joint set.
const ROLES: [(&str, usize); 14] = [
    ("waist", 0),
    ("chest", 5),
    ("left_foot", 76),
    ("right_foot", 83),
    ("left_ankle", 73),
    ("right_ankle", 80),
    ("left_knee", 71),
    ("right_knee", 78),
    ("left_wrist", 19),
    ("right_wrist", 45),
    ("left_elbow", 11),
    ("right_elbow", 16),
    ("left_shoulder", 8),
    ("right_shoulder", 13),
];

pub fn set_hand_tracking_enabled(on: bool) {
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    HAND_ENABLED.store(on, Ordering::Relaxed);
    if let Some(run) = running.as_mut() {
        run.tracking.configure(&run.session);
    }
}

pub fn set_body_tracking_enabled(on: bool) {
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    BODY_ENABLED.store(on, Ordering::Relaxed);
    if let Some(run) = running.as_mut() {
        run.tracking.configure(&run.session);
    }
}

/// The latest room-space hand joints in [left, right] order, independent of handedness.
/// Each active hand has 26 slots in XR_EXT_hand_tracking order, starting with the palm.
pub fn hand_joints() -> Hands {
    RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|run| run.active && run.focused)
        .map_or([None; 2], |run| run.tracking.hands)
}

/// The latest room-space tracker poses in Visor's order: waist, chest, then left/right
/// pairs for feet, ankles, knees, wrists, elbows and shoulders.
pub fn body_trackers() -> Body {
    RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|run| run.active && run.focused && run.tracking.body_enabled)
        .map_or([None; 14], |run| {
            let mut body = run.tracking.body;
            // XRBody collects the hand provider last, so a valid hand wrist wins.
            for (side, hand) in run.tracking.hands.iter().enumerate() {
                if let Some(wrist) = hand.and_then(|joints| joints[1]) {
                    body[8 + side] = Some(wrist);
                }
            }
            body
        })
}

pub(super) fn enable_extensions(enabled: &mut xr::ExtensionSet, available: &xr::ExtensionSet) {
    enabled.ext_hand_tracking = available.ext_hand_tracking;
    enabled.htcx_vive_tracker_interaction = available.htcx_vive_tracker_interaction;
    enabled.fb_body_tracking = available.fb_body_tracking;
    enabled.ext_hand_tracking_data_source =
        enabled.ext_hand_tracking && available.ext_hand_tracking_data_source;
    enabled.meta_body_tracking_full_body =
        enabled.fb_body_tracking && available.meta_body_tracking_full_body;
    enabled.meta_body_tracking_fidelity =
        enabled.fb_body_tracking && available.meta_body_tracking_fidelity;
}

pub(super) struct Tracking {
    vive: Option<Vive>,
    hand_supported: bool,
    body_supported: bool,
    full_body: bool,
    hand_enabled: bool,
    body_enabled: bool,
    hand_trackers: [Option<xr::HandTracker>; 2],
    fb: Option<FbTracker>,
    hands: Hands,
    body: Body,
}

impl Tracking {
    pub(super) fn new(
        session: &Session,
        system: xr::SystemId,
        gameplay: Option<&xr::ActionSet>,
    ) -> Self {
        let instance = session.instance();
        let exts = instance.exts();
        let mut vive = exts.htcx_vive_tracker_interaction.and_then(|_| {
            Vive::new(session)
                .map_err(|e| log::warn!("Horizon VR: Vive trackers off, {e}"))
                .ok()
        });
        let sets: Vec<_> = gameplay
            .into_iter()
            .chain(vive.iter().map(|v| &v.set))
            .collect();
        if !sets.is_empty()
            && let Err(error) = session.attach_action_sets(&sets)
        {
            log::warn!("Horizon VR: action sets unavailable, {error}");
            vive = None;
        }
        Self {
            vive,
            hand_supported: exts.ext_hand_tracking.is_some()
                && instance.supports_hand_tracking(system).unwrap_or(false),
            body_supported: exts.fb_body_tracking.is_some() && supports_body(instance, system),
            full_body: exts.meta_body_tracking_full_body.is_some(),
            hand_enabled: false,
            body_enabled: false,
            hand_trackers: [None, None],
            fb: None,
            hands: [None; 2],
            body: [None; 14],
        }
    }

    pub(super) fn configure(&mut self, session: &Session) {
        let hand_enabled = HAND_ENABLED.load(Ordering::Relaxed);
        if self.hand_enabled != hand_enabled {
            self.hand_enabled = hand_enabled;
            self.hands = [None; 2];
            self.hand_trackers = if hand_enabled && self.hand_supported {
                [xr::Hand::LEFT, xr::Hand::RIGHT].map(|hand| create_hand(session, hand))
            } else {
                [None, None]
            };
        }
        let body_enabled = BODY_ENABLED.load(Ordering::Relaxed);
        if self.body_enabled != body_enabled {
            self.body_enabled = body_enabled;
            self.body = [None; 14];
            self.fb = if body_enabled && self.body_supported {
                FbTracker::new(session, &mut self.full_body)
            } else {
                None
            };
        }
    }

    pub(super) fn sync_actions(
        &self,
        session: &Session,
        gameplay: Option<&xr::ActionSet>,
    ) -> xr::Result<()> {
        let vive = self
            .vive
            .as_ref()
            .filter(|_| self.body_enabled)
            .map(|v| &v.set);
        match (gameplay, vive) {
            (Some(gameplay), Some(vive)) => session.sync_actions(&[
                xr::ActiveActionSet::new(gameplay),
                xr::ActiveActionSet::new(vive),
            ]),
            (Some(set), None) | (None, Some(set)) => {
                session.sync_actions(&[xr::ActiveActionSet::new(set)])
            }
            (None, None) => Ok(()),
        }
    }

    pub(super) fn locate(
        &mut self,
        session: &Session,
        space: &xr::Space,
        time: xr::Time,
        focused: bool,
        synced: bool,
    ) {
        self.hands = [None; 2];
        self.body = [None; 14];
        if !focused {
            return;
        }
        self.hands = self.hand_trackers.each_ref().map(|tracker| {
            let joints = space.locate_hand_joints(tracker.as_ref()?, time).ok()??;
            Some(joints.map(|j| valid_pose(j.location_flags, j.pose)))
        });
        if !self.body_enabled {
            return;
        }
        if synced && let Some(vive) = &self.vive {
            self.body = vive.locate(session, space, time);
        }
        if let Some(fb) = &self.fb {
            let joints = fb.locate(space, time);
            // XRBody collects FB after Vive, overwriting only the joints it supplies.
            for (slot, joint) in self.body.iter_mut().zip(joints) {
                *slot = joint.or(*slot);
            }
        }
    }
}

fn create_hand(session: &Session, hand: xr::Hand) -> Option<xr::HandTracker> {
    let exts = session.instance().exts();
    if exts.ext_hand_tracking_data_source.is_none() {
        return session.create_hand_tracker(hand).ok();
    }
    let mut sources = [
        sys::HandTrackingDataSourceEXT::UNOBSTRUCTED,
        sys::HandTrackingDataSourceEXT::CONTROLLER,
    ];
    let source_info = sys::HandTrackingDataSourceInfoEXT {
        ty: sys::HandTrackingDataSourceInfoEXT::TYPE,
        next: ptr::null(),
        requested_data_source_count: sources.len() as u32,
        requested_data_sources: sources.as_mut_ptr(),
    };
    let info = sys::HandTrackerCreateInfoEXT {
        ty: sys::HandTrackerCreateInfoEXT::TYPE,
        next: ptr::from_ref(&source_info).cast(),
        hand,
        hand_joint_set: sys::HandJointSetEXT::DEFAULT,
    };
    let mut handle = sys::HandTrackerEXT::NULL;
    let create = exts.ext_hand_tracking.as_ref()?.create_hand_tracker;
    // Safety: both chained inputs and the output live through the call. The wrapper owns the handle.
    unsafe {
        let result = create(session.as_raw(), &info, &mut handle);
        (result.into_raw() >= 0).then(|| xr::HandTracker::from_raw(session, handle))
    }
}

struct Vive {
    set: xr::ActionSet,
    pose: xr::Action<xr::Posef>,
    spaces: Vec<(xr::Path, xr::Space)>,
}

impl Vive {
    fn new(session: &Session) -> xr::Result<Self> {
        let instance = session.instance();
        let set = instance.create_action_set("vive_trackers", "Vive Trackers", 0)?;
        let paths = ROLES.map(|(role, _)| format!("/user/vive_tracker_htcx/role/{role}"));
        let roles = paths
            .iter()
            .map(|p| instance.string_to_path(p))
            .collect::<xr::Result<Vec<_>>>()?;
        let pose = set.create_action("tracker.pose", "Tracker Pose", &roles)?;
        let bindings = paths
            .iter()
            .map(|p| {
                instance
                    .string_to_path(&format!("{p}/input/grip/pose"))
                    .map(|path| xr::Binding::new(&pose, path))
            })
            .collect::<xr::Result<Vec<_>>>()?;
        instance.suggest_interaction_profile_bindings(
            instance.string_to_path("/interaction_profiles/htc/vive_tracker_htcx")?,
            &bindings,
        )?;
        let spaces = roles
            .into_iter()
            .map(|role| {
                pose.create_space(session, role, xr::Posef::IDENTITY)
                    .map(|space| (role, space))
            })
            .collect::<xr::Result<Vec<_>>>()?;
        Ok(Self { set, pose, spaces })
    }

    fn locate(&self, session: &Session, base: &xr::Space, time: xr::Time) -> Body {
        std::array::from_fn(|i| {
            let (role, space) = &self.spaces[i];
            if !self.pose.is_active(session, *role).ok()? {
                return None;
            }
            let location = space.locate(base, time).ok()?;
            // AtumVR's pose action supplies identity while an active role lacks a valid pose.
            valid_pose(location.location_flags, location.pose)
                .or(Some((Vec3::ZERO, Quat::IDENTITY)))
        })
    }
}

fn supports_body(instance: &xr::Instance, system: xr::SystemId) -> bool {
    let mut body = sys::SystemBodyTrackingPropertiesFB {
        ty: sys::SystemBodyTrackingPropertiesFB::TYPE,
        next: ptr::null_mut(),
        supports_body_tracking: false.into(),
    };
    let mut props = sys::SystemProperties::out(ptr::from_mut(&mut body).cast());
    // Safety: props and its chained output have the runtime's layout and live through the call.
    let result = unsafe {
        (instance.fp().get_system_properties)(instance.as_raw(), system, props.as_mut_ptr())
    };
    result.into_raw() >= 0 && bool::from(body.supports_body_tracking)
}

struct FbTracker {
    handle: sys::BodyTrackerFB,
    session: Session,
    joint_count: usize,
}

impl FbTracker {
    fn new(session: &Session, full_body: &mut bool) -> Option<Self> {
        let exts = session.instance().exts();
        let fp = exts.fb_body_tracking.as_ref()?;
        let mut info = sys::BodyTrackerCreateInfoFB {
            ty: sys::BodyTrackerCreateInfoFB::TYPE,
            next: ptr::null(),
            body_joint_set: if *full_body {
                sys::BodyJointSetFB::FULL_BODY_M
            } else {
                sys::BodyJointSetFB::DEFAULT
            },
        };
        let mut handle = sys::BodyTrackerFB::NULL;
        // Safety: the extension is loaded, the session is live, and the inputs and output
        // are valid for the call. A successful handle is owned by FbTracker.
        unsafe {
            let mut result = (fp.create_body_tracker)(session.as_raw(), &info, &mut handle);
            if result.into_raw() < 0 && *full_body {
                *full_body = false;
                info.body_joint_set = sys::BodyJointSetFB::DEFAULT;
                result = (fp.create_body_tracker)(session.as_raw(), &info, &mut handle);
            }
            if result.into_raw() < 0 {
                log::warn!("Horizon VR: FB body tracking off, {result}");
                return None;
            }
            if let Some(fidelity) = &exts.meta_body_tracking_fidelity {
                (fidelity.request_body_tracking_fidelity)(
                    handle,
                    sys::BodyTrackingFidelityMETA::HIGH,
                );
            }
        }
        Some(Self {
            handle,
            session: session.clone(),
            joint_count: if *full_body { 84 } else { 70 },
        })
    }

    fn locate(&self, space: &xr::Space, time: xr::Time) -> Body {
        let mut joints = [sys::BodyJointLocationFB::default(); 84];
        let info = sys::BodyJointsLocateInfoFB {
            ty: sys::BodyJointsLocateInfoFB::TYPE,
            next: ptr::null(),
            base_space: space.as_raw(),
            time,
        };
        let mut output = sys::BodyJointLocationsFB {
            ty: sys::BodyJointLocationsFB::TYPE,
            next: ptr::null_mut(),
            is_active: false.into(),
            confidence: 0.0,
            joint_count: self.joint_count as u32,
            joint_locations: joints.as_mut_ptr(),
            skeleton_changed_count: 0,
            time,
        };
        let fp = self
            .session
            .instance()
            .exts()
            .fb_body_tracking
            .as_ref()
            .unwrap();
        // Safety: the tracker and base space belong to the same live session, and joints
        // has room for the joint set selected at creation.
        let result = unsafe { (fp.locate_body_joints)(self.handle, &info, &mut output) };
        if result.into_raw() < 0 || !bool::from(output.is_active) {
            return [None; 14];
        }
        map_fb(&joints[..self.joint_count])
    }
}

impl Drop for FbTracker {
    fn drop(&mut self) {
        let fp = self
            .session
            .instance()
            .exts()
            .fb_body_tracking
            .as_ref()
            .unwrap();
        // Safety: this object owns the handle and keeps the session alive.
        unsafe { (fp.destroy_body_tracker)(self.handle) };
    }
}

fn map_fb(joints: &[sys::BodyJointLocationFB]) -> Body {
    ROLES.map(|(_, index)| {
        let joint = joints.get(index)?;
        valid_pose(joint.location_flags, joint.pose)
    })
}

fn valid_pose(flags: xr::SpaceLocationFlags, pose: xr::Posef) -> Joint {
    if !flags.contains(
        xr::SpaceLocationFlags::POSITION_VALID | xr::SpaceLocationFlags::ORIENTATION_VALID,
    ) {
        return None;
    }
    let pose = super::Pose::from_xr(pose);
    Some((
        Vec3::from_array(pose.position),
        Quat::from_array(pose.orientation),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vr_body_tracking_fb_roles_and_validity() {
        let mut joints = std::array::from_fn::<_, 84, _>(|i| sys::BodyJointLocationFB {
            location_flags: xr::SpaceLocationFlags::POSITION_VALID
                | xr::SpaceLocationFlags::ORIENTATION_VALID,
            pose: xr::Posef {
                position: xr::Vector3f {
                    x: i as f32,
                    y: 0.0,
                    z: 0.0,
                },
                ..xr::Posef::IDENTITY
            },
        });
        let indices = |joints: &[sys::BodyJointLocationFB]| {
            map_fb(joints).map(|joint| joint.map(|(p, _)| p.x as usize))
        };
        assert_eq!(
            indices(&joints),
            [0, 5, 76, 83, 73, 80, 71, 78, 19, 45, 11, 16, 8, 13].map(Some)
        );
        joints[19].location_flags = xr::SpaceLocationFlags::POSITION_VALID;
        assert_eq!(
            indices(&joints[..70]),
            [
                Some(0),
                Some(5),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(45),
                Some(11),
                Some(16),
                Some(8),
                Some(13),
            ]
        );
    }
}
