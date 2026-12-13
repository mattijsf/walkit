// SPDX-License-Identifier: GPL-3.0-or-later
// Generates spec/maki-docs.json and ensures spec/skin-docs.json contains the complete
// schema of Modern XML elements, global GuiObject attributes, Winamp actions, text displays,
// component GUIDs, and Classic cursor slots.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { CLASS_DOCS, MEMBER_DOCS } from "../docs/public/skinning/maki-api-docs.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, "..");

// 1. Build spec/maki-docs.json
const rawMaki = JSON.parse(
  fs.readFileSync(path.join(root, "docs/public/skinning/maki-api-raw.json"), "utf8"),
);

const makiClasses = rawMaki.map((cls) => {
  const cdoc = CLASS_DOCS[cls.name] || {};
  const mapMember = (m, isEvent) => {
    const key = m.name.toLowerCase();
    const doc = MEMBER_DOCS[key] || {};
    const fallbackSig =
      m.arity === 0
        ? `${m.name}()`
        : `${m.name}(${Array.from({ length: m.arity }, (_, i) => `arg${i + 1}`).join(", ")})`;
    return {
      name: m.name,
      sig: doc.sig || fallbackSig,
      arity: m.arity,
      ret: m.ret,
      is_event: isEvent,
      desc: doc.desc || "",
    };
  };
  return {
    name: cls.name,
    guid: cls.guid,
    parent: cls.parent || null,
    summary: cdoc.summary || "",
    example: cdoc.example || "",
    methods: (cls.methods || []).map((m) => mapMember(m, false)),
    events: (cls.events || []).map((e) => mapMember(e, true)),
  };
});

const makiOut = {
  version: 1,
  classes: makiClasses,
};

fs.writeFileSync(
  path.join(root, "spec/maki-docs.json"),
  JSON.stringify(makiOut, null, 2) + "\n",
);

const totalMembers = makiClasses.reduce((s, c) => s + c.methods.length + c.events.length, 0);
const documentedMembers = makiClasses.reduce(
  (s, c) =>
    s +
    c.methods.filter((m) => m.desc).length +
    c.events.filter((e) => e.desc).length,
  0,
);
console.log(
  `Generated spec/maki-docs.json: ${makiClasses.length} classes, ${totalMembers} members (${documentedMembers} documented)`,
);

// 2. Expand spec/skin-docs.json with complete Modern XML schema, global attrs, actions, displays, GUIDs, Classic cursors
const skinDocsPath = path.join(root, "spec/skin-docs.json");
const skinDocs = JSON.parse(fs.readFileSync(skinDocsPath, "utf8"));

skinDocs.version = 2;

skinDocs.classic_cursors = [
  { file: "normal.cur", window: "Main Window", kind: "Arrow", summary: "Default pointer over Main Window body, buttons, and inactive areas." },
  { file: "titlebar.cur", window: "Main Window", kind: "Move", summary: "Shown over the Main Window titlebar (drag to move window)." },
  { file: "close.cur", window: "Main Window & Shade", kind: "Close", summary: "Shown over the close (X) button on Main Window and Main Shade." },
  { file: "min.cur", window: "Main Window & Shade", kind: "Arrow", summary: "Shown over the minimize (_) button." },
  { file: "winbut.cur", window: "Main Window & Shade", kind: "Arrow", summary: "Shown over the windowshade toggle button." },
  { file: "mainmenu.cur", window: "Main Window", kind: "Arrow", summary: "Shown over the top-left Winamp system menu button." },
  { file: "posbar.cur", window: "Main Window", kind: "HorizontalSlide", summary: "Shown over the track seek/position bar." },
  { file: "volbal.cur", window: "Main Window", kind: "HorizontalSlide", summary: "Shared cursor shown over both the Volume and Balance sliders." },
  { file: "songname.cur", window: "Main Window", kind: "HorizontalSlide", summary: "Shown over the scrolling song title display." },
  { file: "wsnormal.cur", window: "Main Windowshade", kind: "Arrow", summary: "Default pointer over the 275×14 Main Windowshade bar." },
  { file: "wsposbar.cur", window: "Main Windowshade", kind: "HorizontalSlide", summary: "Shown over the mini seek slider in Main Windowshade." },
  { file: "mmenu.cur", window: "Main Windowshade", kind: "Arrow", summary: "Shown over the left menu button in Main Windowshade." },
  { file: "eqnormal.cur", window: "Equalizer", kind: "Arrow", summary: "Default pointer over the Equalizer window." },
  { file: "eqtitle.cur", window: "Equalizer", kind: "Move", summary: "Shown over the Equalizer titlebar." },
  { file: "eqclose.cur", window: "Equalizer", kind: "Close", summary: "Shown over the Equalizer close button." },
  { file: "eqslid.cur", window: "Equalizer", kind: "VerticalSlide", summary: "Shown over the EQ preamp and 10 vertical frequency band sliders." },
  { file: "pnormal.cur", window: "Playlist Editor", kind: "Arrow", summary: "Default pointer over the Playlist Editor." },
  { file: "ptbar.cur", window: "Playlist Editor", kind: "Move", summary: "Shown over the Playlist Editor titlebar." },
  { file: "pclose.cur", window: "Playlist & Shade", kind: "Close", summary: "Shown over the Playlist Editor close button." },
  { file: "pwinbut.cur", window: "Playlist & Shade", kind: "Arrow", summary: "Shown over the Playlist windowshade button." },
  { file: "pvscroll.cur", window: "Playlist Editor", kind: "VerticalSlide", summary: "Shown over the Playlist vertical scrollbar." },
  { file: "psize.cur", window: "Playlist Editor", kind: "Resize", summary: "Shown over the bottom-right Playlist resize grip." },
  { file: "pwsnorm.cur", window: "Playlist Shade", kind: "Arrow", summary: "Default pointer over the Playlist Windowshade bar." },
  { file: "pwssize.cur", window: "Playlist Shade", kind: "HorizontalSlide", summary: "Shown over the right horizontal resize grip on Playlist Windowshade." },
];

skinDocs.global_gui_attrs = [
  { name: "id", type: "string", desc: "Unique identifier used by MAKI findObject(\"...\") and <sendparams target=\"...\"/>." },
  { name: "x", type: "int", desc: "Horizontal offset in 1× logical pixels from parent's left edge (or right edge when relatx=\"1\")." },
  { name: "y", type: "int", desc: "Vertical offset in 1× logical pixels from parent's top edge (or bottom edge when relaty=\"1\")." },
  { name: "w", type: "int", desc: "Width in 1× logical pixels (or relative delta when relatw=\"1\", or 0 to auto-size from bitmap)." },
  { name: "h", type: "int", desc: "Height in 1× logical pixels (or relative delta when relath=\"1\", or 0 to auto-size from bitmap)." },
  { name: "relatx", type: "0|1|2", desc: "0 = absolute x, 1 = offset from parent right edge, 2 = proportional (0..10000)." },
  { name: "relaty", type: "0|1|2", desc: "0 = absolute y, 1 = offset from parent bottom edge, 2 = proportional (0..10000)." },
  { name: "relatw", type: "0|1|2", desc: "0 = fixed width, 1 = parent width + w (e.g. w=\"-16\"), 2 = proportional." },
  { name: "relath", type: "0|1|2", desc: "0 = fixed height, 1 = parent height + h (e.g. h=\"-24\"), 2 = proportional." },
  { name: "fitparent", type: "0|1", desc: "Shorthand for x=\"0\" y=\"0\" w=\"0\" h=\"0\" relatw=\"1\" relath=\"1\"." },
  { name: "visible", type: "0|1", desc: "Initial visibility (default 1). Set 0 to start hidden and reveal via MAKI show()." },
  { name: "alpha", type: "0..255", desc: "Widget opacity (0 = invisible, 255 = fully opaque)." },
  { name: "activealpha", type: "0..255", desc: "Opacity when the parent window has focus." },
  { name: "inactivealpha", type: "0..255", desc: "Opacity when the parent window is unfocused." },
  { name: "ghost", type: "0|1", desc: "1 = completely transparent to mouse clicks (pointer passes through to widgets underneath)." },
  { name: "sysregion", type: "0|1|-1|-2", desc: "1 = add opaque bitmap pixels to window shape; -1 = subtract; -2 = bounding rect; 0 = ignore." },
  { name: "rectrgn", type: "0|1", desc: "1 = use rectangular hit/shape region instead of bitmap alpha mask." },
  { name: "regionop", type: "0|1|-1", desc: "Boolean operation when combining this widget's region with the parent window shape." },
  { name: "tooltip", type: "string", desc: "Hover tooltip text shown over this widget." },
  { name: "move", type: "0|1", desc: "1 = dragging this widget moves the parent window (like a titlebar)." },
  { name: "cursor", type: "cursor-id", desc: "Custom cursor ID (declared via <cursor>) shown when hovering this widget." },
  { name: "gammagroup", type: "string", desc: "Color theme <gammagroup> applied to this widget's rendered bitmap/colors." },
  { name: "droptarget", type: "string", desc: "Drag-and-drop target ID (e.g. \"pldr\" for playlist files)." },
  { name: "dblclickaction", type: "action", desc: "Action executed on double-click (e.g. \"SWITCH;shade\")." },
  { name: "nofocus", type: "0|1", desc: "1 = clicking this widget does not steal keyboard focus." },
  { name: "minimum_w", type: "int", desc: "Minimum resized width in logical pixels (on <layout>)." },
  { name: "minimum_h", type: "int", desc: "Minimum resized height in logical pixels (on <layout>)." },
  { name: "maximum_w", type: "int", desc: "Maximum resized width in logical pixels (on <layout>)." },
  { name: "maximum_h", type: "int", desc: "Maximum resized height in logical pixels (on <layout>)." },
];

skinDocs.actions = [
  { name: "PLAY", desc: "Start or restart audio playback." },
  { name: "PAUSE", desc: "Pause or resume playback." },
  { name: "STOP", desc: "Stop playback and reset position to 0." },
  { name: "PREV", desc: "Skip to the previous track in the playlist." },
  { name: "NEXT", desc: "Skip to the next track in the playlist." },
  { name: "EJECT", desc: "Open file dialog / load media." },
  { name: "SEEK", desc: "Bind a <slider> to the current track playback position." },
  { name: "VOLUME", desc: "Bind a <slider> to master volume (0..255)." },
  { name: "PAN", desc: "Bind a <slider> to stereo balance (-127..127)." },
  { name: "EQ_BAND", desc: "Bind a <slider> to EQ band param=\"1\"..\"10\"." },
  { name: "EQ_PREAMP", desc: "Bind a <slider> to EQ preamp gain." },
  { name: "EQ_AUTO", desc: "Toggle EQ Auto-load presets." },
  { name: "TOGGLE", desc: "Show/hide a container specified in param=\"container_id\" or component guid:{...}." },
  { name: "SWITCH", desc: "Switch the current container to the layout named in param=\"layout_id\"." },
  { name: "MINIMIZE", desc: "Minimize Winamp to the taskbar." },
  { name: "CLOSE", desc: "Close the parent window (or exit Winamp on the main container)." },
  { name: "SYSMENU", desc: "Open the Winamp system menu." },
  { name: "CONTROLMENU", desc: "Open the window control menu." },
  { name: "PE_ADD", desc: "Playlist Editor: Add files/URL menu." },
  { name: "PE_REM", desc: "Playlist Editor: Remove selected/crop menu." },
  { name: "PE_SEL", desc: "Playlist Editor: Selection menu." },
  { name: "PE_MISC", desc: "Playlist Editor: Misc/Sort menu." },
  { name: "PE_LIST", desc: "Playlist Editor: Manage playlist menu." },
  { name: "VID_FS", desc: "Video window: Toggle fullscreen." },
  { name: "VID_1X", desc: "Video window: 1× native size." },
  { name: "VID_2X", desc: "Video window: 2× size." },
  { name: "VID_MISC", desc: "Video window: Options menu." },
  { name: "CB_PREV", desc: "ComponentBucket: Scroll left/up." },
  { name: "CB_NEXT", desc: "ComponentBucket: Scroll right/down." },
];

skinDocs.text_displays = [
  { name: "songname", desc: "Formatted song title (Artist - Title), scrolls when ticker=\"1\"." },
  { name: "songtitle", desc: "Track title metadata only." },
  { name: "songartist", desc: "Track artist metadata." },
  { name: "songalbum", desc: "Track album metadata." },
  { name: "songlength", desc: "Total track length (MM:SS)." },
  { name: "songinfo", desc: "Bitrate + sample rate + channels summary." },
  { name: "songbitrate", desc: "Audio bitrate in kbps (e.g. 320)." },
  { name: "songsamplerate", desc: "Sample rate in kHz (e.g. 44)." },
  { name: "time", desc: "Elapsed or remaining time (MM:SS), toggles on click." },
  { name: "timeelapsed", desc: "Elapsed playback time (MM:SS)." },
  { name: "timeremaining", desc: "Remaining playback time (-MM:SS)." },
  { name: "pe_info", desc: "Playlist Editor footer stats (selected / total length)." },
  { name: "vid_info", desc: "Video resolution and codec info." },
  { name: "componentbucket", desc: "Active hovered item label inside a <componentbucket>." },
];

skinDocs.component_guids = [
  { name: "Playlist Editor", guid: "guid:{45F3F7C1-A6F3-4EE6-A15E-125E92FC3F8D}" },
  { name: "Media Library", guid: "guid:{6B0EDF80-C9A5-11D3-9F26-00C04F39FFC6}" },
  { name: "Video Window", guid: "guid:{F0816D7B-FFFC-4343-80F2-E8199AA15CC3}" },
  { name: "AVS Visualization", guid: "guid:{0000000A-000C-0010-FF7B-01014263450C}" },
  { name: "All Dynamic Components", guid: "@all@" },
];

const EXTRA_MODERN_ELEMENTS = [
  {
    tag: "WinampAbstractionLayer",
    title: "Modern Skin Root Document",
    maki_class: "Root",
    category: "Structure",
    doc_url: "/walkit/skinning/modern/anatomy/",
    summary: "Top-level root element of skin.xml in every Winamp Modern (.wal) skin. Declares the WAL version and contains <skininfo>, <include>, <elements>, <groupdef>, <gammaset>, and <container> tags.",
    attrs: [
      { name: "version", type: "string", desc: "WAL specification version (typically \"1.35\")." },
    ],
    example: "<WinampAbstractionLayer version=\"1.35\">\n  <skininfo>...</skininfo>\n  <include file=\"xml/elements.xml\" />\n</WinampAbstractionLayer>",
    tips: ["Use <WasabiXML> as the root tag for included sub-files (xml/*.xml)."],
  },
  {
    tag: "WasabiXML",
    title: "Included XML Fragment Root",
    maki_class: "Root",
    category: "Structure",
    doc_url: "/walkit/skinning/modern/anatomy/",
    summary: "Root wrapper element for XML files pulled in via <include file=\"...\"/>. Keeps each sub-file valid XML.",
    attrs: [],
    example: "<WasabiXML>\n  <elements>\n    <bitmap id=\"bg\" file=\"images/bg.png\" />\n  </elements>\n</WasabiXML>",
    tips: ["Include paths inside <WasabiXML> resolve relative to the file that contains the <include>."],
  },
  {
    tag: "skininfo",
    title: "Skin Metadata Block",
    maki_class: "Metadata",
    category: "Structure",
    doc_url: "/walkit/skinning/modern/anatomy/",
    summary: "Holds human-readable metadata displayed in the Winamp Skin Browser: <version>, <name>, <comment>, <author>, <email>, <homepage>, and <screenshot>.",
    attrs: [],
    example: "<skininfo>\n  <version>1.0</version>\n  <name>My Modern Skin</name>\n  <author>Your Name</author>\n  <comment>HiDPI modern skin</comment>\n</skininfo>",
    tips: ["Child tags are plain text elements inside <skininfo>."],
  },
  {
    tag: "include",
    title: "XML File Include",
    maki_class: "Directive",
    category: "Structure",
    doc_url: "/walkit/skinning/modern/anatomy/",
    summary: "Inlines another XML file into the current document during skin loading. Lets you split elements, color themes, player, EQ, and playlist into clean modules.",
    attrs: [
      { name: "file", type: "path", desc: "Relative path to the XML file to include (e.g. xml/player.xml)." },
    ],
    example: "<include file=\"xml/elements.xml\" />",
    tips: ["Paths are relative to the current XML file's directory."],
  },
  {
    tag: "elements",
    title: "Resource Definitions Block",
    maki_class: "Resource",
    category: "Resources",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Groups <bitmap>, <color>, <truetypefont>, <bitmapfont>, <cursor>, and <elementalias> resource definitions.",
    attrs: [],
    example: "<elements>\n  <bitmap id=\"panel\" file=\"images/panel.png\" gammagroup=\"Frame\" />\n  <color id=\"accent\" value=\"45,212,191\" gammagroup=\"Accent\" />\n</elements>",
    tips: ["Later definitions with the same id override earlier ones (including Winamp's built-in wasabi base)."],
  },
  {
    tag: "color",
    title: "Named RGB Color Resource",
    maki_class: "Resource",
    category: "Resources",
    doc_url: "/walkit/skinning/modern/themes-and-fonts/",
    summary: "Defines a reusable named RGB color referenced by <rect>, <text>, <vis>, or MAKI. Can be tinted dynamically by a <gammagroup>.",
    attrs: [
      { name: "id", type: "string", desc: "Unique color identifier (referenced as color=\"id\")." },
      { name: "value", type: "r,g,b", desc: "Comma-separated 0..255 RGB channels (e.g. \"45,212,191\")." },
      { name: "gammagroup", type: "string", desc: "Optional Color Theme gamma group to tint this color." },
    ],
    example: "<color id=\"accent\" value=\"45,212,191\" gammagroup=\"Display\" />",
    tips: ["In walkit-studio's Code editor, click the colored square in the gutter to pick a new color visually."],
  },
  {
    tag: "truetypefont",
    title: "TrueType Font Resource",
    maki_class: "Resource",
    category: "Resources",
    doc_url: "/walkit/skinning/modern/themes-and-fonts/",
    summary: "Registers a bundled .ttf/.otf font file under a logical font id so <text font=\"...\"> renders consistently on every OS.",
    attrs: [
      { name: "id", type: "string", desc: "Font identifier used in <text font=\"...\"/>." },
      { name: "file", type: "path", desc: "Relative path to the .ttf or .otf file inside the .wal archive." },
    ],
    example: "<truetypefont id=\"skin.mono\" file=\"fonts/JetBrainsMono.ttf\" />",
    tips: ["Always bundle custom fonts inside fonts/ so users don't fall back to system fonts."],
  },
  {
    tag: "bitmapfont",
    title: "Pixel Bitmap Font Resource",
    maki_class: "Resource",
    category: "Resources",
    doc_url: "/walkit/skinning/modern/themes-and-fonts/",
    summary: "Registers a fixed-grid pixel sprite font (like Classic text.bmp or numbers.bmp) for ultra-crisp retro readouts in <text>.",
    attrs: [
      { name: "id", type: "string", desc: "Font identifier used in <text font=\"...\"/>." },
      { name: "file", type: "path", desc: "Relative path to the sprite sheet image." },
      { name: "charwidth", type: "int", desc: "Width of each glyph cell in pixels." },
      { name: "charheight", type: "int", desc: "Height of each glyph cell in pixels." },
      { name: "hspacing", type: "int", desc: "Extra horizontal spacing between glyphs (can be negative)." },
      { name: "vspacing", type: "int", desc: "Extra vertical spacing between rows." },
      { name: "gammagroup", type: "string", desc: "Optional gamma group for color theming." },
    ],
    example: "<bitmapfont id=\"lcd.digits\" file=\"images/digits.png\" charwidth=\"9\" charheight=\"13\" hspacing=\"1\" />",
    tips: ["Row 0: A-Z \" @, Row 1: 0-9 … : ( ) - ' ! _ + \\ / [ ] ^ & % . = $ #, Row 2: Â Ö Ä ? *."],
  },
  {
    tag: "cursor",
    title: "Custom Cursor Resource",
    maki_class: "Resource",
    category: "Resources",
    doc_url: "/walkit/skinning/classic/cursors-and-extra-windows/",
    summary: "Registers a .cur or animated .ani cursor file (or bitmap cursor with hotspot) that can be referenced via cursor=\"id\" on widgets.",
    attrs: [
      { name: "id", type: "string", desc: "Cursor identifier." },
      { name: "file", type: "path", desc: "Path to a .cur or .ani file inside the archive." },
      { name: "bitmap", type: "bitmap-id", desc: "Alternative bitmap ID instead of a .cur/.ani file." },
      { name: "hotspot_x", type: "int", desc: "Hotspot X coordinate when using bitmap." },
      { name: "hotspot_y", type: "int", desc: "Hotspot Y coordinate when using bitmap." },
    ],
    example: "<cursor id=\"cursor.hand\" file=\"cursors/pointer.ani\" />",
    tips: ["Upload any .cur or .ani in Paint -> Cursors to preview its live animation and hotspot."],
  },
  {
    tag: "elementalias",
    title: "Resource Alias",
    maki_class: "Resource",
    category: "Resources",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Maps one element ID to another existing bitmap, color, or font ID without duplicating its definition.",
    attrs: [
      { name: "id", type: "string", desc: "New alias ID." },
      { name: "target", type: "string", desc: "Existing resource ID to point to." },
    ],
    example: "<elementalias id=\"wasabi.window.bg\" target=\"skin.panel.bg\" />",
    tips: ["Handy for overriding Wasabi base widget skins with your own bitmaps."],
  },
  {
    tag: "gammaset",
    title: "Color Theme Preset",
    maki_class: "Theme",
    category: "Themes",
    doc_url: "/walkit/skinning/modern/themes-and-fonts/",
    summary: "Defines a named Color Theme selectable in Winamp's Color Themes menu. Contains one or more <gammagroup> color transforms.",
    attrs: [
      { name: "id", type: "string", desc: "Display name of the Color Theme." },
    ],
    example: "<gammaset id=\"Cyber Amber\">\n  <gammagroup id=\"Frame\" value=\"900,120,-900\" />\n  <gammagroup id=\"Display\" value=\"1800,700,-1200\" />\n</gammaset>",
    tips: ["Click Edit Themes in the walkit-studio toolbar to live-tweak <gammaset> values with sliders."],
  },
  {
    tag: "gammagroup",
    title: "Color Theme Channel Shift",
    maki_class: "Theme",
    category: "Themes",
    doc_url: "/walkit/skinning/modern/themes-and-fonts/",
    summary: "Applies an RGB gamma/offset curve (-4096..4096 per channel) to every <bitmap> and <color> tagged with matching gammagroup=\"id\".",
    attrs: [
      { name: "id", type: "string", desc: "Gamma group name matching gammagroup=\"...\" on bitmaps/colors." },
      { name: "value", type: "r,g,b", desc: "Channel shifts from -4096 to 4096 (0,0,0 = unchanged)." },
      { name: "gray", type: "0|1|2", desc: "1 = desaturate to grayscale before tinting; 2 = luminance-preserving." },
      { name: "boost", type: "0|1", desc: "1 = boost contrast/saturation." },
    ],
    example: "<gammagroup id=\"Buttons\" value=\"-200,850,600\" gray=\"1\" boost=\"0\" />",
    tips: ["Neutral grayscale source PNGs respond cleanly to any Color Theme tint."],
  },
  {
    tag: "rect",
    title: "Solid or Outlined Rectangle",
    maki_class: "GuiObject",
    category: "Visuals",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Draws a crisp solid-filled or 1px-outlined rectangle without needing a PNG bitmap. Great for backgrounds, dividers, frames, and LCD wells.",
    attrs: [
      { name: "id", type: "string", desc: "Optional object ID." },
      { name: "color", type: "color-id|r,g,b", desc: "Fill or stroke color (named <color> id or R,G,B)." },
      { name: "filled", type: "0|1", desc: "1 = filled solid rectangle; 0 = 1px outline border only." },
      { name: "edges", type: "string", desc: "Optional edge mask when filled=\"0\"." },
      { name: "thickness", type: "int", desc: "Border thickness in pixels when filled=\"0\"." },
    ],
    example: "<rect id=\"well\" x=\"10\" y=\"24\" w=\"-20\" h=\"44\" relatw=\"1\" filled=\"1\" color=\"lcd.bg\" />",
    tips: ["Zero bitmap overhead and scales cleanly at any DPI."],
  },
  {
    tag: "gradient",
    title: "Multi-Stop Color Gradient",
    maki_class: "GuiObject",
    category: "Visuals",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Renders a smooth linear gradient between arbitrary RGB color stops along a configurable start/end vector.",
    attrs: [
      { name: "gradient_x1", type: "float", desc: "Start X (0.0..1.0 across widget width)." },
      { name: "gradient_y1", type: "float", desc: "Start Y (0.0..1.0 across widget height)." },
      { name: "gradient_x2", type: "float", desc: "End X (0.0..1.0)." },
      { name: "gradient_y2", type: "float", desc: "End Y (0.0..1.0)." },
      { name: "points", type: "string", desc: "Semicolon-separated stops: \"0.0=18,22,28,255;1.0=45,212,191,255\"." },
      { name: "gammagroup", type: "string", desc: "Optional Color Theme gamma group." },
    ],
    example: "<gradient id=\"hdr.grad\" x=\"0\" y=\"0\" w=\"0\" h=\"24\" relatw=\"1\" gradient_x1=\"0\" gradient_y1=\"0\" gradient_x2=\"0\" gradient_y2=\"1\" points=\"0=30,36,48,255;1=16,19,26,255\" />",
    tips: ["Each stop supports R,G,B or R,G,B,A."],
  },
  {
    tag: "status",
    title: "Playback Status Indicator",
    maki_class: "Status",
    category: "Visuals",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Automatically displays one of three bitmaps (play, pause, stop) reflecting the player's live playback state.",
    attrs: [
      { name: "playBitmap", type: "bitmap-id", desc: "Bitmap shown while playing." },
      { name: "pauseBitmap", type: "bitmap-id", desc: "Bitmap shown while paused." },
      { name: "stopBitmap", type: "bitmap-id", desc: "Bitmap shown while stopped." },
    ],
    example: "<status id=\"play.led\" x=\"12\" y=\"28\" playBitmap=\"led.play\" pauseBitmap=\"led.pause\" stopBitmap=\"led.stop\" />",
    tips: ["No MAKI script needed: updates automatically whenever playback changes."],
  },
  {
    tag: "images",
    title: "Multi-Image State Switcher",
    maki_class: "GuiObject",
    category: "Visuals",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Displays one bitmap selected from a list of state images (e.g. stereo/mono or custom integer states via source/images params).",
    attrs: [
      { name: "images", type: "string", desc: "Semicolon-separated list of bitmap IDs." },
      { name: "source", type: "string", desc: "Data source (e.g. \"channels\", \"status\")." },
    ],
    example: "<images id=\"chan.ind\" x=\"200\" y=\"28\" images=\"mono.bmp;stereo.bmp\" source=\"channels\" />",
    tips: ["Useful for channel indicators or multi-frame status badges."],
  },
  {
    tag: "progressgrid",
    title: "9-Slice Progress Bar",
    maki_class: "GuiObject",
    category: "Visuals",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "A 9-slice <grid> that clips and reveals itself proportionally to playback progress or a scripted progress value.",
    attrs: [
      { name: "orientation", type: "left|right|top|bottom", desc: "Direction the progress bar fills." },
      { name: "left", type: "bitmap-id", desc: "Left cap bitmap." },
      { name: "middle", type: "bitmap-id", desc: "Tiled/stretched middle fill bitmap." },
      { name: "right", type: "bitmap-id", desc: "Right cap bitmap." },
    ],
    example: "<progressgrid id=\"seek.fill\" x=\"12\" y=\"68\" w=\"200\" h=\"8\" orientation=\"right\" left=\"bar.l\" middle=\"bar.m\" right=\"bar.r\" />",
    tips: ["Layer underneath a transparent <slider action=\"SEEK\"/> for a glowing progress fill."],
  },
  {
    tag: "nstatesbutton",
    title: "Multi-State Cycle Button",
    maki_class: "NStatesButton",
    category: "Controls",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Button that cycles through N discrete states on each click (for example Repeat Off / Repeat Playlist / Repeat Track).",
    attrs: [
      { name: "nstates", type: "int", desc: "Number of states (e.g. 3)." },
      { name: "image", type: "bitmap-id", desc: "Base bitmap ID (or prefix when auto-resolving states)." },
      { name: "cfgattrib", type: "guid;name", desc: "Optional Wasabi config attribute bound to this state." },
      { name: "cfgvals", type: "string", desc: "Semicolon-separated config values for each state (e.g. \"0;1;-1\")." },
    ],
    example: "<nstatesbutton id=\"btn.repeat\" x=\"180\" y=\"88\" nstates=\"3\" image=\"repeat.0\" cfgvals=\"0;1;-1\" />",
    tips: ["Listen to onToggle(int onoff) or read getCurCfgVal() in MAKI."],
  },
  {
    tag: "songticker",
    title: "Scrolling Song Ticker",
    maki_class: "Text",
    category: "Visuals",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Specialized <text> widget preconfigured to show the current song name and smoothly marquee-scroll when text overflows its width.",
    attrs: [
      { name: "font", type: "font-id", desc: "Font ID or system font name." },
      { name: "fontsize", type: "int", desc: "Font height in pixels." },
      { name: "color", type: "color-id|r,g,b", desc: "Text color." },
      { name: "ticker", type: "0|1|bounce|scroll", desc: "Scrolling mode (default scroll)." },
    ],
    example: "<songticker id=\"ticker\" x=\"16\" y=\"26\" w=\"190\" h=\"16\" font=\"Arial\" fontsize=\"12\" color=\"ink\" />",
    tips: ["Inherits all Text MAKI methods like setAlternateText() for temporary hover readouts."],
  },
  {
    tag: "menu",
    title: "Menu Bar Button",
    maki_class: "Menu",
    category: "Controls",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Interactive menu trigger button (File, Play, Options, View, Help) that opens Winamp's built-in menus.",
    attrs: [
      { name: "menu", type: "string", desc: "Menu identifier (e.g. \"WA5:File\", \"WA5:Play\", \"WA5:Options\", \"WA5:View\", \"WA5:Help\")." },
      { name: "normal", type: "bitmap-id", desc: "Normal button bitmap." },
      { name: "hover", type: "bitmap-id", desc: "Hovered bitmap." },
      { name: "down", type: "bitmap-id", desc: "Pressed/open bitmap." },
    ],
    example: "<menu id=\"menu.file\" x=\"8\" y=\"4\" menu=\"WA5:File\" normal=\"m.file.n\" hover=\"m.file.h\" down=\"m.file.d\" />",
    tips: ["Used in Winamp Modern and Bento top menu bars."],
  },
  {
    tag: "frame",
    title: "Resizable Split Frame",
    maki_class: "GuiObject",
    category: "Layout",
    doc_url: "/walkit/skinning/modern/layout-and-positioning/",
    summary: "Splits a region into two resizable child panes (left/right or top/bottom) separated by a draggable divider bar.",
    attrs: [
      { name: "orientation", type: "v|h", desc: "v = side-by-side left/right panes; h = stacked top/bottom panes." },
      { name: "left", type: "group-id", desc: "Group ID for the left/top pane." },
      { name: "right", type: "group-id", desc: "Group ID for the right/bottom pane." },
      { name: "from", type: "l|r|t|b", desc: "Which edge the initial split width is measured from." },
      { name: "width", type: "int", desc: "Initial pane size in pixels." },
      { name: "minwidth", type: "int", desc: "Minimum pane size." },
      { name: "maxwidth", type: "int", desc: "Maximum pane size." },
      { name: "vbitmap", type: "bitmap-id", desc: "Divider bar bitmap." },
    ],
    example: "<frame id=\"main.split\" x=\"0\" y=\"24\" w=\"0\" h=\"-24\" relatw=\"1\" relath=\"1\" orientation=\"v\" left=\"pane.nav\" right=\"pane.content\" width=\"180\" />",
    tips: ["Bento uses <wasabi:frame> / <frame> for its resizable Media Library & Playlist panes."],
  },
  {
    tag: "componentbucket",
    title: "Component Launcher Strip (Thinger)",
    maki_class: "ComponentBucket",
    category: "Components",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Scrollable strip of component toggle buttons (Playlist, Equalizer, Video, AVS, Media Library) used in Winamp 3 / Modern Thinger drawers.",
    attrs: [
      { name: "vertical", type: "0|1", desc: "0 = horizontal icon strip; 1 = vertical." },
      { name: "leftmargin", type: "int", desc: "Inner left margin in pixels." },
      { name: "rightmargin", type: "int", desc: "Inner right margin in pixels." },
      { name: "spacing", type: "int", desc: "Gap between launcher icons." },
    ],
    example: "<componentbucket id=\"thinger\" x=\"12\" y=\"6\" w=\"140\" h=\"24\" spacing=\"4\" />",
    tips: ["Pair with buttons using action=\"CB_PREV\" and action=\"CB_NEXT\" to scroll."],
  },
  {
    tag: "groupxfade",
    title: "Cross-Fading Group Switcher",
    maki_class: "GroupXFade",
    category: "Layout",
    doc_url: "/walkit/skinning/modern/layout-and-positioning/",
    summary: "Holds multiple child groups and cross-fades smoothly between them when switched from MAKI.",
    attrs: [
      { name: "speed", type: "float", desc: "Cross-fade duration in seconds." },
    ],
    example: "<groupxfade id=\"panel.xfade\" x=\"10\" y=\"40\" w=\"240\" h=\"90\" speed=\"0.25\">\n  <group id=\"tab.vis\" />\n  <group id=\"tab.eq\" />\n</groupxfade>",
    tips: ["Call showGroup(id) in MAKI to fade between child views."],
  },
  {
    tag: "component",
    title: "Embedded Winamp Component",
    maki_class: "WindowHolder",
    category: "Components",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Embeds a built-in Winamp component window directly into a layout via its GUID (alias/predecessor of <windowholder>).",
    attrs: [
      { name: "param", type: "guid:{...}", desc: "Component GUID to embed (e.g. Playlist {45F3F7C1-A6F3-4EE6-A15E-125E92FC3F8D})." },
      { name: "autoopen", type: "0|1", desc: "Open the container when the component activates." },
    ],
    example: "<component id=\"pl.comp\" param=\"guid:{45F3F7C1-A6F3-4EE6-A15E-125E92FC3F8D}\" x=\"8\" y=\"22\" w=\"-16\" h=\"-30\" relatw=\"1\" relath=\"1\" />",
    tips: ["Prefer <windowholder hold=\"guid:{...}\"/> for new skins."],
  },
  {
    tag: "colorthemes:list",
    title: "Built-In Color Themes List",
    maki_class: "GuiList",
    category: "Themes",
    doc_url: "/walkit/skinning/modern/themes-and-fonts/",
    summary: "Renders an interactive scrollable list of all <gammaset> color themes defined by the skin, allowing one-click theme switching.",
    attrs: [
      { name: "nocolheader", type: "0|1", desc: "1 = hide column header bar." },
      { name: "nohscroll", type: "0|1", desc: "1 = hide horizontal scrollbar." },
    ],
    example: "<colorthemes:list id=\"themes.list\" x=\"8\" y=\"24\" w=\"180\" h=\"140\" nocolheader=\"1\" />",
    tips: ["Automatically populates from every <gammaset> in your skin."],
  },
  {
    tag: "layoutstatus",
    title: "Status Bar Readout",
    maki_class: "LayoutStatus",
    category: "Visuals",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Displays temporary status messages triggered by buttons, sliders, and MAKI callme() / setStatus() calls.",
    attrs: [
      { name: "includeonly", type: "string", desc: "Semicolon-separated widget IDs allowed to write status here." },
      { name: "exclude", type: "string", desc: "Widget IDs excluded from writing status here." },
      { name: "bg", type: "0|1", desc: "Draw background fill behind the status text." },
    ],
    example: "<layoutstatus id=\"status.bar\" x=\"10\" y=\"-20\" w=\"-20\" h=\"16\" relaty=\"1\" relatw=\"1\" />",
    tips: ["Commonly placed in standard frame footers."],
  },
  {
    tag: "sendparams",
    title: "Bulk Parameter Injector",
    maki_class: "Directive",
    category: "Layout",
    doc_url: "/walkit/skinning/modern/layout-and-positioning/",
    summary: "Applies one or more XML attributes to one or more sibling widgets already instantiated in the current group (great for overriding reused <groupdef> internals).",
    attrs: [
      { name: "target", type: "string", desc: "Semicolon-separated list of target widget IDs." },
    ],
    example: "<sendparams target=\"btn.play;btn.pause\" gammagroup=\"Accent\" alpha=\"230\" />",
    tips: ["Only reaches objects defined BEFORE <sendparams> in the same group."],
  },
  {
    tag: "hideobject",
    title: "Hide Instantiated Widget",
    maki_class: "Directive",
    category: "Layout",
    doc_url: "/walkit/skinning/modern/layout-and-positioning/",
    summary: "Hides one or more previously declared widgets by ID inside a group, useful when customizing an inherited <groupdef>.",
    attrs: [
      { name: "target", type: "string", desc: "Semicolon-separated widget IDs to hide." },
    ],
    example: "<hideobject target=\"legacy.badge\" />",
    tips: ["Must appear after the target object inside the enclosing group."],
  },
  {
    tag: "showobject",
    title: "Show Instantiated Widget",
    maki_class: "Directive",
    category: "Layout",
    doc_url: "/walkit/skinning/modern/layout-and-positioning/",
    summary: "Shows one or more previously hidden widgets by ID inside a group.",
    attrs: [
      { name: "target", type: "string", desc: "Semicolon-separated widget IDs to show." },
    ],
    example: "<showobject target=\"custom.badge\" />",
    tips: ["Pair with <hideobject> when customizing inherited <groupdef> templates."],
  },
  {
    tag: "cfggroup",
    title: "Config-Bound Group",
    maki_class: "CfgGroup",
    category: "Layout",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "A <group> bound to a Wasabi configuration attribute (cfgattrib) so child controls read/write persistent Winamp settings automatically.",
    attrs: [
      { name: "id", type: "string", desc: "Group or groupdef ID." },
      { name: "cfgattrib", type: "guid;name", desc: "Wasabi config attribute GUID and key." },
    ],
    example: "<cfggroup id=\"cfg.repeat\" cfgattrib=\"{45F3F7C1-A6F3-4EE6-A15E-125E92FC3F8D};Repeat\" />",
    tips: ["Exposes cfgGetInt(), cfgSetInt(), and onCfgChanged() in MAKI."],
  },
  {
    tag: "scripts",
    title: "Scripts Container Block",
    maki_class: "Scripting",
    category: "Scripting",
    doc_url: "/walkit/skinning/modern/maki-scripting/",
    summary: "Optional grouping wrapper around multiple <script> elements inside a <layout> or <groupdef>.",
    attrs: [],
    example: "<scripts>\n  <script id=\"main.script\" file=\"scripts/main.maki\" />\n</scripts>",
    tips: ["You can also place <script> directly inside <group> or <layout> without wrapping it."],
  },
  {
    tag: "accelerators",
    title: "Keyboard Shortcuts Block",
    maki_class: "Input",
    category: "Input",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Maps keyboard shortcuts (<accelerator bind=\"...\" action=\"...\"/>) for a section or window.",
    attrs: [
      { name: "section", type: "string", desc: "Scope section (e.g. \"general\", \"main\")." },
    ],
    example: "<accelerators section=\"general\">\n  <accelerator bind=\"x\" action=\"PLAY\" />\n  <accelerator bind=\"c\" action=\"PAUSE\" />\n</accelerators>",
    tips: ["Classic Winamp transport keys: Z (Prev), X (Play), C (Pause), V (Stop), B (Next)."],
  },
  {
    tag: "snappoint",
    title: "Window Docking Snap Point",
    maki_class: "Layout",
    category: "Layout",
    doc_url: "/walkit/skinning/modern/layout-and-positioning/",
    summary: "Defines custom magnetic snap coordinates on a <layout> so two skin windows snap together at custom offsets.",
    attrs: [
      { name: "id", type: "string", desc: "Snap point ID (matches another layout's snappoint)." },
      { name: "x", type: "int", desc: "Snap X coordinate." },
      { name: "y", type: "int", desc: "Snap Y coordinate." },
      { name: "relatx", type: "0|1", desc: "Relative to right edge." },
      { name: "relaty", type: "0|1", desc: "Relative to bottom edge." },
    ],
    example: "<snappoint id=\"dock.bottom\" x=\"0\" y=\"0\" relaty=\"1\" />",
    tips: ["Windows with matching snappoint IDs lock together smoothly when dragged near each other."],
  },
  {
    tag: "mouseredir",
    title: "Mouse Event Redirector",
    maki_class: "MouseRedir",
    category: "Input",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Invisible hit-test region that forwards all pointer events (clicks, drags, hovers) to another widget by target ID.",
    attrs: [
      { name: "target", type: "string", desc: "ID of the widget that receives redirected mouse events." },
    ],
    example: "<mouseredir id=\"seek.hitbox\" x=\"10\" y=\"60\" w=\"200\" h=\"20\" target=\"seek.slider\" />",
    tips: ["Great for giving a thin 4px slider a comfortable 16px click target."],
  },
  {
    tag: "checkbox",
    title: "Checkbox Control",
    maki_class: "CheckBox",
    category: "Controls",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Standard Wasabi checkbox control with text label and checked state.",
    attrs: [
      { name: "text", type: "string", desc: "Label shown beside the checkbox." },
      { name: "cfgattrib", type: "guid;name", desc: "Optional bound config attribute." },
    ],
    example: "<checkbox id=\"opt.aot\" x=\"10\" y=\"10\" w=\"140\" h=\"16\" text=\"Always on top\" />",
    tips: ["Listen to onToggle(int newstate) in MAKI."],
  },
  {
    tag: "dropdownlist",
    title: "Dropdown Selector",
    maki_class: "DropDownList",
    category: "Controls",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Combo-box dropdown menu populated and read from MAKI (addItem, selectItem, onSelect).",
    attrs: [
      { name: "listheight", type: "int", desc: "Popup dropdown list height in pixels." },
    ],
    example: "<dropdownlist id=\"preset.picker\" x=\"10\" y=\"10\" w=\"140\" h=\"20\" listheight=\"120\" />",
    tips: ["Call addItem(\"Name\") in System.onScriptLoaded()."],
  },
  {
    tag: "edit",
    title: "Single-Line Text Input",
    maki_class: "Edit",
    category: "Controls",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Editable text input field with getText(), setText(), onEnter(), and onEditUpdate() in MAKI.",
    attrs: [
      { name: "text", type: "string", desc: "Initial text value." },
      { name: "autoenter", type: "0|1", desc: "Fire onEnter automatically when focus leaves." },
    ],
    example: "<edit id=\"search.box\" x=\"10\" y=\"10\" w=\"160\" h=\"20\" />",
    tips: ["Use onEnter() in MAKI to run a search or command."],
  },
  {
    tag: "tabsheet",
    title: "Tabbed View Container",
    maki_class: "TabSheet",
    category: "Layout",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Organizes multiple child <group> panels into clickable tabs.",
    attrs: [
      { name: "contentmarginbottom", type: "int", desc: "Bottom margin inside tab body." },
    ],
    example: "<tabsheet id=\"drawer.tabs\" x=\"8\" y=\"24\" w=\"240\" h=\"120\">\n  <group id=\"tab.1\" name=\"EQ\" />\n  <group id=\"tab.2\" name=\"Vis\" />\n</tabsheet>",
    tips: ["Each child group's name=\"...\" becomes its tab label."],
  },
  {
    tag: "browser",
    title: "Embedded Web Browser",
    maki_class: "Browser",
    category: "Components",
    doc_url: "/walkit/skinning/modern/xml-reference/",
    summary: "Embeds a web browser view controlled via navigateUrl(), back(), forward(), and onDocumentComplete() in MAKI.",
    attrs: [
      { name: "url", type: "string", desc: "Initial URL to load." },
      { name: "scrollbars", type: "auto|always|never", desc: "Scrollbar visibility." },
    ],
    example: "<browser id=\"mini.browser\" x=\"8\" y=\"24\" w=\"-16\" h=\"-32\" relatw=\"1\" relath=\"1\" />",
    tips: ["Used by Bento's built-in Mini Browser tab."],
  },
];

// Merge without duplicating existing tags
const existingTags = new Set(skinDocs.modern_elements.map((e) => e.tag.toLowerCase()));
for (const el of EXTRA_MODERN_ELEMENTS) {
  if (!existingTags.has(el.tag.toLowerCase())) {
    skinDocs.modern_elements.push(el);
    existingTags.add(el.tag.toLowerCase());
  }
}

fs.writeFileSync(skinDocsPath, JSON.stringify(skinDocs, null, 2) + "\n");
console.log(
  `Updated spec/skin-docs.json: ${skinDocs.classic_sheets.length} classic sheets, ${skinDocs.classic_cursors.length} cursors, ${skinDocs.modern_elements.length} modern XML elements, ${skinDocs.global_gui_attrs.length} global attrs, ${skinDocs.actions.length} actions`,
);
