// Native body => egui identity, [route, title, minimum canvas size, floater geometry and icon,
// optional menu placement (anchor, alternate title, after)]. Keep one JSON row per route.
// Run python scripts/web_panels.py after changing this catalogue.
register_panels! {
    Beacons => ui::beacons::WINDOW, ["beacons", "Beacons", [300, 470], [336, 536, 260, 250, "right", 65, false, "bulb-filled"], ["minimap", null, true]];
    Environment => "environment_selector", ["environment", "Environment", [450, 300], [510, 394, 305, 260, "center", 100, false, "world-filled"], ["beacons", null, true]];
    Lighting => "personal_lighting", ["lighting", "Personal Lighting", [400, 560], [446, 626, 300, 310, "right", 75, false, "sun-filled"], ["environment", null, true]];
    Weather => "aurora_weather", ["weather", "Cypher Weather", [540, 620], [720, 895, 365, 320, "center", 56, false, "cloud-filled"], ["lighting", null, true]];
    CameraControls => ui::controls::WINDOW, ["cameraControls", "Camera Controls", [320, 360], [400, 510, 320, 250, "right", 80, false, "video-filled"], ["camera", null, true]];
    Move => "move", ["move", "Movement", [280, 32], [376, 310, 300, 191, "center", null, true, "walk"], ["camera", "Movement Controls", true]];
    NativeInventory => "nativeInventory", ["nativeInventory", "Viewer Inventory", [340, 280], [460, 570, 320, 270, "right", 56, false, "briefcase-filled"], ["folders", null, true]];
    NativePreferences => ui::options::WINDOW, ["nativePreferences", "Viewer Preferences", [720, 460], [1120, 720, 640, 420, "center", 60, false, "settings-filled"], ["prefs", null, false]];
    AvatarRender => ui::avatar_render_settings::WINDOW, ["avatarRender", "Avatar Render Settings", [490, 310], [640, 450, 490, 310, "center", 80, false, "eye-filled"], ["blocked", null, true]];
    SoundExplorer => ui::sound_explorer::WINDOW, ["soundExplorer", "Sound Explorer", [610, 350], [830, 490, 610, 350, "center", 80, false, "volume"], ["beacons", null, true]];
    RegionTracker => ui::region_tracker::WINDOW, ["regionTracker", "Region Tracker", [440, 310], [660, 470, 440, 310, "center", 80, false, "map-pin-filled"], ["minimap", null, true]];
    AssetBlacklist => ui::blacklist::WINDOW, ["assetBlacklist", "Asset Blacklist", [715, 300], [940, 450, 715, 300, "center", 80, false, "ban"], ["blocked", null, true]];
    CameraPosition => ui::camera_position::WINDOW, ["cameraPosition", "Camera Position", [330, 216], [398, 283, 330, 222, "center", 80, false, "focus-2"], ["camera", null, true]];
    OwnedLand => ui::owned_land::WINDOW, ["ownedLand", "My Land", [460, 240], [665, 448, 460, 240, "center", 90, false, "map"], ["land", null, true]];
    GroupTitles => ui::group_titles::WINDOW, ["groupTitles", "Group titles", [520, 320], [660, 575, 420, 280, "center", 70, false, "tags-filled"], ["blocked", null, true]];
    OmniFilter => ui::omnifilter::WINDOW, ["omniFilter", "Omnifilter rules editor", [800, 440], [896, 600, 400, 275, "center", 75, false, "filter-filled"], ["messages", "Omnifilter", true]];
    Bumps => ui::bumps::WINDOW, ["bumps", "Bumps, pushes & hits", [300, 140], [494, 268, 300, 150, "center", 82, false, "bounce-right-filled"], ["about", null, true]];
    StreamTitle => ui::stream_title::WINDOW, ["streamTitle", "Now playing", [220, 100], [415, 136, 235, 132, "center", 56, false, "playlist-filled"], ["minimap", "Stream title", true]];
    HoverHeight => ui::hover_height::WINDOW, ["hoverHeight", "Hover height", [560, 340], [580, 395, 315, 217, "center", 88, false, "arrows-move-vertical"], ["appearance", null, true]];
    StreamHistory => ui::stream_title::HISTORY, ["streamHistory", "Recently played", [400, 150], [424, 278, 322, 175, "center", 130, false, "history"], null];
    Follow => "follow", ["follow", "Follow", [340, 198], [362, 244, 274, 196, "center", 86, false, "current-location-filled"], null];
}
