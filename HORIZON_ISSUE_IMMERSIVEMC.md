# Draft issue for horizon-rust/horizon (NOT posted)

**Title:** hmod API: VR hand poses, block use from mods, and world drawing (to ship ImmersiveMC as an hmod)

ImmersiveMC (hammy275, LGPL-3.0) lets VR players use blocks with their hands: flip levers, swing
doors and trapdoors, set repeaters, and take items in and out of chests, furnaces and crafting
tables without opening a menu. I'm porting it for the Horizon VR port
(v1nx0/horizon-vivecraft-vr). Right now it has to live inside the VR port's patch, because the
hmod API (`horizon-mod-api`, `horizon-mod-render`) is missing these:

1. **VR poses for mods.** Each tick, read-only: head and both hands (position, rotation, in world
   space), whether VR is on, and the trigger/grip state of each controller. Plus a haptic pulse
   call (`hand, microseconds`).
2. **Using blocks from a mod.** "Use hand H on block P (face F, point X)", which goes through the
   same path and packet a right click does (`MultiPlayerGameMode.useItemOn`). Also block-state
   properties read by name (`facing`, `open`, `delay`, ...) in a client tick.
3. **Drawing in the world.** Drawing an item model, a box outline and a text label at a world
   transform each frame, in both eyes when VR is on.

Container immersives (chests, furnaces, crafting, brewing) also need:

4. **A hidden menu.** Open a container's menu **without showing its screen** (the port now patches
   `set_screen` for this), read its slots while the game keeps playing, and send clicks
   (`menu_click` exists, but refuses a menu whose screen isn't open), then close it.
5. **Menu buttons from a mod** for stations: enchant option N, beacon effect pick and confirm,
   lectern page turn (`menu_click_button` exists, again only with the screen open).

6. **Hand speed for actions**: throwing with the swing's speed and pulling a far item to the hand
   need the server's help (ImmersiveMC's `ThrowPacket`, `GrabItemPacket`); an hmod would need a
   way to give a thrown projectile its velocity and to move an item entity on the integrated
   server (the port does both in single player only). Also drawing a map's picture in the world
   (`held_map` exists inside Horizon; mods can't reach it).

With these, ImmersiveMC could be a normal hmod that needs no patch, and other VR mods could use the
same API.
