//! The look of the program: a theme written in the language of Raven.
//!
//! The theme is written here and not in a file next to the program, so that
//! the program is one file on a machine that has none of what it needs.
//!
//! The theme here is an *overlay*: it names no look of its own, and lies
//! over the look that is in use. When the look changes (Rlook_set) it is
//! laid over it again. What the overlay gives stays what it gives, so a
//! look can be changed under one theme.
//!
//! There are three overlays, because the looks of Raven are not one thing:
//!
//! * Over the four own looks of Raven (dark and light, and their glass)
//!   lies the whole design: our palette, our surfaces, our shades.
//! * Over every other look (the high contrast of Raven, and the looks of
//!   GNOME, Windows and macOS) lies only the *geometry of the parts*: our
//!   cards, our hairlines. Their own palette and their own metrics stay
//!   theirs, so each look keeps its face and no two looks copy one
//!   another.
//!
//! The two glass looks keep the whole design too, but with a discipline
//! the others do not need: under a glass look every widget that gives no
//! material of its own is made of frosted glass, and every such surface
//! asks the renderer to copy and blur what stands behind it, for as long
//! as it lives. A whole window of glass is felt in the mouse on a machine
//! that draws with the processor. So here the small and the many (the
//! buttons, the boxes of the marks, the rows, the pills) turn solid, and
//! only the parts that float (the cards, the panel of the code, the
//! question) keep the frost. A divider in the library turns the veil
//! behind a dialog and behind a menu solid as well: a dimmer (see
//! `widget/window.c`) that covers the whole window once a sheet stands,
//! which paid the price of the glass for no glass in the eye.

// ---------------------------------------------------------------------------
//  The design in a few words
//
//  One background of the window, and rounded surfaces that float over it:
//
//  * nothing flush keeps a surface of its own — the bar of the title and
//    the bar of the status take the color of the window, and the hairlines
//    between the parts are only separators;
//  * everything that is nothing but a surface is a card: the panels of the
//    side of the sources, the kinds and the maintenance, the panel of the
//    list, the strip of its actions, the cards of the details and the
//    question before a removal;
//  * the corners are one system: the controls are round by 9, the panels
//    float by 14, the pills and the squares of the marks are round to the
//    end (99, cut to half the height), and the question is larger by 18;
//  * every card carries a soft shadow, so the layers are seen without a
//    heavy border.
//
//  A style without Part nor State can only carry the roles and the metrics
//  to the widget; words like Background belong to the parts a widget paints
//  itself (a Border paints its role Panel). So the surfaces here go by
//  their roles, and the shadows by the part of the body, which the Border
//  reads.
// ---------------------------------------------------------------------------

use std::os::raw::c_char;
use std::sync::Mutex;

use raven::{
    cstr, text, RLook, Rid, Rlook_get, Rlook_set, Rtheme_get_color, Rtheme_get_wallpaper,
    Rtheme_load_from_memory, Rtheme_use, Rwindow_set_backdrop, Rwindow_set_background,
    Rwindow_set_clear_color, R_BACKDROP_BLUR, R_BACKDROP_NONE, R_COLOR_ACCENT, R_COLOR_POPUP,
    R_COLOR_WINDOW, R_INVALID_ID, R_LOOK_NATIVE_DARK, R_LOOK_NATIVE_LIGHT, R_LOOK_RAVEN_DARK,
    R_LOOK_RAVEN_GLASS_DARK, R_LOOK_RAVEN_GLASS_LIGHT, R_LOOK_RAVEN_HIGH_CONTRAST_DARK,
    R_LOOK_RAVEN_HIGH_CONTRAST_LIGHT, R_LOOK_RAVEN_LIGHT,
};

/// The palette of one of the wallpaper themes.
///
/// The three wallpapers in the picture share one shape: a dark field with
/// a few wide strokes of one colour. Raven makes such a wallpaper from a
/// base and up to five colours of light, so the field and its light stay
/// in the program, with no picture file beside the binary.
pub struct ThemeColors {
    pub wallpaper: &'static str,
    pub window: &'static str,
    pub panel: &'static str,
    pub border: &'static str,
    pub input: &'static str,
    pub control: &'static str,
    pub control_hover: &'static str,
    pub control_press: &'static str,
    pub mid: &'static str,
    pub accent: &'static str,
    pub accent_hover: &'static str,
    pub accent_press: &'static str,
    pub accent_text: &'static str,
    /// The faint tint of the striped rows and of a button under the hand.
    /// A neutral white would wash the table toward gray in every theme.
    pub row_hover: &'static str,
}

/// The blue wallpaper: a deep navy field with electric blue strokes.
const BLUE: ThemeColors = ThemeColors {
    wallpaper: "#070F1E,#0B2C55,#0066CC,#00A8FF,#08335F,#001F3F",
    window: "#071830",
    panel: "#0E2A4A",
    border: "#1F4A73",
    input: "#0A1F38",
    control: "#123256",
    control_hover: "#19406C",
    control_press: "#225585",
    mid: "#173A5E",
    accent: "#2E9BFF",
    accent_hover: "#49AEFF",
    accent_press: "#1E7FD6",
    accent_text: "#04121F",
    row_hover: "#2E9BFF14",
};

/// The violet wallpaper: near black with magenta and purple light.
const VIOLET: ThemeColors = ThemeColors {
    wallpaper: "#0A0410,#2A0A3A,#8B1A6B,#FF2D95,#4A1050,#12061E",
    window: "#150522",
    panel: "#250A38",
    border: "#451765",
    input: "#1B082C",
    control: "#2E0D45",
    control_hover: "#3E125C",
    control_press: "#531B79",
    mid: "#341047",
    accent: "#FF3D9A",
    accent_hover: "#FF5CAE",
    accent_press: "#D9227E",
    accent_text: "#1A0410",
    row_hover: "#FF3D9A14",
};

/// The teal wallpaper: green-black with thin cyan-green light.
const TEAL: ThemeColors = ThemeColors {
    wallpaper: "#021414,#063A38,#00BFA5,#00E6C3,#0A2A2A,#A8FFF0",
    window: "#032628",
    panel: "#0B3B3C",
    border: "#1A6364",
    input: "#063233",
    control: "#0D4546",
    control_hover: "#125C5B",
    control_press: "#1A7774",
    mid: "#114D4E",
    accent: "#00D9B8",
    accent_hover: "#1AE7C9",
    accent_press: "#00B59A",
    accent_text: "#001A16",
    row_hover: "#00D9B814",
};

/// The palette one theme lays over the look of Raven.
pub enum ThemeVariant {
    /// The design of the program: the green of Raven.
    Default,
    Blue,
    Violet,
    Teal,
}

impl ThemeVariant {
    fn colors(&self) -> Option<&'static ThemeColors> {
        match self {
            Self::Default => None,
            Self::Blue => Some(&BLUE),
            Self::Violet => Some(&VIOLET),
            Self::Teal => Some(&TEAL),
        }
    }
}

/// One theme of the ones Raven carries, for the list of themes.
pub struct LookEntry {
    /// The tag of the look, the one Rlook_set takes.
    pub look: RLook,
    /// The key of its name in the table of the texts.
    pub key: &'static str,
    /// The colors of its swatch in the menu: the window and the accent.
    pub swatch: [u32; 2],
    /// The palette laid over the look: the wallpaper themes share the
    /// glass of Raven but differ in colour and in what floats behind it.
    pub variant: ThemeVariant,
}

/// The themes Raven carries, in the order of the list of themes.
///
/// One entry for every origin that is really distinct: the four own looks
/// of Raven (the design of the program twice, asleep and in glass), the
/// high contrast of Raven twice, and the look of the user's desktop twice.
/// The looks of GNOME, Windows and macOS are not named: whichever of them
/// the machine has, `R_LOOK_NATIVE_...` resolves to it, and the three
/// palettes differed too little to deserve three names when the names
/// speak of one desktop at a time. (On this machine the native light was
/// measured #F3F3F3 with the blue of Windows beside #222226 with the blue
/// of GNOME for the own dark: near twins, one word for each mode is
/// honest.)
pub const LOOKS: &[LookEntry] = &[
    LookEntry {
        look: R_LOOK_RAVEN_DARK,
        key: "theme.raven.dark",
        swatch: [0x121821, 0x27B764],
        variant: ThemeVariant::Default,
    },
    LookEntry {
        look: R_LOOK_RAVEN_LIGHT,
        key: "theme.raven.light",
        swatch: [0xE9EDF2, 0x1E9E52],
        variant: ThemeVariant::Default,
    },
    LookEntry {
        look: R_LOOK_RAVEN_GLASS_DARK,
        key: "theme.raven.glass.dark",
        swatch: [0x0E1420, 0x27B764],
        variant: ThemeVariant::Default,
    },
    LookEntry {
        look: R_LOOK_RAVEN_GLASS_LIGHT,
        key: "theme.raven.glass.light",
        swatch: [0xEAF0F7, 0x1E9E52],
        variant: ThemeVariant::Default,
    },
    LookEntry {
        look: R_LOOK_RAVEN_HIGH_CONTRAST_DARK,
        key: "theme.raven.high_contrast.dark",
        swatch: [0x000000, 0xFFFF00],
        variant: ThemeVariant::Default,
    },
    LookEntry {
        look: R_LOOK_RAVEN_HIGH_CONTRAST_LIGHT,
        key: "theme.raven.high_contrast.light",
        swatch: [0xFFFFFF, 0x0000CC],
        variant: ThemeVariant::Default,
    },
    LookEntry {
        look: R_LOOK_NATIVE_DARK,
        key: "theme.system.dark",
        swatch: [0x222226, 0x3584E4],
        variant: ThemeVariant::Default,
    },
    LookEntry {
        look: R_LOOK_NATIVE_LIGHT,
        key: "theme.system.light",
        swatch: [0xF3F3F3, 0x3584E4],
        variant: ThemeVariant::Default,
    },
    // The three wallpapers: the same glass of Raven under three fields of
    // light. They are named apart, not three copies of the green look.
    LookEntry {
        look: R_LOOK_RAVEN_GLASS_DARK,
        key: "theme.wallpaper.blue",
        swatch: [0x0A1526, 0x2E9BFF],
        variant: ThemeVariant::Blue,
    },
    LookEntry {
        look: R_LOOK_RAVEN_GLASS_DARK,
        key: "theme.wallpaper.violet",
        swatch: [0x0D0614, 0xFF3D9A],
        variant: ThemeVariant::Violet,
    },
    LookEntry {
        look: R_LOOK_RAVEN_GLASS_DARK,
        key: "theme.wallpaper.teal",
        swatch: [0x04191A, 0x00D9B8],
        variant: ThemeVariant::Teal,
    },
];

/// The theme a saved key names, when the key is one of the list.
pub fn entry_for_key(key: &str) -> Option<&'static LookEntry> {
    LOOKS.iter().find(|entry| entry.key == key)
}

/// The theme the program opens on when the settings name none: the violet
/// wallpaper, the glass of Raven under a field of violet light. The glass
/// has something to frost on every renderer, and the violet is the face of
/// the program.
pub const DEFAULT_KEY: &str = "theme.wallpaper.violet";

/// The entry of the default theme.
pub fn default_entry() -> &'static LookEntry {
    entry_for_key(DEFAULT_KEY).expect("the default theme is in the list")
}

/// The key of the theme in use. The menu checks its own entry by this key:
/// the three wallpapers share one look, so the look alone cannot tell them
/// apart.
static CURRENT_KEY: Mutex<&'static str> = Mutex::new(DEFAULT_KEY);

/// The key of the theme that is on the window now.
pub fn current_key() -> &'static str {
    *CURRENT_KEY.lock().unwrap()
}

/// Lay one theme of the list over one look of Raven.
pub fn use_theme(entry: &LookEntry, window: Rid) {
    *CURRENT_KEY.lock().unwrap() = entry.key;
    use_look_variant(entry.look, &entry.variant, window);
}

/// True when a look takes our whole design over it: the four own looks of
/// Raven. The rest keep the palette and the metrics of their family.
fn full_overlay(look: RLook) -> bool {
    matches!(
        look,
        R_LOOK_RAVEN_DARK | R_LOOK_RAVEN_LIGHT | R_LOOK_RAVEN_GLASS_DARK | R_LOOK_RAVEN_GLASS_LIGHT
    )
}

/// True when a look is dark: it chooses one of the two palettes of ours.
fn look_is_dark(look: RLook) -> bool {
    !matches!(look, R_LOOK_RAVEN_LIGHT | R_LOOK_RAVEN_GLASS_LIGHT)
}

/// True when the glass of the look has to shine through our surfaces.
fn look_is_glass(look: RLook) -> bool {
    matches!(look, R_LOOK_RAVEN_GLASS_DARK | R_LOOK_RAVEN_GLASS_LIGHT)
}

/// True when a look keeps its own palette and only our geometry lies over it.
fn plain_look(look: RLook) -> bool {
    !full_overlay(look)
}

/// A color of the library as the text a theme reads (`#RRGGBBAA`).
fn color_hex(r: f32, g: f32, b: f32, a: f32) -> String {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        byte(r),
        byte(g),
        byte(b),
        byte(a)
    )
}

/// The head of the theme: the colors and the surfaces of one approach.
const HEAD_DARK: &str = r##"
<Theme Name="VanishBuster" Accent="#27B764">
    <Colors
        Window="#121821"
        Panel="#1C2632"
        Border="#2C3846"
        Text="#E4EBF4"
        TextDisabled="#7C8A9A"
        TextPlaceholder="#9AABB8"
        Accent="#27B764"
        AccentHovered="#2FC873"
        AccentPressed="#1EA05A"
        AccentText="#08130D"
        Control="#212C38"
        ControlHovered="#2A3746"
        ControlPressed="#333F4F"
        ControlBorder="#2C3846"
        Input="#161D28"
        Focus="#27B764"
        Selection="#27B76433"
        RowHovered="#FFFFFF12"
        Track="#161D28"
        Handle="#37455A"
        HandleHovered="#46566C"
        Separator="#FFFFFF10"
        Header="#1C2632"
        HeaderHovered="#26313F"
        TabActive="#27B764"
        Popup="#1C2632"
        PopupBorder="#2C3846"
        Shadow="#0000008C"
        Tooltip="#232F3D"
        TooltipText="#E4EBF4"
        Switch="#27B764"
        Success="#27B764"
        Warning="#E0B341"
        Danger="#E8636F"
        Link="#5FB3F2"/>

    <Style Class="card" Panel="#1C2632" Border="#2C3846" CornerRadius="14"
            BorderWidth="1" ShadowColor="#00000040" ShadowSize="22"/>
    <Style Class="code" Panel="#161D28" CornerRadius="9" BorderWidth="0"/>
    <Style Class="chip" Panel="#232F3D" CornerRadius="99" BorderWidth="0"/>
    <Style Widget="Label" Class="chip-text" Text="#A9B8C6" FontSize="12"/>
    <Style Class="badge" Panel="#232F3D" CornerRadius="99" BorderWidth="0"/>
    <Style Widget="Label" Class="badge-text" Text="#E4EBF4"/>
    <Style Class="danger-badge" Panel="#3A2328" CornerRadius="14" BorderWidth="0"/>
    <Style Widget="Label" Class="danger-badge-text" Text="#FFB7C0"/>
    <Style Class="dialog" Panel="#1C2632" Border="#2C3846" CornerRadius="18"
            BorderWidth="1" ShadowColor="#00000059" ShadowSize="56"/>

    <Style Widget="Label" Class="eyebrow" Text="#9FADB9" FontSize="11"/>
    <Style Widget="Label" Class="title" Text="#E4EBF4"/>
    <Style Widget="Label" Class="row" Text="#C8D3DF"/>
    <Style Widget="Label" Class="hint" Text="#8A98A8"/>
    <Style Widget="Label" Class="path" Text="#5FB3F2" FontSize="12"/>
    <Style Widget="Label" Class="empty" Text="#8A98A8"/>
    <Style Widget="Label" Class="count" Text="#9AABB8" FontSize="11"/>
    <Style Widget="Label" Class="number" Text="#E4EBF4" FontSize="22"/>

    <Style Widget="Button" Class="danger" Accent="#C2414F" AccentHovered="#D14E5C"
            AccentPressed="#A93441" Foreground="#FFFFFF"/>
    <Style Widget="Button" Class="quiet" Background="None" BorderWidth="0" CornerRadius="99"
            Foreground="#9AABB8"/>
    <Style Widget="Button" Class="quiet" State="Hovered" Background="#FFFFFF0D" Foreground="#E4EBF4"/>
    <Style Widget="Button" Class="quiet" State="Pressed" Background="#FFFFFF12" Foreground="#E4EBF4"/>
"##;

/// The same, in the light ones: paper instead of slate.
const HEAD_LIGHT: &str = r##"
<Theme Name="VanishBuster" Accent="#1E9E52">
    <Colors
        Window="#E9EDF2"
        Panel="#FFFFFF"
        Border="#D8DFE8"
        Text="#1B2430"
        TextDisabled="#9AA6B2"
        TextPlaceholder="#7D8A99"
        Accent="#1E9E52"
        AccentHovered="#28BE6C"
        AccentPressed="#178745"
        AccentText="#08130D"
        Control="#F2F5F9"
        ControlHovered="#E8EDF3"
        ControlPressed="#DFE6ED"
        ControlBorder="#D8DFE8"
        Input="#F1F4F8"
        Focus="#1E9E52"
        Selection="#1E9E5229"
        RowHovered="#00000010"
        Track="#E7EBF1"
        Handle="#B3BDC9"
        HandleHovered="#98A4B2"
        Separator="#00000014"
        Header="#FFFFFF"
        HeaderHovered="#EEF2F6"
        TabActive="#1E9E52"
        Popup="#FFFFFF"
        PopupBorder="#D8DFE8"
        Shadow="#00000026"
        Tooltip="#303945"
        TooltipText="#FFFFFF"
        Switch="#1E9E52"
        Success="#1E9E52"
        Warning="#C08A19"
        Danger="#D5485F"
        Link="#1B77C9"/>

    <Style Class="card" Panel="#FFFFFF" Border="#DCE3EA" CornerRadius="14"
            BorderWidth="1" ShadowColor="#0000001A" ShadowSize="22"/>
    <Style Class="code" Panel="#F1F4F8" CornerRadius="9" BorderWidth="0"/>
    <Style Class="chip" Panel="#EAEEF4" CornerRadius="99" BorderWidth="0"/>
    <Style Widget="Label" Class="chip-text" Text="#4F5C6A" FontSize="12"/>
    <Style Class="badge" Panel="#EDF1F6" CornerRadius="99" BorderWidth="0"/>
    <Style Widget="Label" Class="badge-text" Text="#1B2430"/>
    <Style Class="danger-badge" Panel="#FAE5E8" CornerRadius="14" BorderWidth="0"/>
    <Style Widget="Label" Class="danger-badge-text" Text="#B23A4A"/>
    <Style Class="dialog" Panel="#FFFFFF" Border="#DCE3EA" CornerRadius="18"
            BorderWidth="1" ShadowColor="#00000038" ShadowSize="56"/>

    <Style Widget="Label" Class="eyebrow" Text="#6B7887" FontSize="11"/>
    <Style Widget="Label" Class="title" Text="#1B2430"/>
    <Style Widget="Label" Class="row" Text="#3A4653"/>
    <Style Widget="Label" Class="hint" Text="#76828E"/>
    <Style Widget="Label" Class="path" Text="#1B77C9" FontSize="12"/>
    <Style Widget="Label" Class="empty" Text="#76828E"/>
    <Style Widget="Label" Class="count" Text="#626E7C" FontSize="11"/>
    <Style Widget="Label" Class="number" Text="#1B2430" FontSize="22"/>

    <Style Widget="Button" Class="danger" Accent="#C0394C" AccentHovered="#D2475A"
            AccentPressed="#A62F41" Foreground="#FFFFFF"/>
    <Style Widget="Button" Class="quiet" Background="None" BorderWidth="0" CornerRadius="99"
            Foreground="#66737F"/>
    <Style Widget="Button" Class="quiet" State="Hovered" Background="#0000000D" Foreground="#1B2430"/>
    <Style Widget="Button" Class="quiet" State="Pressed" Background="#00000014" Foreground="#1B2430"/>
"##;

/// The glass of our own looks: the surfaces of the parts that float open a
/// little, so the wallpaper and the things behind them shine through,
/// frosted. Only what floats and what the eye walks slowly by is in this
/// two pieces of XML; the small and the many are turned solid just after.
const GLASS_DARK: &str = r##"
    <Style Class="card" Panel="#1C2632E6" ShadowColor="#00000059"/>
    <Style Class="code" Panel="#161D28E0"/>
    <Style Class="chip" Panel="#232F3DD9"/>
    <Style Class="badge" Panel="#232F3DD9"/>
    <Style Class="dialog" Panel="#1C2632E6" ShadowColor="#0000006E"/>
"##;

const GLASS_LIGHT: &str = r##"
    <Style Class="card" Panel="#FFFFFFE6" ShadowColor="#0000002E"/>
    <Style Class="code" Panel="#F1F4F8E0"/>
    <Style Class="chip" Panel="#EAEEF4D9"/>
    <Style Class="badge" Panel="#EDF1F6D9"/>
    <Style Class="dialog" Panel="#FFFFFFE6" ShadowColor="#00000040"/>
"##;

/// The discipline of the glass: under a glass look every widget that gives
/// no material of its own would be made of frosted glass (the look asks
/// for it in the library), and every surface of glass asks the renderer to
/// copy and blur what stands behind it while it lives. Small and many ones
/// are made solid here — every button, every box of a mark, every row and
/// every pill — so the number of copies per frame stays in the handful of
/// the parts that float. A rule of the same widget and the same class
/// later in the theme only adds to what the first gave, so the textures of
/// the factors and the squares of the marks keep everything they had.
const GLASS_SOLID: &str = r##"
    <!-- the look marks bars, lists, boxes of changes and the like: ours
         have no glass to earn and are drawn every frame -->
    <Style Widget="Button" Material="Solid"/>
    <Style Widget="Checkbox" Material="Solid"/>
    <Style Widget="HeaderBar" Material="Solid"/>
    <Style Widget="TextInput" Material="Solid"/>
    <Style Widget="Table" Material="Solid"/>
    <Style Widget="ListView" Material="Solid"/>
    <Style Widget="ScrollBox" Material="Solid"/>
    <Style Widget="ProgressBar" Material="Solid"/>
    <!-- the pills come by the dozen and stand still -->
    <Style Class="chip" Material="Solid"/>
    <Style Class="badge" Material="Solid"/>
    <Style Class="danger-badge" Material="Solid"/>
"##;

/// The overlay over the looks that keep their own face (the high contrast
/// of Raven, and the looks of the desktops): the geometry of the parts of
/// the program only. No metric is named — the sizes of the controls, the
/// radii and the font are the ones of the look, so Windows keeps its flat
/// corners, macOS its shallow controls and GNOME its tall ones, and no two
/// looks copy one another. The tints of the pills and the boxes are alphas
/// of black, which sit well on a dark palette and on a light one.
/// The line the dark high contrast look adds to the plain overlay. Its own
/// selection is the cyan of the accent seen through, and the table keeps the
/// text of the look over it: white on a pale teal. A deeper cyan, solid under
/// the same white, keeps the chosen row as loud as the rest of the look.
const HC_SELECTION_DARK: &str = r##"<Colors Selection="#005F70"/>"##;

const PLAIN: &str = r##"
<Theme Name="VanishBuster">

    <!-- the list and the table float inside a card: no box of their own, so
         the card keeps the corners -->
    <Style Widget="Table" Input="#00000000" Border="#00000000" Focus="#00000000"
            Header="#00000000" HeaderHovered="#00000000" CornerRadius="14"/>
    <Style Widget="ListView" Input="#00000000" Border="#00000000" Focus="#00000000"/>
    <!-- the bars of the scroll: the thumb alone floats in -->
    <Style Widget="Table" Track="#00000000"/>
    <Style Widget="ListView" Track="#00000000"/>
    <Style Widget="ScrollBox" Track="#00000000"/>
    <!-- the box of a check: a rounded square, like ours -->
    <Style Widget="Checkbox" Part="Box" CornerRadius="6"/>

    <!-- our cards float on the panel of the look itself; the tint is a
         middle gray, so it lifts a card on a dark panel and settles one on
         a light panel -->
    <Style Class="card" Panel="#8080801A" CornerRadius="14" ShadowColor="#00000030" ShadowSize="22"/>
    <Style Class="code" Panel="#80808026" CornerRadius="9" BorderWidth="0"/>
    <Style Class="chip" Panel="#80808026" CornerRadius="99" BorderWidth="0"/>
    <Style Class="badge" Panel="#80808026" CornerRadius="99" BorderWidth="0"/>
    <!-- the question: its shape here, its color from the look, which gives
         the solid color of its popups (see `load`). A tint of the panel would
         be a window on the table: the words of the question would be read
         over the rows behind it. -->
    <Style Class="dialog" CornerRadius="18" ShadowColor="#00000040" ShadowSize="56"/>

    <!-- the removal is a danger in every look -->
    <Style Class="danger-badge" Panel="#3A2328" CornerRadius="14" BorderWidth="0"/>
    <Style Widget="Label" Class="danger-badge-text" Text="#FFB7C0"/>
    <Style Widget="Button" Class="danger" Accent="#C2414F" AccentHovered="#D14E5C"
            AccentPressed="#A93441" Foreground="#FFFFFF"/>
</Theme>
"##;

/// The middle of the theme: what does not change with the approach —
/// the sizes, and the parts that carry no surface of their own.
const COMMON: &str = r##"
    <Metrics
        FontSize="14"
        CornerRadius="9"
        BorderWidth="1"
        ControlHeight="34"
        PaddingX="14"
        PaddingY="9"
        Spacing="12"
        ScrollbarSize="10"
        RowHeight="36"
        Indent="14"
        SplitterSize="8"
        CheckSize="18"
        SliderHandleSize="14"
        PopupRadius="14"/>

    <!-- the list and the table float inside a card: no box of their own, so
         the card keeps the corners. The Border role is the frame the widget
         draws by itself (a hairline a step inside the card, square where
         the card is round); the Header the band of the labels (a square
         that reached over the rounded corners from the inside) -->
    <Style Widget="Table" Input="#00000000" Border="#00000000" Focus="#00000000"
            Header="#00000000" HeaderHovered="#00000000" CornerRadius="14"/>
    <Style Widget="ListView" Input="#00000000" Border="#00000000" Focus="#00000000"/>
    <!-- the bars of the scroll: no square strip of a track that would stand
         proud of the rounded card at its corners; the thumb alone floats in,
         a capsule wider only under the pointer (HandleHovered) -->
    <Style Widget="Table" Track="#00000000"/>
    <Style Widget="ListView" Track="#00000000"/>
    <Style Widget="ScrollBox" Track="#00000000"/>
    <!-- the box of a check: a rounded square, two notches rounder than the
         sharp default, and one notch cheaper than the circle of a radio -->
    <Style Widget="Checkbox" Part="Box" CornerRadius="6"/>
</Theme>
"##;

/// Give a theme to the library, and keep its name.
///
/// It is done before the window is built, so that every widget takes the
/// colors of the theme instead of the ones of the look of Raven. The
/// program opens on the violet wallpaper: the glass of Raven under a field
/// of violet light, so every floating surface frosts a field of its own.
pub fn apply() {
    let entry = default_entry();
    load(entry.look, &entry.variant, None);
}

/// Lay our theme over the look that is named, and let the window take it.
///
/// The theme that is loaded carries no look of its own, so it is laid over
/// the look, and every look of Raven follows it. The color under everything
/// is read from the theme as it stands laid — ours where we give one, the
/// look's own where we keep our hands off — and under a glass look the
/// wallpaper of the look is painted inside the window, so the cards frost a
/// field of light that belongs to the theme in both renderers. The user can
/// choose the real desktop instead: with Vulkan the window then sees through
/// and the veil carries a quarter of the accent of the theme.
fn use_look_variant(look: RLook, variant: &ThemeVariant, window: Rid) {
    // The look goes first: a look that keeps its own palette gives the
    // question the color of its popups, and that color is read from the look
    // in use. The color is made solid: a question is never seen through.
    unsafe { Rlook_set(look) };
    if plain_look(look) {
        // The overlay is laid before the color is read, and with no color of
        // its own for the question: the theme that was in use may name a
        // popup, and the question of this look must take the color of this
        // look. The second laying names it.
        load(look, variant, None);
        let (mut r, mut g, mut b) = (0.0, 0.0, 0.0);
        let mut a = 1.0;
        unsafe { Rtheme_get_color(R_COLOR_POPUP, &mut r, &mut g, &mut b, &mut a) };
        let question = color_hex(r, g, b, 1.0);
        load(look, variant, Some(&question));
    } else {
        load(look, variant, None);
    }
    unsafe {
        let (mut r, mut g, mut b, mut alpha) = (0.0, 0.0, 0.0, 1.0);
        Rtheme_get_color(R_COLOR_WINDOW, &mut r, &mut g, &mut b, &mut alpha);
        let glass = look_is_glass(look);
        let desktop = glass
            && crate::DESKTOP_BACKDROP.load(std::sync::atomic::Ordering::Relaxed)
            && !crate::USE_GL.load(std::sync::atomic::Ordering::Relaxed);
        if desktop {
            // The real desktop stands behind the window, seen through every
            // part that carries no surface of its own. A veil of the color
            // of the window keeps the words readable; a quarter of the
            // accent in it carries the colors of the theme instead of
            // leaving a nearly black field over the desktop.
            let (mut ar, mut ag, mut ab, mut aa) = (0.0, 0.0, 0.0, 1.0);
            Rtheme_get_color(R_COLOR_ACCENT, &mut ar, &mut ag, &mut ab, &mut aa);
            const ACCENT_MIX: f32 = 0.25;
            Rwindow_set_backdrop(window, R_BACKDROP_BLUR);
            Rwindow_set_background(window, R_INVALID_ID);
            Rwindow_set_clear_color(
                window,
                r + (ar - r) * ACCENT_MIX,
                g + (ag - g) * ACCENT_MIX,
                b + (ab - b) * ACCENT_MIX,
                0.62,
            );
        } else if glass {
            // The field of the theme is painted inside the window. The glass
            // cards frost it, and the bare parts (the bar, the status) take
            // the color of the window over it. Nothing of the desktop washes
            // out the colors: a theme reads the same with Vulkan and OpenGL.
            Rwindow_set_backdrop(window, R_BACKDROP_NONE);
            Rwindow_set_background(window, Rtheme_get_wallpaper());
            Rwindow_set_clear_color(window, r, g, b, 1.0);
        } else {
            // A solid look keeps its window painted with its own color.
            Rwindow_set_backdrop(window, R_BACKDROP_NONE);
            Rwindow_set_background(window, R_INVALID_ID);
            Rwindow_set_clear_color(window, r, g, b, 1.0);
        }
    }
}

/// True when a chosen row is filled with a color of its own.
///
/// The own looks of the program tint the chosen row only, and the calm color
/// of a kind still reads over the tint. The high contrast looks fill it
/// instead: their selection washes over the calm colors, so the caller gives
/// the row the color of the text.
pub fn selection_hides_kind() -> bool {
    matches!(
        unsafe { Rlook_get() },
        R_LOOK_RAVEN_HIGH_CONTRAST_DARK | R_LOOK_RAVEN_HIGH_CONTRAST_LIGHT
    )
}

/// Lay the palette of a wallpaper over the dark head of the program.
///
/// The head is one piece of text, so its own words are changed in place:
/// the field of the window, the surfaces that float on it and the color
/// that answers the hand. The light text and the colors of danger and of
/// warning are kept: they are the same on every dark field, and changing
/// them would make the question less clear, not more like the picture.
/// The wallpaper is written in the head before the library reads it: Raven
/// makes the field and its strokes from the colors, with no file on disk.
fn recolor(head: &str, c: &ThemeColors) -> String {
    let mut out = head.to_string();
    let changes = [
        ("#121821", c.window),
        ("#1C2632", c.panel),
        ("#2C3846", c.border),
        ("#161D28", c.input),
        ("#212C38", c.control),
        ("#2A3746", c.control_hover),
        ("#333F4F", c.control_press),
        ("#232F3D", c.mid),
        ("#27B764", c.accent),
        ("#2FC873", c.accent_hover),
        ("#1EA05A", c.accent_press),
        ("#08130D", c.accent_text),
        ("#FFFFFF12", c.row_hover),
    ];
    for (from, to) in changes {
        out = out.replace(from, to);
    }
    // The accent of the head carries the wallpaper; the one in Colors does
    // not, and a theme may be written out and read back by the library.
    let from = format!("Accent=\"{}\">", c.accent);
    let to = format!("Accent=\"{}\" Wallpaper=\"{}\">", c.accent, c.wallpaper);
    out.replacen(&from, &to, 1)
}

/// Read the theme for `look` into the library and make it the one in use.
///
/// `question` is the solid color the question takes when the look keeps its
/// own palette (see `use_look`); the looks of the program name theirs in
/// their own head, and pass nothing.
fn load(look: RLook, variant: &ThemeVariant, question: Option<&str>) {
    let xml = if full_overlay(look) {
        let head = if look_is_dark(look) {
            HEAD_DARK
        } else {
            HEAD_LIGHT
        };
        let head = match variant.colors() {
            Some(colors) => recolor(head, colors),
            None => head.to_string(),
        };
        let glass = if look_is_glass(look) {
            let tint = if look_is_dark(look) {
                GLASS_DARK
            } else {
                GLASS_LIGHT
            };
            format!("{}\n{}", tint, GLASS_SOLID)
        } else {
            String::new()
        };
        format!("{}\n{}\n{}", head, glass, COMMON)
    } else {
        let mut xml = PLAIN.to_string();
        if let Some(panel) = question {
            xml = xml.replace(
                "</Theme>",
                &format!(
                    "    <Style Class=\"dialog\" Panel=\"{}\"/>\n</Theme>",
                    panel
                ),
            );
        }
        if look == R_LOOK_RAVEN_HIGH_CONTRAST_DARK {
            xml = xml.replace("</Theme>", &format!("{}\n</Theme>", HC_SELECTION_DARK));
        }
        xml
    };
    let given = unsafe { Rtheme_load_from_memory(xml.as_ptr() as *const c_char, xml.len()) };
    let given = unsafe { text(given) };
    if given.is_empty() {
        eprintln!("vanish-buster-gui: the theme was not read");
        return;
    }
    let used = cstr(&given);
    unsafe {
        Rtheme_use(used.as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_of_the_library_is_the_text_of_a_theme() {
        assert_eq!(color_hex(0.0, 1.0, 0.5, 1.0), "#00FF80FF");
        assert_eq!(color_hex(0.2, 0.4, 0.6, 0.0), "#33669900");
    }

    #[test]
    fn the_main_theme_is_the_violet_wallpaper() {
        let entry = default_entry();
        assert_eq!(entry.key, DEFAULT_KEY);
        assert_eq!(entry.key, "theme.wallpaper.violet");
        assert!(matches!(entry.variant, ThemeVariant::Violet));
        assert_eq!(entry.look, R_LOOK_RAVEN_GLASS_DARK);
    }

    /// The three wallpapers are named apart: the menu cannot tell them by
    /// their look, because all three use the glass of Raven.
    #[test]
    fn the_wallpapers_are_their_own_themes() {
        let wallpapers: Vec<_> = LOOKS
            .iter()
            .filter(|entry| !matches!(entry.variant, ThemeVariant::Default))
            .collect();
        assert_eq!(wallpapers.len(), 3);
        let mut keys = std::collections::HashSet::new();
        for entry in wallpapers {
            assert_eq!(entry.look, R_LOOK_RAVEN_GLASS_DARK);
            assert!(keys.insert(entry.key), "two wallpapers share a key");
        }
        assert_eq!(
            entry_for_key("theme.wallpaper.teal").unwrap().key,
            "theme.wallpaper.teal"
        );
        assert!(entry_for_key("theme.wallpaper.missing").is_none());
    }

    /// A wallpaper theme keeps the words of the program but changes its
    /// field, its accent and the wallpaper Raven draws behind the glass.
    #[test]
    fn a_wallpaper_changes_the_field_and_the_accent() {
        let blue = recolor(HEAD_DARK, &BLUE);
        assert!(blue.contains("Wallpaper=\"#070F1E,"));
        assert!(blue.contains("Accent=\"#2E9BFF\""));
        assert!(blue.contains("Window=\"#071830\""));
        assert!(!blue.contains("#27B764"));
        assert!(blue.contains("Warning=\"#E0B341\""));
        let teal = recolor(HEAD_DARK, &TEAL);
        assert!(teal.contains("Accent=\"#00D9B8\""));
        assert!(teal.contains("Wallpaper=\"#021414,"));
    }

    /// The question of a look that keeps its own palette takes the solid
    /// color of its popups, never a tint that lets the table read through.
    #[test]
    fn a_question_never_takes_a_tint_of_its_own() {
        assert!(!PLAIN.contains("Class=\"dialog\" Panel=\"#"));
        let panel = color_hex(54.0 / 255.0, 54.0 / 255.0, 58.0 / 255.0, 1.0);
        assert_eq!(panel, "#36363AFF");
        let xml = PLAIN.replace(
            "</Theme>",
            &format!(
                "    <Style Class=\"dialog\" Panel=\"{}\"/>\n</Theme>",
                panel
            ),
        );
        assert!(xml.contains("<Style Class=\"dialog\" Panel=\"#36363AFF\"/>"));
    }
}
