//! ImmersiveMC's settings (hammy275, LGPL-3.0: `common/config/ActiveConfig.java`,
//! `ClientActiveConfig.java`, `client/config/screen/*`), saved in `immersivemc.txt`. The page
//! "ImmersiveMC" is in the pause menu, VR or not, once the installer installed it
//! (`immersivemc.installed:true`); until then it shows nowhere.
use horizon_hooks::pages::{Act, Label, Page, Place, Row};
use horizon_hooks::settings::Store;
use std::sync::Mutex;

/// The per-immersive switches (`ActiveConfig.use*Immersive`), in the page's order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Im {
    Anvil,
    Barrel,
    Beacon,
    Brewing,
    Chest,
    Crafting,
    EnchantingTable,
    Furnace,
    Grindstone,
    Hopper,
    Lectern,
    Shulker,
    SmithingTable,
    Bag,
    Armor,
    Button,
    Campfire,
    Cauldron,
    BottleBucket,
    ChiseledBookshelf,
    Door,
    Jukebox,
    Lever,
    Pet,
    RangedGrab,
    Repeater,
    Throw,
    Trapdoor,
    Vault,
    WrittenBook,
    FeedAnimals,
}

/// (switch, file key, ImmersiveMC's label key).
const SWITCHES: [(Im, &str, &str); 31] = [
    (Im::Anvil, "useAnvilImmersive", "config.immersivemc.anvil"),
    (Im::Barrel, "useBarrelImmersive", "config.immersivemc.barrel"),
    (Im::Beacon, "useBeaconImmersive", "config.immersivemc.beacon"),
    (Im::Brewing, "useBrewingStandImmersive", "config.immersivemc.brewing"),
    (Im::Chest, "useChestImmersive", "config.immersivemc.chest"),
    (Im::Crafting, "useCraftingTableImmersive", "config.immersivemc.crafting"),
    (Im::EnchantingTable, "useEnchantingTableImmersive", "config.immersivemc.enchanting_table"),
    (Im::Furnace, "useFurnaceImmersive", "config.immersivemc.furnace"),
    (Im::Grindstone, "useGrindstoneImmersive", "config.immersivemc.grindstone"),
    (Im::Hopper, "useHopperImmersive", "config.immersivemc.hopper"),
    (Im::Lectern, "useLecternImmersive", "config.immersivemc.lectern"),
    (Im::Shulker, "useShulkerImmersive", "config.immersivemc.shulker"),
    (Im::SmithingTable, "useSmithingTableImmersive", "config.immersivemc.smithing_table"),
    (Im::Bag, "useBagImmersive", "config.immersivemc.backpack_button"),
    (Im::Armor, "useArmorImmersive", "config.immersivemc.armor"),
    (Im::Button, "useButtonImmersive", "config.immersivemc.button"),
    (Im::Campfire, "useCampfireImmersive", "config.immersivemc.campfire"),
    (Im::Cauldron, "useCauldronImmersive", "config.immersivemc.cauldron"),
    (Im::BottleBucket, "useBucketAndBottleImmersive", "config.immersivemc.bottle_bucket"),
    (Im::ChiseledBookshelf, "useChiseledBookshelfImmersive", "config.immersivemc.chiseled_bookshelf"),
    (Im::Door, "useDoorImmersive", "config.immersivemc.door"),
    (Im::Jukebox, "useJukeboxImmersive", "config.immersivemc.jukebox"),
    (Im::Lever, "useLeverImmersive", "config.immersivemc.lever"),
    (Im::Pet, "allowPetting", "config.immersivemc.pet"),
    (Im::RangedGrab, "useRangedGrabImmersive", "config.immersivemc.ranged_grab"),
    (Im::Repeater, "useRepeaterImmersive", "config.immersivemc.repeater"),
    (Im::Throw, "useThrowingImmersive", "config.immersivemc.throw"),
    (Im::Trapdoor, "useTrapdoorImmersive", "config.immersivemc.trapdoor"),
    (Im::Vault, "useTrialVaultImmersive", "config.immersivemc.vault"),
    (Im::WrittenBook, "useWrittenBookImmersive", "config.immersivemc.written_book"),
    (Im::FeedAnimals, "useFeedingAnimalsImmersive", "config.immersivemc.animals"),
];

/// `CrouchMode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Crouch {
    /// Crouching swaps whole stacks; standing puts one item in.
    SwapAll,
    /// Crouching skips the immersives: the block's own use, as without ImmersiveMC.
    Bypass,
    None,
}

/// `PlacementGuideMode`: what marks where an item goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Guide {
    Cube,
    Outline,
    Off,
}

/// `BackpackMode`: the bag's model and whether `bagColor` tints it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BagMode {
    Bundle,
    BundleColorable,
    Original,
    OriginalLowDetail,
}
impl BagMode {
    pub(crate) fn colorable(self) -> bool {
        self != BagMode::Bundle
    }
}

/// `ItemGuidePreset`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Preset {
    Gray,
    Classic,
    PrideFlag,
    Custom,
}

/// `ItemGuidePreset.PrideFlag`'s colours.
pub(crate) const PRIDE_FLAGS: [(&str, &[u32]); 8] = [
    ("pride", &[0xE40303, 0xFF8C00, 0xFFED00, 0x008026, 0x24408E, 0x732982]),
    ("asexual", &[0x000000, 0xA3A3A3, 0xFFFFFF, 0x800080]),
    ("bisexual", &[0xD60270, 0xD60270, 0x9B4F96, 0x0038A8, 0x0038A8]),
    ("gay", &[0x078D70, 0x26CEAA, 0x98E8C1, 0xFFFFFF, 0x7BADE2, 0x5049CC, 0x3D1A78]),
    ("lesbian", &[0xD52D00, 0xEF7627, 0xFF9A56, 0xFFFFFF, 0xD162A4, 0xB55690, 0xA30262]),
    ("nonbinary", &[0xFCF434, 0xFFFFFF, 0x9C59D1, 0x2C2C2C]),
    ("pansexual", &[0xFF218C, 0xFFD800, 0x21B1FF]),
    ("transgender", &[0x5BCEFA, 0xF5A9B8, 0xFFFFFF, 0xF5A9B8, 0x5BCEFA]),
];

/// `ReachBehindBackpackMode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Reach {
    BehindBack,
    OverShoulder,
    Both,
    None,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct ImSettings {
    /// Written by the installer's "Install ImmersiveMC": the page and the immersives exist.
    pub installed: bool,
    /// ImmersiveMC on or off (the installer turns it on).
    pub enabled: bool,
    on: [bool; 31],
    /// `disableImmersiveMCOutsideVR`.
    pub vr_only: bool,
    /// `doVRControllerRumble`.
    pub rumble: bool,
    /// `rangedGrabRange`: blocks, or -1 for the reach (`use_pick_range`).
    pub ranged_grab_range: i32,
    /// `textScale`.
    pub text_scale: f32,
    /// `placementGuideMode`, `itemGuideSize`, `itemGuideSelectedSize`.
    pub guide: Guide,
    pub guide_size: f32,
    pub guide_selected_size: f32,
    /// `itemGuidePreset`'s colours (ARGB), empty then selected: GRAY or CLASSIC.
    /// `crouchMode`.
    pub crouch: Crouch,
    /// `disableVanillaInteractionsForSupportedImmersives`: the laser's or mouse's use on a
    /// supported block opens its immersive, not its screen.
    pub disable_vanilla: bool,
    /// `reachBehindBagMode`, `swapBagHand`, `requireTriggerForBagOpen`.
    pub reach: Reach,
    pub swap_bag_hand: bool,
    pub bag_trigger: bool,
    /// The "Ranged Grab" key (`ImmersiveMC.RANGED_GRAB_KEY`), unbound by default.
    pub grab_key: String,
    /// `itemGuidePreset`, `itemGuidePrideFlag`, `colorPresetAlpha`,
    /// `colorPresetSelectedAlpha`, `multiColorPresetTransitionTimeMS`, and `CUSTOM`'s colours.
    pub preset: Preset,
    pub pride_flag: usize,
    pub alpha: u32,
    pub selected_alpha: u32,
    pub transition_ms: u32,
    /// `colorPresetRangedGrabSize`: the pride flags' ranged grab alpha (the dust's size).
    pub grab_alpha: u32,
    /// `itemGuideCustomColorData`: empty, selected and ranged grab colour lists (ARGB).
    pub custom: [Vec<u32>; 3],
    /// `autoCenterBrewingStandImmersive`, `autoCenterFurnaceImmersive`.
    pub center_brewing: bool,
    pub center_furnace: bool,
    /// `rightClickChestInteractions`: chests open on a use, not a lid lifted by hand.
    pub right_click_chest: bool,
    /// `spinSomeImmersiveOutputs`.
    pub spin_outputs: bool,
    /// `allowPettingAnythingLiving`.
    pub pet_any: bool,
    /// `rightClickImmersiveInteractionsInVR`: the laser's use presses the slot it points at.
    pub right_click_vr: bool,
    /// `dontAutoStepOnImmersiveBlocksInVR`.
    pub no_step_up: bool,
    /// `compatFor3dResourcePacks`: the furnace's slots 1/16 further out.
    pub compat_3d: bool,
    /// `useGrabBeaconInVR`, `useGrindMotionGrindstoneInVR`.
    pub grab_beacon: bool,
    pub grind_motion: bool,
    /// `bagMode`, `bagColor` (RGB).
    pub bag_mode: BagMode,
    pub bag_color: u32,
}

/// `ItemGuidePreset.GRAY` (ImmersiveMC's default) and `CLASSIC`'s cyan and green at the
/// presets' `colorPresetAlpha` / `colorPresetSelectedAlpha` (0x7F / 0xCF; CLASSIC's own is
/// 0x33): the look of ImmersiveMC's crafting table, used here by default.
pub(crate) const GRAY: (u32, u32) = (0x638b_8b8b, 0x7fc5_c5c5);
pub(crate) const CLASSIC: (u32, u32) = (0x7f00_ffff, 0xcf00_ff00);
/// The presets' `rangedGrabColors`: GRAY's, then CLASSIC's (`new RGBA(0x00ffff)`, alpha 0).
const GRAY_GRAB: u32 = 0x7fc5_c5c5;
const CLASSIC_GRAB: u32 = 0x0000_ffff;

impl Default for ImSettings {
    fn default() -> Self {
        ImSettings {
            installed: false,
            enabled: false,
            on: [true; 31],
            vr_only: false,
            rumble: true,
            ranged_grab_range: 8,
            grab_alpha: 0xFF,
            text_scale: 1.0,
            guide: Guide::Cube,
            guide_size: 1.0,
            guide_selected_size: 1.0,
            crouch: Crouch::SwapAll,
            disable_vanilla: false,
            reach: Reach::BehindBack,
            swap_bag_hand: false,
            bag_trigger: true,
            grab_key: "key.keyboard.unknown".into(),
            preset: Preset::Classic,
            pride_flag: 0,
            alpha: 0x7F,
            selected_alpha: 0xCF,
            transition_ms: 5000,
            // `ItemGuideColorData.DEFAULT_CUSTOM`: GRAY's.
            custom: [vec![GRAY.0], vec![GRAY.1], vec![GRAY_GRAB]],
            center_brewing: false,
            center_furnace: false,
            right_click_chest: false,
            spin_outputs: true,
            pet_any: false,
            right_click_vr: false,
            no_step_up: true,
            compat_3d: false,
            grab_beacon: true,
            grind_motion: true,
            bag_mode: BagMode::Bundle,
            bag_color: 11901820,
        }
    }
}

impl ImSettings {
    pub(crate) fn on(&self, im: Im) -> bool {
        SWITCHES.iter().position(|s| s.0 == im).is_some_and(|i| self.on[i])
    }
    /// The guides' colours now (ARGB), empty, hovered and ranged grab
    /// (`ClientRenderSubscriber.setRenderColors`): each list fades from one colour to the
    /// next, `transition_ms` each.
    pub(crate) fn guide_colors(&self, now_ms: u64) -> (u32, u32, u32) {
        let t = u64::from(self.transition_ms.max(1));
        // `updateColor` / `avgColorTransition`: per channel, truncated.
        let cycle = |colors: &[u32]| -> u32 {
            let Some(&first) = colors.first() else { return 0 };
            if colors.len() == 1 {
                return first;
            }
            let i = (now_ms / t) as usize % colors.len();
            let f = (now_ms % t) as f32 / t as f32;
            let (a, b) = (colors[i], colors[(i + 1) % colors.len()]);
            [24, 16, 8, 0].into_iter().fold(0, |acc, sh| {
                let (x, y) = ((a >> sh & 0xFF) as f32, (b >> sh & 0xFF) as f32);
                acc | ((x * (1.0 - f) + y * f) as u32 & 0xFF) << sh
            })
        };
        match self.preset {
            Preset::Gray => (GRAY.0, GRAY.1, GRAY_GRAB),
            Preset::Classic => (CLASSIC.0, CLASSIC.1, CLASSIC_GRAB),
            Preset::Custom => (cycle(&self.custom[0]), cycle(&self.custom[1]), cycle(&self.custom[2])),
            Preset::PrideFlag => {
                let flag = PRIDE_FLAGS[self.pride_flag % PRIDE_FLAGS.len()].1;
                // `MultiColorPresetHolder`: the stripes at `colorPresetAlpha`,
                // `colorPresetSelectedAlpha` and `colorPresetRangedGrabSize` (0xFF).
                let with = |a: u32| flag.iter().map(|c| a << 24 | c).collect::<Vec<_>>();
                (cycle(&with(self.alpha)), cycle(&with(self.selected_alpha)), cycle(&with(self.grab_alpha)))
            }
        }
    }
}

static SETTINGS: Mutex<Option<ImSettings>> = Mutex::new(None);

/// Installed and on (an old `vr.immersiveMC:true`).
pub(crate) fn install() {
    change(|s| {
        s.installed = true;
        s.enabled = true;
    });
}

/// ImmersiveMC runs now: installed, on, and in VR unless it may run without (`vr_only`).
pub(crate) fn im_active() -> bool {
    let s = im_settings();
    s.installed && s.enabled && (!s.vr_only || horizon_vr::poses().is_some())
}

/// ImmersiveMC runs and its switch `im` is on.
pub(crate) fn im_on(im: Im) -> bool {
    im_active() && im_settings().on(im)
}

pub(crate) fn im_settings() -> ImSettings {
    SETTINGS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).clone()
}

fn change(f: impl FnOnce(&mut ImSettings)) {
    f(SETTINGS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default));
}

const FILE: &str = "immersivemc.txt";
const PREFIX: &str = "immersivemc.";

pub(crate) static STORE: Lines = Lines;
pub(crate) struct Lines;

impl Store for Lines {
    fn file(&self) -> &'static str {
        FILE
    }
    fn owns(&self, key: &str) -> bool {
        key.starts_with(PREFIX)
    }
    fn load(&self, key: &str, value: &str) {
        let key = &key[PREFIX.len()..];
        let b = value.parse::<bool>().ok();
        change(|s| match key {
            "installed" => s.installed = b.unwrap_or(s.installed),
            "enabled" => s.enabled = b.unwrap_or(s.enabled),
            "disableImmersiveMCOutsideVR" => s.vr_only = b.unwrap_or(s.vr_only),
            "doVRControllerRumble" => s.rumble = b.unwrap_or(s.rumble),
            "rangedGrabRange" => s.ranged_grab_range = value.parse::<i32>().map_or(s.ranged_grab_range, |v| v.clamp(-1, 12)),
            "textScale" => s.text_scale = value.parse::<f32>().map_or(s.text_scale, |v| v.clamp(0.25, 4.0)),
            "itemGuideSize" => s.guide_size = value.parse::<f32>().map_or(s.guide_size, |v| v.clamp(0.0, 1.0)),
            "itemGuideSelectedSize" => {
                s.guide_selected_size = value.parse::<f32>().map_or(s.guide_selected_size, |v| v.clamp(0.0, 1.0))
            }
            "itemGuidePreset" => {
                s.preset = match value {
                    "GRAY" => Preset::Gray,
                    "PRIDE_FLAG" => Preset::PrideFlag,
                    "CUSTOM" => Preset::Custom,
                    _ => Preset::Classic,
                }
            }
            "itemGuidePrideFlag" => {
                s.pride_flag = PRIDE_FLAGS.iter().position(|f| f.0.eq_ignore_ascii_case(value)).unwrap_or(s.pride_flag)
            }
            "colorPresetAlpha" => s.alpha = value.parse::<u32>().map_or(s.alpha, |v| v.min(255)),
            "colorPresetSelectedAlpha" => s.selected_alpha = value.parse::<u32>().map_or(s.selected_alpha, |v| v.min(255)),
            "multiColorPresetTransitionTimeMS" => s.transition_ms = value.parse::<u32>().map_or(s.transition_ms, |v| v.clamp(500, 60000)),
            "colorPresetRangedGrabSize" => s.grab_alpha = value.parse::<u32>().map_or(s.grab_alpha, |v| v.min(255)),
            // `itemGuideCustomColorData`'s lists, comma-separated hex.
            k @ ("itemGuideCustomColor" | "itemGuideSelectedCustomColor" | "rangedGrabCustomColor") => {
                let i = ["itemGuideCustomColor", "itemGuideSelectedCustomColor", "rangedGrabCustomColor"].iter().position(|x| *x == k).unwrap_or(0);
                let v: Vec<u32> = value.split(',').filter_map(|c| u32::from_str_radix(c.trim(), 16).ok()).collect();
                if !v.is_empty() {
                    s.custom[i] = v;
                }
            }
            "autoCenterBrewingStandImmersive" => s.center_brewing = b.unwrap_or(s.center_brewing),
            "autoCenterFurnaceImmersive" => s.center_furnace = b.unwrap_or(s.center_furnace),
            "rightClickChestInteractions" => s.right_click_chest = b.unwrap_or(s.right_click_chest),
            "spinSomeImmersiveOutputs" => s.spin_outputs = b.unwrap_or(s.spin_outputs),
            "allowPettingAnythingLiving" => s.pet_any = b.unwrap_or(s.pet_any),
            "rightClickImmersiveInteractionsInVR" => s.right_click_vr = b.unwrap_or(s.right_click_vr),
            "dontAutoStepOnImmersiveBlocksInVR" => s.no_step_up = b.unwrap_or(s.no_step_up),
            "compatFor3dResourcePacks" => s.compat_3d = b.unwrap_or(s.compat_3d),
            "useGrabBeaconInVR" => s.grab_beacon = b.unwrap_or(s.grab_beacon),
            "useGrindMotionGrindstoneInVR" => s.grind_motion = b.unwrap_or(s.grind_motion),
            "bagMode" => {
                s.bag_mode = match value {
                    "BUNDLE_COLORABLE" => BagMode::BundleColorable,
                    "ORIGINAL" => BagMode::Original,
                    "ORIGINAL_LOW_DETAIL" => BagMode::OriginalLowDetail,
                    _ => BagMode::Bundle,
                }
            }
            "bagColor" => s.bag_color = value.parse::<u32>().map_or(s.bag_color, |v| v.min(0xFF_FFFF)),
            "placementGuideMode" => {
                s.guide = match value {
                    "OUTLINE" => Guide::Outline,
                    "OFF" => Guide::Off,
                    _ => Guide::Cube,
                }
            }
            "crouchMode" => {
                s.crouch = match value {
                    "BYPASS_IMMERSIVE" => Crouch::Bypass,
                    "NONE" => Crouch::None,
                    _ => Crouch::SwapAll,
                }
            }
            "reachBehindBagMode" => {
                s.reach = match value {
                    "OVER_SHOULDER" => Reach::OverShoulder,
                    "BOTH" => Reach::Both,
                    "NONE" => Reach::None,
                    _ => Reach::BehindBack,
                }
            }
            "disableVanillaInteractionsForSupportedImmersives" => s.disable_vanilla = b.unwrap_or(s.disable_vanilla),
            "swapBagHand" => s.swap_bag_hand = b.unwrap_or(s.swap_bag_hand),
            "requireTriggerForBagOpen" => s.bag_trigger = b.unwrap_or(s.bag_trigger),
            "rangedGrabKey" => s.grab_key = value.to_string(),
            k => {
                if let (Some(i), Some(v)) = (SWITCHES.iter().position(|w| w.1 == k), b) {
                    s.on[i] = v;
                }
            }
        });
    }
    fn save(&self, line: &mut dyn FnMut(&str, &str)) {
        let s = im_settings();
        let b = |v: bool| if v { "true" } else { "false" };
        let key = |k: &str| format!("{PREFIX}{k}");
        line(&key("installed"), b(s.installed));
        line(&key("enabled"), b(s.enabled));
        for (i, (_, k, _)) in SWITCHES.iter().enumerate() {
            line(&key(k), b(s.on[i]));
        }
        line(&key("disableImmersiveMCOutsideVR"), b(s.vr_only));
        line(&key("doVRControllerRumble"), b(s.rumble));
        line(&key("rangedGrabRange"), &s.ranged_grab_range.to_string());
        line(&key("textScale"), &s.text_scale.to_string());
        line(&key("itemGuideSize"), &s.guide_size.to_string());
        line(&key("itemGuideSelectedSize"), &s.guide_selected_size.to_string());
        line(
            &key("itemGuidePreset"),
            match s.preset {
                Preset::Gray => "GRAY",
                Preset::Classic => "CLASSIC",
                Preset::PrideFlag => "PRIDE_FLAG",
                Preset::Custom => "CUSTOM",
            },
        );
        line(&key("itemGuidePrideFlag"), &PRIDE_FLAGS[s.pride_flag % PRIDE_FLAGS.len()].0.to_uppercase());
        line(&key("colorPresetAlpha"), &s.alpha.to_string());
        line(&key("colorPresetSelectedAlpha"), &s.selected_alpha.to_string());
        line(&key("multiColorPresetTransitionTimeMS"), &s.transition_ms.to_string());
        line(&key("colorPresetRangedGrabSize"), &s.grab_alpha.to_string());
        for (i, k) in ["itemGuideCustomColor", "itemGuideSelectedCustomColor", "rangedGrabCustomColor"].into_iter().enumerate() {
            line(&key(k), &s.custom[i].iter().map(|c| format!("{c:08x}")).collect::<Vec<_>>().join(","));
        }
        line(&key("autoCenterBrewingStandImmersive"), b(s.center_brewing));
        line(&key("autoCenterFurnaceImmersive"), b(s.center_furnace));
        line(&key("rightClickChestInteractions"), b(s.right_click_chest));
        line(&key("spinSomeImmersiveOutputs"), b(s.spin_outputs));
        line(&key("allowPettingAnythingLiving"), b(s.pet_any));
        line(&key("rightClickImmersiveInteractionsInVR"), b(s.right_click_vr));
        line(&key("dontAutoStepOnImmersiveBlocksInVR"), b(s.no_step_up));
        line(&key("compatFor3dResourcePacks"), b(s.compat_3d));
        line(&key("useGrabBeaconInVR"), b(s.grab_beacon));
        line(&key("useGrindMotionGrindstoneInVR"), b(s.grind_motion));
        line(
            &key("bagMode"),
            match s.bag_mode {
                BagMode::Bundle => "BUNDLE",
                BagMode::BundleColorable => "BUNDLE_COLORABLE",
                BagMode::Original => "ORIGINAL",
                BagMode::OriginalLowDetail => "ORIGINAL_LOW_DETAIL",
            },
        );
        line(&key("bagColor"), &s.bag_color.to_string());
        line(
            &key("placementGuideMode"),
            match s.guide {
                Guide::Cube => "CUBE",
                Guide::Outline => "OUTLINE",
                Guide::Off => "OFF",
            },
        );
        line(
            &key("crouchMode"),
            match s.crouch {
                Crouch::SwapAll => "SWAP_ALL",
                Crouch::Bypass => "BYPASS_IMMERSIVE",
                Crouch::None => "NONE",
            },
        );
        line(
            &key("reachBehindBagMode"),
            match s.reach {
                Reach::BehindBack => "BEHIND_BACK",
                Reach::OverShoulder => "OVER_SHOULDER",
                Reach::Both => "BOTH",
                Reach::None => "NONE",
            },
        );
        line(&key("disableVanillaInteractionsForSupportedImmersives"), b(s.disable_vanilla));
        line(&key("swapBagHand"), b(s.swap_bag_hand));
        line(&key("requireTriggerForBagOpen"), b(s.bag_trigger));
        line(&key("rangedGrabKey"), &s.grab_key);
    }
    fn is_default(&self) -> bool {
        im_settings() == ImSettings::default()
    }
}

/// The page's rows after the switches: (label key).
const EXTRA: [&str; 13] = [
    "config.immersivemc.disable_outside_vr",
    "config.immersivemc.do_rumble",
    "config.immersivemc.ranged_grab_range",
    "config.immersivemc.text_scale",
    "config.immersivemc.placement_guide_mode",
    "config.immersivemc.item_guide_size",
    "config.immersivemc.item_guide_selected_size",
    "config.immersivemc.crouch_mode",
    "config.immersivemc.disable_vanilla_guis",
    "config.immersivemc.reach_behind_backpack_mode",
    "config.immersivemc.swap_bag_hand",
    "config.immersivemc.trigger_hit_for_bag",
    "key.immersivemc.ranged_grab",
];

const PRIDE_KEYS: [&str; 8] = [
    "config.immersivemc.item_guide_preset.pride_flag_option.pride",
    "config.immersivemc.item_guide_preset.pride_flag_option.asexual",
    "config.immersivemc.item_guide_preset.pride_flag_option.bisexual",
    "config.immersivemc.item_guide_preset.pride_flag_option.gay",
    "config.immersivemc.item_guide_preset.pride_flag_option.lesbian",
    "config.immersivemc.item_guide_preset.pride_flag_option.nonbinary",
    "config.immersivemc.item_guide_preset.pride_flag_option.pansexual",
    "config.immersivemc.item_guide_preset.pride_flag_option.transgender",
];
/// The custom colours' rows (each list's first colour): empty R, G, B, A, then hovered,
/// then ranged grab.
const CUSTOM_KEYS: [&str; 12] = [
    "immersivemc.horizon.item_guide_custom.r",
    "immersivemc.horizon.item_guide_custom.g",
    "immersivemc.horizon.item_guide_custom.b",
    "immersivemc.horizon.item_guide_custom.a",
    "immersivemc.horizon.item_guide_selected_custom.r",
    "immersivemc.horizon.item_guide_selected_custom.g",
    "immersivemc.horizon.item_guide_selected_custom.b",
    "immersivemc.horizon.item_guide_selected_custom.a",
    "immersivemc.horizon.ranged_grab_custom.r",
    "immersivemc.horizon.ranged_grab_custom.g",
    "immersivemc.horizon.ranged_grab_custom.b",
    "immersivemc.horizon.ranged_grab_custom.a",
];
const CUSTOM_COUNT_KEYS: [&str; 3] = [
    "config.immersivemc.num_custom_colors.item_guide_custom",
    "config.immersivemc.num_custom_colors.item_guide_selected_custom",
    "config.immersivemc.num_custom_colors.ranged_grab_custom",
];
const CUSTOM_SHIFT: [u32; 4] = [16, 8, 0, 24];

pub(crate) static PAGE: ImPage = ImPage;
pub(crate) struct ImPage;

impl Page for ImPage {
    fn id(&self) -> &'static str {
        "horizon-vr.immersivemc"
    }
    fn title(&self) -> &'static str {
        "immersivemc.horizon.page"
    }
    fn place(&self) -> Place {
        // Not installed: an Extras section with no rows, which shows nothing.
        if im_settings().installed { Place::Pause } else { Place::Extras }
    }
    fn rows(&self, rows: &mut Vec<Row>) {
        let s = im_settings();
        if !s.installed {
            return;
        }
        rows.push(Row::Toggle { label: "immersivemc.horizon.enabled", on: s.enabled });
        rows.push(Row::Heading("config.immersivemc.immersives"));
        for (i, (_, _, label)) in SWITCHES.iter().enumerate() {
            rows.push(Row::Toggle { label, on: s.on[i] });
        }
        rows.push(Row::Heading("config.immersivemc.immersives_customize"));
        let [vr_only, rumble, range, text, guide, gsize, gsel, crouch, vanilla, reach, swap, trig, key] = EXTRA;
        rows.push(Row::Toggle { label: vr_only, on: s.vr_only });
        rows.push(Row::Toggle { label: rumble, on: s.rumble });
        rows.push(Row::Slider {
            label: range,
            value: (s.ranged_grab_range + 1) as f32 / 13.0,
            text: if s.ranged_grab_range < 0 {
                Label::Key("config.immersivemc.use_pick_range")
            } else {
                Label::Value(s.ranged_grab_range.to_string())
            },
        });
        rows.push(Row::Slider {
            label: text,
            value: (s.text_scale - 0.25) / 3.75,
            text: Label::Value(format!("{:.2}x", s.text_scale)),
        });
        rows.push(Row::Cycle {
            label: guide,
            value: Label::Key(match s.guide {
                Guide::Cube => "config.immersivemc.placement_guide_mode.cube",
                Guide::Outline => "config.immersivemc.placement_guide_mode.outline",
                Guide::Off => "config.immersivemc.placement_guide_mode.off",
            }),
        });
        rows.push(Row::Slider { label: gsize, value: s.guide_size, text: Label::Value(format!("{:.0}%", s.guide_size * 100.0)) });
        rows.push(Row::Slider {
            label: gsel,
            value: s.guide_selected_size,
            text: Label::Value(format!("{:.0}%", s.guide_selected_size * 100.0)),
        });
        rows.push(Row::Cycle {
            label: crouch,
            value: Label::Key(match s.crouch {
                Crouch::SwapAll => "config.immersivemc.crouch_mode.swap_all",
                Crouch::Bypass => "config.immersivemc.crouch_mode.bypass_immersive",
                Crouch::None => "config.immersivemc.crouch_mode.none",
            }),
        });
        rows.push(Row::Toggle { label: vanilla, on: s.disable_vanilla });
        rows.push(Row::Cycle {
            label: reach,
            value: Label::Key(match s.reach {
                Reach::BehindBack => "config.immersivemc.reach_behind_backpack_mode.behind_back",
                Reach::OverShoulder => "config.immersivemc.reach_behind_backpack_mode.over_shoulder",
                Reach::Both => "config.immersivemc.reach_behind_backpack_mode.both",
                Reach::None => "config.immersivemc.reach_behind_backpack_mode.none",
            }),
        });
        rows.push(Row::Toggle { label: swap, on: s.swap_bag_hand });
        rows.push(Row::Toggle { label: trig, on: s.bag_trigger });
        rows.push(Row::Key { label: key, key: s.grab_key.clone() });
        // `ItemGuideCustomizeScreen`.
        rows.push(Row::Cycle {
            label: "config.immersivemc.item_guide_preset",
            value: Label::Key(match s.preset {
                Preset::Gray => "config.immersivemc.item_guide_preset.0",
                Preset::Classic => "config.immersivemc.item_guide_preset.1",
                Preset::PrideFlag => "config.immersivemc.item_guide_preset.2",
                Preset::Custom => "config.immersivemc.item_guide_preset.3",
            }),
        });
        rows.push(Row::Cycle {
            label: "config.immersivemc.item_guide_preset.pride_flag_option",
            value: Label::Key(PRIDE_KEYS[s.pride_flag % PRIDE_KEYS.len()]),
        });
        let byte = |label, v: u32| Row::Slider { label, value: v as f32 / 255.0, text: Label::Value(v.to_string()) };
        rows.push(byte("config.immersivemc.item_guide_a", s.alpha));
        rows.push(byte("config.immersivemc.item_guide_selected_a", s.selected_alpha));
        rows.push(Row::Slider {
            label: "config.immersivemc.item_guide_transition_time",
            value: (s.transition_ms as f32 - 500.0) / 59500.0,
            text: Label::Value(format!("{:.2}s", s.transition_ms as f32 / 1000.0)),
        });
        rows.push(byte("config.immersivemc.ranged_grab_a", s.grab_alpha));
        for (label, on) in [
            ("config.immersivemc.center_brewing", s.center_brewing),
            ("config.immersivemc.center_furnace", s.center_furnace),
            ("config.immersivemc.right_click_chest", s.right_click_chest),
            ("config.immersivemc.spin_crafting_output", s.spin_outputs),
            ("config.immersivemc.pet_any_living", s.pet_any),
            ("config.immersivemc.right_click_in_vr", s.right_click_vr),
            ("config.immersivemc.dont_step_up_immersives_in_vr", s.no_step_up),
            ("config.immersivemc.3d_compat", s.compat_3d),
            ("config.immersivemc.grab_beacon", s.grab_beacon),
            ("config.immersivemc.grind_grindstone", s.grind_motion),
        ] {
            rows.push(Row::Toggle { label, on });
        }
        rows.push(Row::Cycle {
            label: "config.immersivemc.backpack_mode",
            value: Label::Key(match s.bag_mode {
                BagMode::Bundle => "config.immersivemc.backpack_mode.bundle",
                BagMode::BundleColorable => "config.immersivemc.backpack_mode.bundle_colorable",
                BagMode::Original => "config.immersivemc.backpack_mode.original",
                BagMode::OriginalLowDetail => "config.immersivemc.backpack_mode.original_low_detail",
            }),
        });
        for (i, label) in ["config.immersivemc.backpack_r", "config.immersivemc.backpack_g", "config.immersivemc.backpack_b"].into_iter().enumerate() {
            rows.push(byte(label, s.bag_color >> (16 - 8 * i) & 0xFF));
        }
        // `ItemGuideCustomizeScreen`'s CUSTOM lists, last so their changing length moves no
        // other row: each list's size (1 to 10), then each colour's R, G, B, A.
        for (k, list) in s.custom.iter().enumerate() {
            rows.push(Row::Slider {
                label: CUSTOM_COUNT_KEYS[k],
                value: (list.len() as f32 - 1.0) / 9.0,
                text: Label::Value(list.len().to_string()),
            });
            for (n, c) in list.iter().enumerate() {
                for (j, label) in CUSTOM_KEYS[k * 4..k * 4 + 4].iter().enumerate() {
                    let v = c >> CUSTOM_SHIFT[j] & 0xFF;
                    rows.push(Row::Slider { label, value: v as f32 / 255.0, text: Label::Value(format!("#{}: {v}", n + 1)) });
                }
            }
        }
    }
    fn act(&self, row: usize, act: Act) {
        let n = SWITCHES.len();
        let back = matches!(act, Act::PressBack);
        let press = matches!(act, Act::Press | Act::PressBack);
        change(|s| {
            // Rows: 0 enabled, 1 heading, 2.. switches, then a heading, then the extras.
            match row {
                0 if press => s.enabled = !s.enabled,
                r if (2..2 + n).contains(&r) && press => s.on[r - 2] = !s.on[r - 2],
                r if r >= 3 + n => match (r - 3 - n, act) {
                    (0, Act::Press | Act::PressBack) => s.vr_only = !s.vr_only,
                    (1, Act::Press | Act::PressBack) => s.rumble = !s.rumble,
                    (2, Act::Slide(t)) => s.ranged_grab_range = ((t.clamp(0.0, 1.0) * 13.0).round() as i32 - 1).clamp(-1, 12),
                    (3, Act::Slide(t)) => s.text_scale = ((0.25 + t.clamp(0.0, 1.0) * 3.75) * 20.0).round() / 20.0,
                    (4, Act::Press | Act::PressBack) => {
                        let all = [Guide::Cube, Guide::Outline, Guide::Off];
                        let i = all.iter().position(|g| *g == s.guide).unwrap_or(0);
                        s.guide = all[(i + if back { 2 } else { 1 }) % 3];
                    }
                    (5, Act::Slide(t)) => s.guide_size = (t.clamp(0.0, 1.0) * 20.0).round() / 20.0,
                    (6, Act::Slide(t)) => s.guide_selected_size = (t.clamp(0.0, 1.0) * 20.0).round() / 20.0,
                    (7, Act::Press | Act::PressBack) => {
                        let all = [Crouch::SwapAll, Crouch::Bypass, Crouch::None];
                        let i = all.iter().position(|c| *c == s.crouch).unwrap_or(0);
                        s.crouch = all[(i + if back { 2 } else { 1 }) % 3];
                    }
                    (8, Act::Press | Act::PressBack) => s.disable_vanilla = !s.disable_vanilla,
                    (9, Act::Press | Act::PressBack) => {
                        let all = [Reach::BehindBack, Reach::OverShoulder, Reach::Both, Reach::None];
                        let i = all.iter().position(|c| *c == s.reach).unwrap_or(0);
                        s.reach = all[(i + if back { 3 } else { 1 }) % 4];
                    }
                    (10, Act::Press | Act::PressBack) => s.swap_bag_hand = !s.swap_bag_hand,
                    (11, Act::Press | Act::PressBack) => s.bag_trigger = !s.bag_trigger,
                    (12, Act::Bind(k)) => s.grab_key = k,
                    (13, Act::Press | Act::PressBack) => {
                        let all = [Preset::Gray, Preset::Classic, Preset::PrideFlag, Preset::Custom];
                        let i = all.iter().position(|p| *p == s.preset).unwrap_or(0);
                        s.preset = all[(i + if back { 3 } else { 1 }) % 4];
                    }
                    (14, Act::Press | Act::PressBack) => {
                        let n = PRIDE_FLAGS.len();
                        s.pride_flag = (s.pride_flag + if back { n - 1 } else { 1 }) % n;
                    }
                    (15, Act::Slide(t)) => s.alpha = (t.clamp(0.0, 1.0) * 255.0).round() as u32,
                    (16, Act::Slide(t)) => s.selected_alpha = (t.clamp(0.0, 1.0) * 255.0).round() as u32,
                    (17, Act::Slide(t)) => s.transition_ms = ((500.0 + t.clamp(0.0, 1.0) * 59500.0) / 100.0).round() as u32 * 100,
                    (18, Act::Slide(t)) => s.grab_alpha = (t.clamp(0.0, 1.0) * 255.0).round() as u32,
                    (19, Act::Press | Act::PressBack) => s.center_brewing = !s.center_brewing,
                    (20, Act::Press | Act::PressBack) => s.center_furnace = !s.center_furnace,
                    (21, Act::Press | Act::PressBack) => s.right_click_chest = !s.right_click_chest,
                    (22, Act::Press | Act::PressBack) => s.spin_outputs = !s.spin_outputs,
                    (23, Act::Press | Act::PressBack) => s.pet_any = !s.pet_any,
                    (24, Act::Press | Act::PressBack) => s.right_click_vr = !s.right_click_vr,
                    (25, Act::Press | Act::PressBack) => s.no_step_up = !s.no_step_up,
                    (26, Act::Press | Act::PressBack) => s.compat_3d = !s.compat_3d,
                    (27, Act::Press | Act::PressBack) => s.grab_beacon = !s.grab_beacon,
                    (28, Act::Press | Act::PressBack) => s.grind_motion = !s.grind_motion,
                    (29, Act::Press | Act::PressBack) => {
                        let all = [BagMode::Bundle, BagMode::BundleColorable, BagMode::Original, BagMode::OriginalLowDetail];
                        let i = all.iter().position(|m| *m == s.bag_mode).unwrap_or(0);
                        s.bag_mode = all[(i + if back { 3 } else { 1 }) % 4];
                    }
                    (r @ 30..=32, Act::Slide(t)) => {
                        let sh = 16 - 8 * (r - 30) as u32;
                        let v = (t.clamp(0.0, 1.0) * 255.0).round() as u32;
                        s.bag_color = (s.bag_color & !(0xFF << sh)) | v << sh;
                    }
                    (r, Act::Slide(t)) if r >= 33 => {
                        let t = t.clamp(0.0, 1.0);
                        let mut o = r - 33;
                        for list in s.custom.iter_mut() {
                            if o == 0 {
                                // `RGBA.random()` for each added colour.
                                let n = (1.0 + t * 9.0).round() as usize;
                                let mut seed = list.len() as u32 * 0x9E37_79B9 ^ std::process::id();
                                while list.len() < n {
                                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                                    list.push(seed);
                                }
                                list.truncate(n);
                                break;
                            }
                            o -= 1;
                            if o < list.len() * 4 {
                                let v = (t * 255.0).round() as u32;
                                let sh = CUSTOM_SHIFT[o % 4];
                                list[o / 4] = (list[o / 4] & !(0xFF << sh)) | v << sh;
                                break;
                            }
                            o -= list.len() * 4;
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        });
    }
}

/// ImmersiveMC's English names (`assets/immersivemc/lang/en_us.json`), and the page's own.
static LANG: &horizon_hooks::lang::Files = &[("en_us", r#"{
"immersivemc.horizon.page": "ImmersiveMC",
"immersivemc.horizon.enabled": "ImmersiveMC",
"config.immersivemc.immersives": "Enable/Disable Immersives",
"config.immersivemc.immersives_customize": "Customize Immersives",
"config.immersivemc.anvil": "Use Anvil Immersive",
"config.immersivemc.barrel": "Use Barrel Immersive",
"config.immersivemc.beacon": "Use Beacon Immersive",
"config.immersivemc.brewing": "Use Brewing Immersive",
"config.immersivemc.chest": "Use Chest Immersive",
"config.immersivemc.crafting": "Use Crafting Immersive",
"config.immersivemc.enchanting_table": "Use Enchanting Table Immersive",
"config.immersivemc.furnace": "Use Furnace Immersive",
"config.immersivemc.grindstone": "Use Grindstone Immersive",
"config.immersivemc.hopper": "Use Hopper Immersive",
"config.immersivemc.lectern": "Use Lectern Immersive",
"config.immersivemc.shulker": "Use Shulker Box Immersive",
"config.immersivemc.smithing_table": "Use Smithing Table Immersive",
"config.immersivemc.backpack_button": "Use Backpack Immersive [VR Only]",
"config.immersivemc.armor": "Use Armor Immersive [VR Only]",
"config.immersivemc.button": "Use Button Immersive [VR Only]",
"config.immersivemc.campfire": "Use Campfire Immersive [VR Only]",
"config.immersivemc.cauldron": "Use Cauldron Immersive [VR Only]",
"config.immersivemc.bottle_bucket": "Use Bottle and Bucket Immersive [VR Only]",
"config.immersivemc.chiseled_bookshelf": "Use Chiseled Bookshelf Immersive [VR Only]",
"config.immersivemc.door": "Use Door Immersive [VR Only]",
"config.immersivemc.jukebox": "Use Jukebox Immersive [VR Only]",
"config.immersivemc.lever": "Use Lever Immersive [VR Only]",
"config.immersivemc.pet": "Can Pet Pets [VR Only]",
"config.immersivemc.ranged_grab": "Use Ranged Grab [VR Only]",
"config.immersivemc.repeater": "Use Repeater Immersive [VR Only]",
"config.immersivemc.throw": "Use Throwing [VR Only]",
"config.immersivemc.trapdoor": "Use Trapdoor Immersive [VR Only]",
"config.immersivemc.vault": "Use Vault Immersive [VR Only]",
"config.immersivemc.written_book": "Use Written Book [VR Only]",
"config.immersivemc.animals": "Feed Animals Immersive [VR Only]",
"config.immersivemc.disable_outside_vr": "Disable ImmersiveMC Unless in VR",
"config.immersivemc.do_rumble": "Do Controller Rumble",
"config.immersivemc.ranged_grab_range": "Ranged Grab Range [VR Only]",
"config.immersivemc.use_pick_range": "Reach",
"config.immersivemc.text_scale": "Text Scaling",
"config.immersivemc.placement_guide_mode": "Item Guide Mode",
"config.immersivemc.placement_guide_mode.cube": "Cube",
"config.immersivemc.placement_guide_mode.outline": "Outline",
"config.immersivemc.placement_guide_mode.off": "Off",
"config.immersivemc.item_guide_size": "Item Guide Size",
"config.immersivemc.item_guide_selected_size": "Hovered Over Item Guide Size",
"config.immersivemc.crouch_mode": "Crouch Mode",
"config.immersivemc.crouch_mode.swap_all": "Swap All",
"config.immersivemc.crouch_mode.bypass_immersive": "Bypass Immersive",
"config.immersivemc.crouch_mode.none": "None",
"config.immersivemc.disable_vanilla_guis": "Disable Vanilla Interactions",
"config.immersivemc.reach_behind_backpack_mode": "Reach Behind Bag",
"config.immersivemc.reach_behind_backpack_mode.behind_back": "Behind Back",
"config.immersivemc.reach_behind_backpack_mode.over_shoulder": "Over Shoulder",
"config.immersivemc.reach_behind_backpack_mode.both": "Both",
"config.immersivemc.reach_behind_backpack_mode.none": "None",
"config.immersivemc.swap_bag_hand": "Swap Bag Hand",
"config.immersivemc.trigger_hit_for_bag": "Require Trigger Press to Open Bag",
"key.immersivemc.ranged_grab": "Ranged Grab",
"config.immersivemc.item_guide_preset": "Item Guide Preset",
"config.immersivemc.item_guide_preset.0": "Default Gray",
"config.immersivemc.item_guide_preset.1": "ImmersiveMC's Older Default",
"config.immersivemc.item_guide_preset.2": "Pride Flag",
"config.immersivemc.item_guide_preset.3": "Custom Colors",
"config.immersivemc.item_guide_preset.pride_flag_option": "Pride Colors",
"config.immersivemc.item_guide_preset.pride_flag_option.pride": "Rainbow Pride Flag",
"config.immersivemc.item_guide_preset.pride_flag_option.asexual": "Asexual Pride Flag",
"config.immersivemc.item_guide_preset.pride_flag_option.bisexual": "Bisexual Pride Flag",
"config.immersivemc.item_guide_preset.pride_flag_option.gay": "Gay Pride Flag",
"config.immersivemc.item_guide_preset.pride_flag_option.lesbian": "Lesbian Pride Flag",
"config.immersivemc.item_guide_preset.pride_flag_option.nonbinary": "Non-Binary Pride Flag",
"config.immersivemc.item_guide_preset.pride_flag_option.pansexual": "Pansexual Pride Flag",
"config.immersivemc.item_guide_preset.pride_flag_option.transgender": "Transgender Pride Flag",
"config.immersivemc.item_guide_a": "Item Guide Alpha Value",
"config.immersivemc.item_guide_selected_a": "Hovered Over Item Guide Alpha Value",
"config.immersivemc.item_guide_transition_time": "Item Guide Color Fade Time",
"immersivemc.horizon.item_guide_custom.r": "Red Value for Item Guide Color",
"immersivemc.horizon.item_guide_custom.g": "Green Value for Item Guide Color",
"immersivemc.horizon.item_guide_custom.b": "Blue Value for Item Guide Color",
"immersivemc.horizon.item_guide_custom.a": "Alpha Value for Item Guide Color",
"immersivemc.horizon.item_guide_selected_custom.r": "Red Value for Hovered Over Item Guide Color",
"immersivemc.horizon.item_guide_selected_custom.g": "Green Value for Hovered Over Item Guide Color",
"immersivemc.horizon.item_guide_selected_custom.b": "Blue Value for Hovered Over Item Guide Color",
"immersivemc.horizon.item_guide_selected_custom.a": "Alpha Value for Hovered Over Item Guide Color",
"immersivemc.horizon.ranged_grab_custom.r": "Red Value for Ranged Grab Color",
"immersivemc.horizon.ranged_grab_custom.g": "Green Value for Ranged Grab Color",
"immersivemc.horizon.ranged_grab_custom.b": "Blue Value for Ranged Grab Color",
"immersivemc.horizon.ranged_grab_custom.a": "Ranged Grab Size",
"config.immersivemc.ranged_grab_a": "Ranged Grab Particle Size",
"config.immersivemc.num_custom_colors.item_guide_custom": "Number of Item Guide Colors",
"config.immersivemc.num_custom_colors.item_guide_selected_custom": "Number of Hovered Over Item Guide Colors",
"config.immersivemc.num_custom_colors.ranged_grab_custom": "Number of Ranged Grab Colors",
"config.immersivemc.center_brewing": "Center Items for Brewing Immersive",
"config.immersivemc.center_furnace": "Center Items for Furnace Immersive",
"config.immersivemc.right_click_chest": "Right Click Chests",
"config.immersivemc.spin_crafting_output": "Spin Immersive Outputs",
"config.immersivemc.pet_any_living": "Allow Petting Anything Living",
"config.immersivemc.right_click_in_vr": "Right Click Interactions in VR",
"config.immersivemc.dont_step_up_immersives_in_vr": "Don't Step Onto Immersive Blocks in VR",
"config.immersivemc.3d_compat": "3D Resource Pack Compatability",
"config.immersivemc.grab_beacon": "Use Grab Beacon [VR Only]",
"config.immersivemc.grind_grindstone": "Use Grinding Grindstone [VR Only]",
"config.immersivemc.backpack_mode": "Bag Type",
"config.immersivemc.backpack_mode.bundle": "Bundle Bag (by NahNotFox)",
"config.immersivemc.backpack_mode.bundle_colorable": "Colorable Bundle Bag (by NahNotFox)",
"config.immersivemc.backpack_mode.original": "Bucket Bag",
"config.immersivemc.backpack_mode.original_low_detail": "Low Detail Bucket Bag",
"config.immersivemc.backpack_r": "Bag Red Value",
"config.immersivemc.backpack_g": "Bag Green Value",
"config.immersivemc.backpack_b": "Bag Blue Value"
}"#)];

/// Registers the file, the page and the names; VR or not. Before the game starts.
pub(crate) fn register() -> Result<(), horizon_hooks::TooLate> {
    horizon_hooks::settings::register(&STORE)?;
    horizon_hooks::pages::register(&PAGE)?;
    horizon_hooks::lang::register(LANG)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The settings are one global: tests that change them take turns.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[test]
    fn saves_and_loads_back() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut lines = Vec::new();
        change(|s| {
            s.installed = true;
            s.on[3] = false;
            s.guide = Guide::Outline;
            s.ranged_grab_range = -1;
        });
        STORE.save(&mut |k, v| lines.push((k.to_string(), v.to_string())));
        change(|s| *s = ImSettings::default());
        for (k, v) in &lines {
            STORE.load(k, v);
        }
        let s = im_settings();
        assert!(s.installed && !s.on(Im::Brewing) && s.on(Im::Chest));
        assert_eq!((s.guide, s.ranged_grab_range), (Guide::Outline, -1));
    }
    #[test]
    fn new_options_round_trip_and_pride_fades() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut lines = Vec::new();
        change(|s| {
            s.bag_mode = BagMode::OriginalLowDetail;
            s.bag_color = 0x123456;
            s.preset = Preset::PrideFlag;
            s.pride_flag = 7;
            s.center_furnace = true;
            s.grab_beacon = false;
            s.custom = [vec![0x11223344, 0x99aabbcc], vec![0x55667788], vec![0x01020304]];
        });
        STORE.save(&mut |k, v| lines.push((k.to_string(), v.to_string())));
        change(|s| *s = ImSettings::default());
        for (k, v) in &lines {
            STORE.load(k, v);
        }
        let s = im_settings();
        assert_eq!((s.bag_mode, s.bag_color, s.preset, s.pride_flag), (BagMode::OriginalLowDetail, 0x123456, Preset::PrideFlag, 7));
        assert!(s.center_furnace && !s.grab_beacon && s.custom == [vec![0x11223344, 0x99aabbcc], vec![0x55667788], vec![0x01020304]]);
        // Transgender flag: first stripe at 0 ms, halfway to the second at half the fade time.
        assert_eq!(s.guide_colors(0).0, 0x7F5B_CEFA);
        let mid = s.guide_colors(2500).0 & 0xFF_FFFF;
        assert_eq!(mid, ((0x5B + 0xF5) / 2) << 16 | ((0xCE + 0xA9) / 2) << 8 | (0xFA + 0xB8) / 2);
        // CUSTOM: a list of two fades too; the ranged grab colour is its own list.
        change(|s| s.preset = Preset::Custom);
        assert_eq!(im_settings().guide_colors(0), (0x11223344, 0x55667788, 0x01020304));
        assert_eq!(im_settings().guide_colors(5000).0, 0x99aabbcc);
        change(|s| *s = ImSettings::default());
    }
}
