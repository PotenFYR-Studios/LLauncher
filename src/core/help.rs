//! In-app documentation. Short, searchable, and written for this build.

pub struct Section {
    #[allow(dead_code)]
    pub id: &'static str,
    pub title: &'static str,
    pub body: &'static str,
}

pub const SECTIONS: &[Section] = &[
    Section {
        id: "start",
        title: "Quick start",
        body: "1. Set the game executable on the Play tab (game_scarlett_master.exe).\n\
               2. Pick a preset on Frames (2K Balanced is the known-good profile on an RX 9070 XT).\n\
               3. Run the pre-flight checklist on Play; everything should be green.\n\
               4. Press Launch, or use the desktop icon once you have made one on Tools.\n\n\
               On Linux the game runs through Proton with umu-run. On Windows larp.exe runs natively.\n\
               Settings live outside the program folder, so installing a new build never loses saves.",
    },
    Section {
        id: "prompts",
        title: "Controller button prompts",
        body: "Larp draws the game's button icons. With LARP_PROMPTS=auto it follows the last input \
               device, so touching the keyboard switches every prompt to key caps even while you \
               play with a pad.\n\n\
               Pin it instead: xbox (Xbox/XInput pads, most third-party pads), playstation \
               (DualSense/DualShock icons), or keys (always keyboard).\n\n\
               The launcher writes this to LARP_PROMPTS in linux.env and exposes it under \
               Frames > Input. It takes effect at the next start.",
    },
    Section {
        id: "upscaling",
        title: "Upscalers and scalers",
        body: "Upscaler: off (the title renders at two thirds of the output), dlss, fsr, or dittosr.\n\n\
               Mode: native (1.0, anti-aliasing only), ultra quality (0.77), quality (0.667), \
               balanced (0.58), performance (0.5), ultra performance (0.333). The render size is \
               rounded to a multiple of 16 pixels.\n\n\
               Sharpening is FSR's RCAS under FSR and NVIDIA Image Scaling under DLSS. DittoSR uses \
               its own ini.\n\n\
               On AMD, FSR 4 (the log reports runs=4.1.2) needs a Proton with PROTON_FSR4_UPGRADE \
               support: GE-Proton 11-17 or newer.",
    },
    Section {
        id: "framegen",
        title: "Frame generation",
        body: "The generator decides the ceiling: FSR's own and DittoSR make one generated frame \
               (2x). MVFG, the layer's generator, makes up to five (6x) and works with any upscaler.\n\n\
               Cost scales with output pixels × generated frames. That is why 4K + 6x collapses \
               while 1440p + 4x is comfortable. The budget meter on the Frames tab uses the measured \
               numbers for this card.\n\n\
               Anti-Lag 2 and Reflex are driver-side low-latency paths; both turn themselves off \
               while frame generation runs. The layer's even pacer (LARP_EVEN_PACING=1) is what \
               actually paces generated frames. LARP_NO_TEARING=1 trades the immediate present for \
               a tear-free picture.",
    },
    Section {
        id: "resolution",
        title: "Resolution and displays",
        body: "Set the output size in settings.ini (Resolution), not with LARP_RESOLUTION: Series X \
               builds reserve a fixed 4K backbuffer arena and can assert on other values.\n\n\
               Borderless fullscreen is the default here (LARP_DISPLAY_MODE=borderless). \
               Sync interval only sets the rate while the frame-rate cap is 0.\n\n\
               HDR10 output needs the Windows display in HDR mode; paper white adjusts how bright \
               the HUD and menus are against the title's HDR picture.",
    },
    Section {
        id: "shaders",
        title: "Shaders and pipeline warm-up",
        body: "The first start after a new larp.exe rebuilds the shader cache. That is the long \
               landing-screen wait; it is not a hang.\n\n\
               Shaders tab > Verify runs the layer's translator over the game files and reports \
               what it cannot handle. Build pipelines also creates host D3D12 pipelines, which is \
               the closest thing to pre-warming the cache without playing.\n\n\
               Deleting the translated-shader cache forces a full retranslation; deleting the \
               pipeline cache only costs a recompile of the scenes you visit.",
    },
    Section {
        id: "updates",
        title: "Builds and updates",
        body: "Releases are published per platform and GPU: Windows NVIDIA, Windows AMD, Windows \
               Intel Arc, and Linux/Proton. Each has a FULL package and an UPDATE package. UPDATE \
               only goes over a FULL install; the launcher always recommends FULL for a clean install.\n\n\
               The launcher reads the releases API, ranks assets for this machine, verifies the \
               SHA-256 from SHA256SUMS.txt, archives bin/, linux/ and docs/ into a rollback zip, then \
               installs. linux.env, options.ini, controls.ini and the launcher's own folder are never \
               overwritten.\n\n\
               Saves, settings and caches live outside the program folder, so an update cannot touch \
               them.",
    },
    Section {
        id: "accounts",
        title: "Accounts and profiles",
        body: "An account is a separate data folder: its own settings.ini, Proton prefix, saves and \
               caches. The game installation is shared and read-only.\n\n\
               Use it for a second player profile, a clean test install, or to keep a known-good \
               configuration while experimenting. Switching accounts restarts the game; nothing is \
               copied between them.",
    },
    Section {
        id: "portable",
        title: "Portable mode",
        body: "Portable mode keeps config, data, cache and accounts in one folder next to the launcher \
               instead of your home directory. larp refuses to put save data inside its own program \
               folder, so the portable folder is created as a sibling (default: Larp-Portable next to \
               the Larp folder). Move the whole parent folder to move everything.\n\n\
               When it is off, the standard per-user locations are used.",
    },
    Section {
        id: "saves",
        title: "Shared saves, backups and exports",
        body: "Every build normally keeps its own saves. Saves & Backups can instead move each build's \
               saves into one vault and link the original folders back to it, so a save made in one \
               build is there in the next.\n\n\
               Setting it up copies first and keeps a zip backup of every folder; nothing is deleted \
               without a copy. Stop the game before linking, unlinking, restoring or importing.\n\n\
               Backups are zips in the cache folder: one before every launch (when enabled), before \
               every import, and whenever you press Back up now. The newest 30 are kept.\n\n\
               Export writes the same zip anywhere you like (another PC, a USB disk). Import merges an \
               archive back into the vault and replaces files with the same name; the current vault is \
               backed up first. A build that is not linked keeps its own saves.",
    },
    Section {
        id: "portwatch",
        title: "PortWatch",
        body: "PortWatch tracks the community's GTA VI PC projects. The PortWatch tab downloads its \
               tracker, ranks every effort by milestones, frame rate, render completeness, stability \
               and recent activity, and keeps the last copy for offline use.\n\n\
               The ranking is PortWatch's own score (the ladder to Playable, then story, rendering, \
               frame rate and stability), not a launcher heuristic. A taken-down project keeps its real \
               score; availability is a separate badge. The PortWatch Lab card shows the community test \
               results (testers, reports, evidence, fps range, works share, crashes, memory).\n\n\
               Update now fetches immediately; automatic updates run every 15 to 360 minutes. Taken-down, \
               DMCA'd and private repositories are labelled and never mirrored.\n\n\
               Add source registers a project in the Build Library, Add & clone also downloads its \
               source, and Use/Play switches to an installed build. Details shows the milestones, \
               highlights, blockers, proof, stars, forks, commits and the takedown reason when there \
               is one. Candidates and tools are listed separately, with the tracker's safety flags.",
    },
    Section {
        id: "tray",
        title: "Tray icon and minimizing",
        body: "Tools > Appearance can show a tray icon on Linux (StatusNotifierItem: KDE, GNOME with \
               an extension, XFCE, Cinnamon) and on Windows (the notification area).\n\n\
               Its menu shows or hides the launcher, plays or stops the game, toggles “minimize to \
               tray on launch”, and quits. Minimizing on launch is on by default: the window hides as soon as the \
               game starts and comes back by itself when the game exits. Turn it off in Tools.\n\n\
               If no tray host is available the launcher keeps running normally; GNOME needs the \
               AppIndicator extension. On Wayland the window is minimized instead of unmapped (the \
               protocol has no client-side hide); the taskbar entry and the tray's Show both ask the \
               compositor to bring it forward. Closing the window still stops the game, exactly as before.",
    },
    Section {
        id: "trouble",
        title: "Troubleshooting",
        body: "No first frame: check the Proton build (GE-Proton 11-17+ on AMD), then run Tools > Run \
               setup. The log's last lines name the failing step.\n\n\
               Host ray tracing off: the native d3dcompiler_47.dll is missing; run setup.\n\n\
               Weird stutter or ghosting with frame generation: the generator is missing its budget. \
               Lower the multiplier, then the output size.\n\n\
               Device removed / 0x887A0005 on NVIDIA: raise the shader heap; the layer's recommend \
               command does this on Windows.\n\n\
               Anything else: Tools > Bundle logs, then attach the zip to an issue.",
    },
    Section {
        id: "keys",
        title: "In-game keys",
        body: "F7  first-person view (build 1.0.2.1)\n\
               F8  vehicle camera auto-centre cycle\n\
               F9  performance panel (off / small / medium / large)\n\
               F10 layer settings menu (upscaler, frame generation, textures, all options)\n\
               Backspace  MFG Unlocker menu, when that proxy is installed\n\
               Insert  OptiScaler menu, when OptiScaler is beside larp.exe",
    },
];

pub const LINKS: &[(&str, &str)] = &[
    ("Releases", "https://github.com/larpcity/larp/releases"),
    ("Issues", "https://github.com/larpcity/larp/issues"),
    ("Linux notes", "https://github.com/larpcity/larp/blob/main/docs/linux.md"),
];

pub fn search(query: &str) -> Vec<&'static Section> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return SECTIONS.iter().collect();
    }
    SECTIONS
        .iter()
        .filter(|s| {
            s.title.to_lowercase().contains(&q) || s.body.to_lowercase().contains(&q)
        })
        .collect()
}
