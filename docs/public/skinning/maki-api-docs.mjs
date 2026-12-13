// SPDX-License-Identifier: GPL-3.0-or-later

// Curated descriptions, parameter signatures, and examples for MAKI's classes and members.
// Combined at runtime with maki-api-raw.json (all 54 classes / 867 members from stdapi_table.rs).

import { EXTRA_CLASS_DOCS, EXTRA_MEMBER_DOCS } from "./maki-api-docs-ext.mjs";

export const CLASS_DOCS = {
  ...EXTRA_CLASS_DOCS,
  Object: {
    summary: "Root base class of every MAKI object. Provides class inspection and generic notification.",
    example: `String cls = myObj.getClassName(); // e.g. "Button"
String id  = myObj.getId();        // XML id attribute`,
  },
  System: {
    summary: "Global singleton representing the Winamp runtime, playback state, equalizer, timers, string/math helpers, and persistent storage. All System methods can also be called bare (e.g. getScriptGroup()).",
    example: `System.onScriptLoaded() {
  Group g = getScriptGroup();
  int vol = getVolume(); // 0..255
}`,
  },
  GuiObject: {
    summary: "Base class of every visual widget (<layer>, <button>, <text>, <slider>, <group>, <layout>, etc.). Handles visibility, alpha, geometry, target tweening, z-order, XML params, and pointer/keyboard events.",
    example: `myPanel.setTargetY(40);
myPanel.setTargetA(255);
myPanel.setTargetSpeed(0.35);
myPanel.gotoTarget();`,
  },
  Group: {
    summary: "Container of child GuiObjects, instantiated from <group> or <groupdef>. Use findObject() to grab child widgets by their XML id.",
    example: `Group eq = getScriptGroup();
Button flat = eq.findObject("eq.flat");`,
  },
  Layout: {
    summary: "One visual view of a Container (for example 'normal' or 'shade'). Inherits Group and adds window scaling, docking, desktop alpha, and resize/move hooks.",
    example: `Layout l = getScriptGroup().getParentLayout();
l.setScale(2.0); // Double size`,
  },
  Container: {
    summary: "A top-level skin window (such as 'main', 'eq', or 'pl'). Manages switching between its child Layouts and showing/hiding the window.",
    example: `Container main = System.getContainer("main");
main.switchToLayout("shade");`,
  },
  Button: {
    summary: "Clickable button widget (<button>). Fires onLeftClick() / onRightClick() and tracks activated state.",
    example: `myBtn.onLeftClick() {
  System.play();
}`,
  },
  ToggleButton: {
    summary: "Two-state toggle button (<togglebutton>). Inherits Button and adds onToggle(int onoff).",
    example: `shuffleBtn.onToggle(int onoff) {
  debugString("Shuffle: " + integerToString(onoff), 0);
}`,
  },
  Slider: {
    summary: "Draggable range control (<slider>) for seek, volume, pan, or equalizer bands. Values are 0..255 for standard sliders.",
    example: `volSlider.onSetPosition(int newpos) {
  statusText.setText("Vol: " + integerToString((newpos * 100) / 255) + "%");
}`,
  },
  Text: {
    summary: "Text readout (<text>) supporting static labels, live player displays (songname, time, songinfo), tickers, and dynamic setText() overrides.",
    example: `titleTxt.setAlternateText("Volume: 80%");`,
  },
  Layer: {
    summary: "Static image or region-shaping layer (<layer>). Supports hit-test regions via setRegionFromMap() and per-pixel FX callbacks.",
    example: `bgLayer.setRegionFromMap(alphaMap, 128, 1);`,
  },
  AnimatedLayer: {
    summary: "Frame-strip animation (<animatedlayer>). Control playback with play(), pause(), stop(), gotoFrame(), and setSpeed().",
    example: `pulse.setSpeed(120);
pulse.setAutoReplay(true);
pulse.play();`,
  },
  AlbumArtLayer: {
    summary: "Displays cover art for the currently playing track (<albumart>). Fires onAlbumArtLoaded(boolean success).",
    example: `art.onAlbumArtLoaded(boolean ok) {
  if (!ok) art.hide(); else art.show();
}`,
  },
  Vis: {
    summary: "Spectrum analyzer and oscilloscope (<vis>). Switch modes between 0 (off), 1 (spectrum), and 2 (oscilloscope).",
    example: `visObj.setMode(2); // Oscilloscope`,
  },
  Timer: {
    summary: "Periodic callback timer. Create with 'new Timer', configure interval in milliseconds via setDelay(), and call start().",
    example: `Global Timer t;
t = new Timer;
t.setDelay(1000);
t.start();
t.onTimer() { /* runs every 1s */ }`,
  },
  PopupMenu: {
    summary: "Native-style context menu. Build items with addCommand(), addSeparator(), and addSubMenu(), then show with popAtMouse().",
    example: `PopupMenu m = new PopupMenu;
m.addCommand("Option A", 1, false, false);
m.addSeparator();
m.addCommand("Option B", 2, true, false);
int choice = m.popAtMouse();`,
  },
  PlEdit: {
    summary: "Controls the Winamp Playlist Editor: track count, current index, titles, lengths, enqueueing, and playback by track index.",
    example: `int n = PlEdit.getNumTracks();
String t = PlEdit.getTitle(0);`,
  },
  Config: {
    summary: "Access Winamp and skin configuration items by name or GUID.",
  },
  ConfigAttribute: {
    summary: "A single persisted configuration key-value pair bound to UI controls via cfgattrib.",
    example: `attr.onDataChanged() {
  String v = attr.getData();
}`,
  },
  WinampConfig: {
    summary: "Read and write Winamp core settings groups (playback, equalizer, playlist, etc.).",
  },
  List: {
    summary: "Dynamic array of values or objects (addItem, removeItem, enumItem, findItem).",
  },
  Map: {
    summary: "Loads a grayscale or ARGB image map to sample pixel values or hit-test custom regions.",
  },
  Region: {
    summary: "2D clipping/hit-test shape built from bitmaps or maps, combinable with add(), sub(), and offset().",
  },
  DropDownList: {
    summary: "Dropdown selector widget (<dropdownlist>) with addItem(), selectItem(), and onSelect().",
  },
  Edit: {
    summary: "Single-line text input box (<edit>) with getText(), setText(), onEnter(), and onEditUpdate().",
  },
};

// Detailed signatures & notes for the most commonly used members (keyed by lowercase name)
export const MEMBER_DOCS = {
  ...EXTRA_MEMBER_DOCS,
  // Object
  getclassname: { sig: "getClassName()", desc: "Returns the runtime class name (for example \"Button\" or \"Layout\")." },
  getid: { sig: "getId()", desc: "Returns the XML id attribute of this object." },
  onnotify: { sig: "onNotify(String command, String param, int a, int b)", desc: "Generic notification callback." },

  // System
  onscriptloaded: { sig: "onScriptLoaded()", desc: "Entry point fired once when the script's parent group or layout finishes loading." },
  onscriptunloading: { sig: "onScriptUnloading()", desc: "Fired just before the skin or layout unloads. Clean up timers here." },
  onplay: { sig: "onPlay()", desc: "Fired when playback starts." },
  onpause: { sig: "onPause()", desc: "Fired when playback pauses." },
  onresume: { sig: "onResume()", desc: "Fired when playback resumes from pause." },
  onstop: { sig: "onStop()", desc: "Fired when playback stops." },
  ontitlechange: { sig: "onTitleChange(String newtitle)", desc: "Fired when the current track's display title changes." },
  onvolumechanged: { sig: "onVolumeChanged(int newvol)", desc: "Fired when master volume changes (0..255)." },
  onseek: { sig: "onSeek(int newpos)", desc: "Fired when playback position jumps (milliseconds)." },
  oneqbandchanged: { sig: "onEqBandChanged(int band, int newvalue)", desc: "Fired when an EQ band (0..9) changes (-127..127)." },
  oneqpreampchanged: { sig: "onEqPreampChanged(int newvalue)", desc: "Fired when the EQ preamp changes (-127..127)." },
  oneqchanged: { sig: "onEqChanged(int newstatus)", desc: "Fired when the equalizer is toggled on (1) or off (0)." },
  onkeydown: { sig: "onKeyDown(String key)", desc: "Fired on key press when the skin has focus." },
  getscriptgroup: { sig: "getScriptGroup()", desc: "Returns the Group or Layout that owns this <script> tag." },
  getcontainer: { sig: "getContainer(String id)", desc: "Looks up a top-level <container> by its XML id." },
  getparam: { sig: "getParam()", desc: "Returns the param=\"...\" string from the <script> tag." },
  play: { sig: "play()", desc: "Starts or restarts playback." },
  pause: { sig: "pause()", desc: "Toggles pause." },
  stop: { sig: "stop()", desc: "Stops playback." },
  next: { sig: "next()", desc: "Advances to the next playlist track." },
  previous: { sig: "previous()", desc: "Jumps to the previous playlist track." },
  eject: { sig: "eject()", desc: "Triggers the host's open-file / eject action." },
  seekto: { sig: "seekTo(int ms)", desc: "Seeks to ms milliseconds in the current track." },
  getposition: { sig: "getPosition()", desc: "Returns current playback position in milliseconds." },
  getstatus: { sig: "getStatus()", desc: "Returns playback state: 1 = playing, -1 = paused, 0 = stopped." },
  getvolume: { sig: "getVolume()", desc: "Returns master volume (0..255)." },
  setvolume: { sig: "setVolume(int vol)", desc: "Sets master volume (0..255)." },
  geteqband: { sig: "getEqBand(int band)", desc: "Gets EQ band (0..9) level (-127..127)." },
  seteqband: { sig: "setEqBand(int band, int value)", desc: "Sets EQ band (0..9) level (-127..127, where 0 is flat)." },
  geteqpreamp: { sig: "getEqPreamp()", desc: "Gets EQ preamp (-127..127)." },
  seteqpreamp: { sig: "setEqPreamp(int value)", desc: "Sets EQ preamp (-127..127)." },
  geteq: { sig: "getEq()", desc: "Returns 1 if EQ is enabled, 0 if disabled." },
  seteq: { sig: "setEq(int onoff)", desc: "Enables (1) or disables (0) the equalizer." },
  getplayitemstring: { sig: "getPlayItemString()", desc: "Returns the current track filename or URL." },
  getplayitemlength: { sig: "getPlayItemLength()", desc: "Returns current track duration in milliseconds." },
  getplayitemdisplaytitle: { sig: "getPlayItemDisplayTitle()", desc: "Returns the formatted display title of the current track." },
  getplayitemmetadatastring: { sig: "getPlayItemMetaDataString(String key)", desc: "Reads a metadata tag (\"artist\", \"title\", \"album\", etc.)." },
  getsonginfotext: { sig: "getSongInfoText()", desc: "Returns bitrate/sample-rate/channel info string." },
  getleftvumeter: { sig: "getLeftVuMeter()", desc: "Returns left channel VU level (0..255)." },
  getrightvumeter: { sig: "getRightVuMeter()", desc: "Returns right channel VU level (0..255)." },
  getvisband: { sig: "getVisBand(int channel, int band)", desc: "Returns spectrum analyzer value (0..255) for channel and band (0..74)." },
  integertostring: { sig: "integerToString(int value)", desc: "Converts an integer to a String." },
  stringtointeger: { sig: "stringToInteger(String s)", desc: "Parses a String as an int." },
  floattostring: { sig: "floatToString(float value, int decimals)", desc: "Formats a float with fixed decimal places." },
  stringtofloat: { sig: "stringToFloat(String s)", desc: "Parses a String as a float." },
  integertotime: { sig: "integerToTime(int ms)", desc: "Formats milliseconds as \"M:SS\"." },
  integertolongtime: { sig: "integerToLongTime(int ms)", desc: "Formats milliseconds as \"H:MM:SS\"." },
  strmid: { sig: "strMid(String s, int start, int len)", desc: "Extracts a substring starting at start." },
  strleft: { sig: "strLeft(String s, int n)", desc: "Returns the first n characters of s." },
  strright: { sig: "strRight(String s, int n)", desc: "Returns the last n characters of s." },
  strsearch: { sig: "strSearch(String haystack, String needle)", desc: "Returns 0-based index of needle in haystack, or -1." },
  strlen: { sig: "strLen(String s)", desc: "Returns the length of s." },
  strupper: { sig: "strUpper(String s)", desc: "Converts s to uppercase." },
  strlower: { sig: "strLower(String s)", desc: "Converts s to lowercase." },
  setprivateint: { sig: "setPrivateInt(String section, String key, int val)", desc: "Saves a persistent integer setting for this skin." },
  getprivateint: { sig: "getPrivateInt(String section, String key, int def)", desc: "Reads a saved integer setting, returning def if unset." },
  setprivatestring: { sig: "setPrivateString(String section, String key, String val)", desc: "Saves a persistent string setting." },
  getprivatestring: { sig: "getPrivateString(String section, String key, String def)", desc: "Reads a saved string setting." },
  debugstring: { sig: "debugString(String message, int severity)", desc: "Writes a diagnostic message to the host/Walkit console." },
  messagebox: { sig: "messageBox(String msg, String title, int flags, String notUsed)", desc: "Shows a modal message dialog." },
  random: { sig: "random(int max)", desc: "Returns a random integer in 0..max-1." },
  triggeraction: { sig: "triggerAction(GuiObject target, String action, String param)", desc: "Dispatches a built-in XML action programmatically." },

  // GuiObject
  show: { sig: "show()", desc: "Makes the widget visible (sets visible=\"1\")." },
  hide: { sig: "hide()", desc: "Hides the widget (sets visible=\"0\")." },
  isvisible: { sig: "isVisible()", desc: "Returns 1 if visible, 0 if hidden." },
  setalpha: { sig: "setAlpha(int alpha)", desc: "Sets opacity (0 = transparent, 255 = opaque)." },
  getalpha: { sig: "getAlpha()", desc: "Returns current opacity (0..255)." },
  resize: { sig: "resize(int x, int y, int w, int h)", desc: "Moves and resizes the widget immediately in parent coordinates." },
  getleft: { sig: "getLeft()", desc: "Returns resolved left X coordinate in pixels." },
  gettop: { sig: "getTop()", desc: "Returns resolved top Y coordinate in pixels." },
  getwidth: { sig: "getWidth()", desc: "Returns resolved width in pixels." },
  getheight: { sig: "getHeight()", desc: "Returns resolved height in pixels." },
  settargetx: { sig: "setTargetX(int x)", desc: "Sets target X for the next gotoTarget() tween." },
  settargety: { sig: "setTargetY(int y)", desc: "Sets target Y for the next gotoTarget() tween." },
  settargetw: { sig: "setTargetW(int w)", desc: "Sets target width for the next gotoTarget() tween." },
  settargeth: { sig: "setTargetH(int h)", desc: "Sets target height for the next gotoTarget() tween." },
  settargeta: { sig: "setTargetA(int alpha)", desc: "Sets target alpha (0..255) for the next gotoTarget() tween." },
  settargetspeed: { sig: "setTargetSpeed(float seconds)", desc: "Sets tween duration in seconds (e.g. 0.3)." },
  gototarget: { sig: "gotoTarget()", desc: "Starts animating toward all configured target values." },
  canceltarget: { sig: "cancelTarget()", desc: "Stops an in-progress target animation." },
  ontargetreached: { sig: "onTargetReached()", desc: "Fired when a gotoTarget() animation finishes." },
  setxmlparam: { sig: "setXmlParam(String param, String value)", desc: "Updates any XML attribute on the widget at runtime." },
  getxmlparam: { sig: "getXmlParam(String param)", desc: "Reads an XML attribute's current value." },
  bringtofront: { sig: "bringToFront()", desc: "Moves widget above all siblings." },
  bringtoback: { sig: "bringToBack()", desc: "Moves widget behind all siblings." },
  findobject: { sig: "findObject(String id)", desc: "Finds a descendant widget by its XML id (case-insensitive)." },
  getparent: { sig: "getParent()", desc: "Returns the parent Group." },
  getparentlayout: { sig: "getParentLayout()", desc: "Returns the enclosing Layout." },
  onleftbuttondown: { sig: "onLeftButtonDown(int x, int y)", desc: "Fired when the left mouse button is pressed over the widget." },
  onleftbuttonup: { sig: "onLeftButtonUp(int x, int y)", desc: "Fired when the left mouse button is released." },
  onrightbuttondown: { sig: "onRightButtonDown(int x, int y)", desc: "Fired on right mouse press." },
  onrightbuttonup: { sig: "onRightButtonUp(int x, int y)", desc: "Fired on right mouse release." },
  onleftbuttondblclk: { sig: "onLeftButtonDblClk(int x, int y)", desc: "Fired on left double-click." },
  onenterarea: { sig: "onEnterArea()", desc: "Fired when the pointer enters the widget bounds." },
  onleavearea: { sig: "onLeaveArea()", desc: "Fired when the pointer leaves the widget bounds." },
  onmousemove: { sig: "onMouseMove(int x, int y)", desc: "Fired while the pointer moves over the widget." },
  sendaction: { sig: "sendAction(String action, String param, int x, int y, int p1, int p2)", desc: "Sends a custom action to this widget." },

  // Layout / Container
  switchtolayout: { sig: "switchToLayout(String layoutId)", desc: "Switches the Container to another <layout> (for example \"shade\")." },
  getcurlayout: { sig: "getCurLayout()", desc: "Returns the currently active Layout in this Container." },
  getscale: { sig: "getScale()", desc: "Returns current layout scale factor (1.0 = 100%)." },
  setscale: { sig: "setScale(double scale)", desc: "Sets layout scale factor (e.g. 2.0 for double size)." },
  center: { sig: "center()", desc: "Centers the layout on screen." },

  // Button / ToggleButton
  onleftclick: { sig: "onLeftClick()", desc: "Fired when the button is clicked and released with the left button." },
  onrightclick: { sig: "onRightClick()", desc: "Fired on right-click." },
  ontoggle: { sig: "onToggle(int onoff)", desc: "Fired when a ToggleButton changes state (1 = on, 0 = off)." },
  setactivated: { sig: "setActivated(int onoff)", desc: "Sets the button's active visual state (1 or 0)." },
  getactivated: { sig: "getActivated()", desc: "Returns true if the button is currently activated." },

  // Slider
  onsetposition: { sig: "onSetPosition(int newpos)", desc: "Fired continuously while dragging the slider." },
  onpostedposition: { sig: "onPostedPosition(int newpos)", desc: "Fired after a position change settles." },
  onsetfinalposition: { sig: "onSetFinalPosition(int pos)", desc: "Fired when the user releases the slider thumb." },
  setposition: { sig: "setPosition(int pos)", desc: "Moves the slider thumb programmatically." },
  getposition: { sig: "getPosition()", desc: "Returns current slider position." },

  // Text
  settext: { sig: "setText(String text)", desc: "Overrides the displayed text." },
  gettext: { sig: "getText()", desc: "Returns the current displayed text." },
  setalternatetext: { sig: "setAlternateText(String text)", desc: "Temporarily shows alternate text (pass \"\" to restore normal display)." },
  gettextwidth: { sig: "getTextWidth()", desc: "Returns the rendered width of the current text in pixels." },

  // Timer
  setdelay: { sig: "setDelay(int ms)", desc: "Sets the timer interval in milliseconds." },
  start: { sig: "start()", desc: "Starts the timer." },
  stop: { sig: "stop()", desc: "Stops the timer (or stops an AnimatedLayer)." },
  ontimer: { sig: "onTimer()", desc: "Fired each time the timer interval elapses." },

  // PopupMenu
  addcommand: { sig: "addCommand(String label, int id, boolean checked, boolean disabled)", desc: "Adds a clickable menu item." },
  addseparator: { sig: "addSeparator()", desc: "Adds a horizontal divider line." },
  addsubmenu: { sig: "addSubMenu(PopupMenu sub, String label)", desc: "Nests another PopupMenu as a submenu." },
  popatmouse: { sig: "popAtMouse()", desc: "Shows the menu at the cursor and returns the chosen command id (or 0)." },
  popatxy: { sig: "popAtXY(int x, int y)", desc: "Shows the menu at screen coordinates (x, y) and returns the chosen id." },
};
