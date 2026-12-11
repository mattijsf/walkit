// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.walkit

import java.io.Closeable
import java.util.TimeZone

/**
 * A loaded modern skin: its resources, its containers, its scripts, and the glue between the
 * player and the objects, run by the native engine (`libwalkit.so`). Everything runs on one
 * thread; the app calls [tick] regularly and [drawWindows] when something changed.
 *
 * The engine reads the skin's [files], asks the [host] and drives the [player] from the thread
 * that calls it, through callbacks. The [clock] is read once at the start of each call and
 * handed to the engine, which reads it from there. [close] frees the engine's side; a runtime
 * that is garbage collected unclosed is freed then.
 *
 * The engine plans each frame itself ([drawPlanned]).
 */
@Suppress("TooManyFunctions") // the one host every object and script of a skin calls into
public class SkinRuntime(
    files: SkinFiles,
    public val host: SkinHost,
    public val player: Player,
    setup: SkinSetup = SkinSetup(),
    clock: () -> Long = System::currentTimeMillis,
) : Closeable {
    /**
     * The clock every timer, animation and script reads, in ms. The app leaves the wall clock; a
     * test steps the clock itself so animations and timers land on the same frame every run.
     */
    public var clock: () -> Long = clock

    public fun now(): Long = clock()

    // the bridges stay referenced here for as long as the engine holds them
    private val filesBridge = FilesBridge(files)
    private val hostBridge = HostBridge(host, files)
    private val playerBridge = PlayerBridge(player)

    private var handle: Long =
        Native.rtNew(
            filesBridge,
            hostBridge,
            playerBridge,
            setup.skinName,
            setup.haveLibrary,
            setup.hostActions,
            VIEWPORT_W,
            VIEWPORT_H,
            clock(),
        )

    /** The engine's side, with the clock set to now; a closed runtime refuses. The test fixtures reach it too. */
    internal fun h(): Long {
        check(handle != 0L) { "the runtime is closed" }
        val now = clock()
        Native.rtSetNow(handle, now, TimeZone.getDefault().getOffset(now))
        return handle
    }

    /** Frees the engine's side; every call after refuses. */
    override fun close() {
        if (handle != 0L) {
            Native.rtFree(handle)
            handle = 0L
        }
    }

    @Suppress("ProtectedMemberInFinalClass") // the JVM's finalizer hook
    protected fun finalize() {
        close()
    }

    /**
     * What getSkinName() answers: the skin's folder name, which scripts key what they remember by,
     * set by the host before [load] or after; the name in the skin's `<skininfo>` when the host
     * gave none before [load].
     */
    public var skinName: String
        get() = Native.rtSkinName(h())
        set(value) = Native.rtSetSkinName(h(), value)

    // ---- what the host keeps between runs ------------------------------------------------------

    /**
     * Counts changes to what a host keeps of the skin between runs: the scripts' private and public
     * values, the config attributes and the color theme.
     */
    public val settingsVersion: Int get() = Native.rtSettingsVersion(h())

    /** What the host keeps of the skin between runs, as it is now; the color theme is [colorTheme]. */
    public fun savedSettings(): SavedSettings {
        val r = PackedReader(Native.rtSavedSettings(h()))
        val attributes = LinkedHashMap<String, String>()
        repeat(r.i32()) {
            val k = r.inlineString()
            attributes[k] = r.inlineString()
        }
        val strings = LinkedHashMap<String, String>()
        repeat(r.i32()) {
            val k = r.inlineString()
            strings[k] = r.inlineString()
        }
        val ints = LinkedHashMap<String, Int>()
        repeat(r.i32()) {
            val k = r.inlineString()
            ints[k] = r.i32()
        }
        return SavedSettings(attributes, strings, ints)
    }

    /**
     * Puts back what [savedSettings] gave in an earlier run, before [load], so the scripts read it
     * as they start. It counts as no change ([settingsVersion]).
     */
    public fun restoreSettings(saved: SavedSettings) {
        val out = PackedOut()
        out.i32(saved.attributes.size)
        for ((k, v) in saved.attributes) {
            out.inlineString(k)
            out.inlineString(v)
        }
        out.i32(saved.strings.size)
        for ((k, v) in saved.strings) {
            out.inlineString(k)
            out.inlineString(v)
        }
        out.i32(saved.ints.size)
        for ((k, v) in saved.ints) {
            out.inlineString(k)
            out.i32(v)
        }
        Native.rtRestoreSettings(h(), out.bytes())
    }

    /**
     * Counts changes to the skin's Config items: an item or attribute made, an attribute made by
     * newAttribute, or a value changed. A host compares it to [SkinOptions.version] to know whether
     * [skinOptions] would read differently.
     */
    public val configVersion: Int get() = Native.rtConfigVersion(h())

    /**
     * The options the skin's scripts list for Winamp's Options menu, read from the Config item
     * Winamp lists there only. An attribute whose value is another item's GUID is a submenu named
     * by the attribute, "-" is a separator, and any other is a toggle. Attributes only read with
     * getAttribute are left out. Reading makes no item. A toggle is a radio button when a toggle
     * button of the skin set to that attribute draws a picture whose id says "radio".
     */
    public fun skinOptions(): SkinOptions {
        val r = PackedReader(Native.rtSkinOptions(h()))
        val version = r.i32()
        return SkinOptions(version, optionEntries(r))
    }

    private fun optionEntries(r: PackedReader): List<SkinOptions.Entry> =
        List(r.i32()) {
            when (val kind = r.i32()) {
                1 -> {
                    val key = SkinOptions.Key(r.inlineString(), r.inlineString())
                    SkinOptions.Toggle(key, r.inlineString(), r.i32() != 0, r.i32() != 0)
                }

                2 -> {
                    SkinOptions.Separator
                }

                3 -> {
                    SkinOptions.Submenu(r.inlineString(), optionEntries(r))
                }

                else -> {
                    throw IllegalStateException("walkit packed options: entry kind $kind")
                }
            }
        }

    /**
     * Flips the option [key] names as a pick from Winamp's menu does: "1" over a value that reads
     * as 0, "0" over any other. It is set with setData, so every script hears onDataChanged and the
     * value is kept with the skin's settings. False for an unknown key, a separator, or a value
     * that is a GUID, a submenu's or not.
     */
    public fun toggleSkinOption(key: SkinOptions.Key): Boolean = Native.rtToggleSkinOption(h(), key.item, key.attribute)

    // ---- the screen --------------------------------------------------------------------------

    /** The screen as scripts ask for it (`getViewportWidth`): the phone's view in layout pixels once known. */
    public val viewport: Pair<Int, Int> get() = Native.rtViewport(h()).let { it[0] to it[1] }

    /**
     * The space the app has for the stack, in layout pixels; null leaves each window at the size it
     * has. A new one puts each window where the phone draws it in the new viewport: against the
     * edges a script moved it to, or in the middle.
     */
    public var viewSize: Pair<Int, Int>?
        get() = Native.rtViewSize(h()).takeIf { it.size == 2 }?.let { it[0] to it[1] }
        set(value) = Native.rtSetViewSize(h(), value?.first ?: 0, value?.second ?: 0)

    /**
     * How the host shows the windows, as one value ([Presentation]); setting it changes what
     * differs, as setting the view size, the viewport, the columns, the column width, the stretch
     * and the touch slop one by one does.
     */
    public var presentation: Presentation
        get() {
            val p = Native.rtPresentation(h())
            return Presentation(
                viewSize = if (p[0] != 0) p[1] to p[2] else null,
                viewport = p[3] to p[4],
                columns = p[5],
                columnWidth = p[6],
                stretchLast = p[7] != 0,
                touchSlop = p[8],
                freeWindows = p[9] != 0,
                touch = p[10] != 0,
                skinListFont = p[11] != 0,
                listRowExtra = p[12],
                snapReach = p[13],
            )
        }
        set(value) =
            Native.rtSetPresentation(
                h(),
                value.viewSize != null,
                value.viewSize?.first ?: 0,
                value.viewSize?.second ?: 0,
                value.viewport.first,
                value.viewport.second,
                value.columns,
                value.columnWidth,
                value.stretchLast,
                value.touchSlop,
                value.freeWindows,
                value.touch,
                value.skinListFont,
                value.listRowExtra,
                value.snapReach,
            )

    // ---- loading and themes --------------------------------------------------------------------

    /** Loads `skin.xml` and everything it includes, builds the windows and starts the scripts. */
    public fun load() {
        Native.rtLoad(h())
    }

    /** The skin's color themes (gammasets), in the order the skin defines them. */
    public val colorThemes: List<String> get() = Native.rtColorThemes(h()).toList()

    /** The color theme in use. */
    public val colorTheme: String? get() = Native.rtColorTheme(h())

    /** Wears the color theme named [name], matched ignoring case; an unknown name changes nothing. */
    public fun selectColorTheme(name: String): Unit = Native.rtSelectColorTheme(h(), name)

    // ---- windows -------------------------------------------------------------------------------

    /** The windows on screen, top to bottom: the main one first. */
    public val windowIds: List<WindowId> get() = Native.rtWindowIds(h()).map { WindowId(it) }

    /** The main window as it shows now (its normal layout or its shade), or null when the skin has none. */
    public val mainWindow: WindowId? get() = Native.rtMainWindow(h()).takeIf { it >= 0 }?.let { WindowId(it) }

    /** What [id] is like now; see [WindowInfo]. */
    public fun windowInfo(id: WindowId): WindowInfo {
        val r = PackedReader(Native.rtWindowInfo(h(), id.raw))
        val wid = WindowId(r.i32())
        val size = r.i32() to r.i32()
        val minW = r.i32()
        val minH = r.i32()
        val maxW = r.i32()
        val maxH = r.i32()
        val resizable = r.i32() != 0
        val edgeX = edge(r.i32())
        val edgeY = edge(r.i32())
        val container = r.inlineString()
        val layout = r.inlineString()
        return WindowInfo(wid, size, minW, minH, maxW, maxH, resizable, edgeX, edgeY, container, layout)
    }

    private fun edge(v: Int): Edge? =
        when (v) {
            0 -> Edge.START
            1 -> Edge.END
            else -> null
        }

    /**
     * The object with id [id] in the windows on screen, the top one first, as a host or a check
     * finds what to tap; null when none has it. See [ObjectInfo].
     */
    public fun objectInfo(id: String): ObjectInfo? {
        val r = PackedReader(Native.rtObjectInfo(h(), id) ?: return null)
        val window = WindowId(r.i32())
        val rect = r.rect()
        val stackRect = r.rect()
        val visible = r.i32() != 0
        val className = r.inlineString()
        return ObjectInfo(window, rect, stackRect, visible, className)
    }

    /** The window container [container] shows now (its current layout), or null when the skin has no such container. */
    public fun windowOf(container: String): WindowId? = Native.rtWindowOf(h(), container).takeIf { it >= 0 }?.let { WindowId(it) }

    /** The window that has the focus: the one pressed last, else the main window. */
    public val focusedWindow: WindowId?
        get() = Native.rtFocusedWindow(h()).takeIf { it >= 0 }?.let { WindowId(it) }

    /**
     * Gives [id] the focus, as a press on it does: for a host whose windows take the keyboard by
     * other ways than a touch. Its title bar and the one that lost the focus show it on the next
     * frame. Nothing for an id that is no window on screen.
     */
    public fun focusWindow(id: WindowId): Unit = Native.rtFocusWindow(h(), id.raw)

    /**
     * Whether the app has the keyboard. While another app has it no window shows the focus, as
     * every Winamp window shows itself behind then; the window that had it shows it again when
     * the app is active again. A touch makes the app active too.
     */
    public fun setAppActive(active: Boolean): Unit = Native.rtSetAppActive(h(), active)

    /** Where [id] sits in the stack, in layout pixels. */
    public fun windowRect(id: WindowId): Rect = Native.rtWindowRect(h(), id.raw).let { Rect(it[0], it[1], it[2], it[3]) }

    /** Opens the window of [container] in the stack; false when the skin has no such container. */
    public fun openWindow(container: String): Boolean = Native.rtOpenWindow(h(), container)

    /** Closes the window of [container]; false when the skin has no such container. */
    public fun closeWindow(container: String): Boolean = Native.rtCloseWindow(h(), container)

    /**
     * Opens a dynamic container from [template] (or the best `hold="@all@"` template for [guid]
     * when [template] is empty) with [title]. Null when no matching template exists.
     */
    public fun openDynamicWindow(
        template: String = "",
        guid: String = "",
        title: String = "",
    ): WindowId? = Native.rtOpenDynamicWindow(h(), template, guid, title).takeIf { it != 0 }?.let { WindowId(it) }

    /** Closes window [id] (including dynamic windows); false when it was not open. */
    public fun closeWindowById(id: WindowId): Boolean = Native.rtCloseWindowById(h(), id.raw)

    /** [id]'s size as it shows now, in layout pixels. */
    public fun windowSize(id: WindowId): Pair<Int, Int> = Native.rtWindowSize(h(), id.raw).let { it[0] to it[1] }

    /** Sizes [id] to [width] by [height] where it is, as the host sizes a window to its box. */
    public fun resizeWindow(
        id: WindowId,
        width: Int,
        height: Int,
    ): Unit = Native.rtResizeWindow(h(), id.raw, width, height)

    /**
     * Puts [id] at [x], [y] in the viewport, among windows set out apart
     * ([Presentation.freeWindows]): where the host kept it between runs. Nothing changes while the
     * windows are one stack.
     */
    public fun placeWindow(
        id: WindowId,
        x: Int,
        y: Int,
    ): Unit = Native.rtPlaceWindow(h(), id.raw, x, y)

    /**
     * Where [id] visibly ends on the right; with [layOutFirst] after laying it out at its size,
     * as the stack is measured.
     */
    public fun contentRight(
        id: WindowId,
        layOutFirst: Boolean = false,
    ): Int = Native.rtContentRight(h(), id.raw, layOutFirst)

    /** Whether a window docked under the main one shows a list (a playlist editor, a media library, a color theme list). */
    public val listWindowOpen: Boolean get() = Native.rtListWindowOpen(h())

    /**
     * How far right the stack shows in one column while the main window shows [width] across (0 for
     * what it shows now): that width, or a docked window its minimum width makes wider, in layout
     * pixels. It changes no window's size and runs no layout pass. 0 without a main window.
     */
    public fun shownWidth(width: Int = 0): Int = Native.rtShownWidth(h(), width)

    /**
     * How large the stack is in [columns] at every window's natural height, with a right column
     * [columnWidth] wide, in layout pixels. It changes no window's size and runs no layout pass, so
     * the skin hears nothing: the host weighs one column against two with it. Null without a main
     * window.
     */
    public fun naturalStackSize(
        columns: Int,
        columnWidth: Int = 0,
    ): Pair<Int, Int>? = Native.rtNaturalStackSize(h(), columns, columnWidth).takeIf { it.size == 2 }?.let { it[0] to it[1] }

    /**
     * The left column of the stack in two columns, in layout pixels from the stack's top-left
     * corner: from the left edge to where the right column starts, and from the top to where the
     * lowest window in it ends as Winamp docks to it. Null for a stack in one column: the columns
     * are not 2, or no list window is open.
     */
    public fun leftColumn(): Rect? = Native.rtLeftColumn(h()).takeIf { it.size == 4 }?.let { Rect(it[0], it[1], it[2], it[3]) }

    /** Whether a window besides the main one is open, which Back would put away. */
    public val windowOpen: Boolean get() = Native.rtWindowOpen(h())

    /**
     * How many times a script moved the main window against an edge of the viewport after the
     * listener picked from one of its menus in the same touch.
     */
    public val edgePlacements: Int get() = Native.rtEdgePlacements(h())

    /**
     * Where the visualizer shows in the stack, in layout pixels: a shown window holder for Winamp's
     * visualizer (`hold="guid:avs"`, Winamp Modern's drawer in its visualizer mode) or for its video,
     * which the app does not play, cut to the groups around it, as they cut what is drawn inside
     * them. Null when none shows, or none of it is left uncut (a drawer shut). The app draws its
     * visualizer there.
     */
    public val visRect: Rect? get() = Native.rtVisRect(h()).takeIf { it.size == 4 }?.let { Rect(it[0], it[1], it[2], it[3]) }

    /** Where the app draws its own content inside window [id] (its window holder, empty bucket, or browser), or null. */
    public fun windowContentRect(id: WindowId): Rect? =
        Native.rtWindowContentRect(h(), id.raw).takeIf { it.size == 4 }?.let { Rect(it[0], it[1], it[2], it[3]) }

    /** Where the app draws its own content inside window [id] and what slot it is, or null. */
    public fun windowContent(id: WindowId): WindowContent? {
        val bytes = Native.rtWindowContent(h(), id.raw)
        if (bytes.isEmpty()) return null
        val r = PackedReader(bytes)
        val rect = Rect(r.i32(), r.i32(), r.i32(), r.i32())
        val tag = r.inlineString()
        val guid = r.inlineString()
        val kind = r.inlineString()
        return WindowContent(rect, tag, guid, kind)
    }

    /** All visible host content slots inside window [id] (in draw order). */
    public fun windowContents(id: WindowId): List<WindowContent> {
        val bytes = Native.rtWindowContents(h(), id.raw)
        if (bytes.isEmpty()) return emptyList()
        val r = PackedReader(bytes)
        val n = r.i32()
        return List(n) {
            val rect = Rect(r.i32(), r.i32(), r.i32(), r.i32())
            val tag = r.inlineString()
            val guid = r.inlineString()
            val kind = r.inlineString()
            WindowContent(rect, tag, guid, kind)
        }
    }

    /** A named `<color>` element from the skin, tinted by the active color theme, or null. */
    public fun skinColor(name: String): Rgb? {
        val c = Native.rtSkinColor(h(), name)
        return if (c < 0) null else Rgb(c)
    }

    /** The 24 `genex.bmp` palette colors for classic ML and gen windows (`wa_dlg.h` order). */
    public fun classicGenexColors(): List<Rgb> = Native.rtClassicGenexColors(h()).map(::Rgb)

    /**
     * The app closed its visualizer window, which stands in for the skin's visualizer and video
     * windows: each of those a script had it open goes back into the skin, as the skin's
     * window's Reattach button puts it (Winamp Modern's `button.vis.reattach`), the button in the
     * skin's window for it whose id says "attach". The skin's window stays shut.
     */
    public fun visualizerWindowClosed(): Unit = Native.rtVisualizerWindowClosed(h())

    /** Closes the window opened last, as Back does. */
    public fun closeTopWindow(): Unit = Native.rtCloseTopWindow(h())

    /** The stack's size, in layout pixels. */
    public val stackSize: Pair<Int, Int> get() = Native.rtStackSize(h()).let { it[0] to it[1] }

    /**
     * The part of the stack its windows show, in layout pixels: [stackSize] with each window cut on
     * its right to where it shows and on its bottom to the part Winamp docks and snaps to.
     */
    public val drawnSize: Pair<Int, Int> get() = Native.rtDrawnSize(h()).let { it[0] to it[1] }

    /** The engine asks for a redraw. */
    public fun invalidate(): Unit = Native.rtInvalidate(h())

    /** Lays the main window out now, for a script that asks where something is. */
    public fun ensureLayout(): Unit = Native.rtEnsureLayout(h())

    // ---- per frame -----------------------------------------------------------------------------

    /** Whether a target slide runs now. */
    public val sliding: Boolean get() = Native.rtSliding(h())

    /** Whether something moves by itself right now: a target slide, or an animation playing and not paused. */
    public val animating: Boolean get() = Native.rtAnimating(h())

    /**
     * Whether something on the skin moves smoothly by itself now and wants a frame on every display
     * frame: a target slide, a visualizer while the music plays, an animation playing.
     */
    public val framesWanted: Boolean get() = Native.rtFramesWanted(h())

    /**
     * When, in [clock] milliseconds, something on the skin next changes by itself: a running timer
     * firing, an animation's next frame, a target slide, a ticker's next step. Null when nothing
     * will. A time due already comes back as it is.
     */
    public fun nextDueAt(): Long? = Native.rtNextDueAt(h()).takeIf { it != Long.MIN_VALUE }

    /** What the engine has done so far, for a host's timing log or probe; see [EngineStats]. */
    public val stats: EngineStats get() = Native.rtStats(h()).let { EngineStats(it[0], it[1], it[2], it[3]) }

    /** [tick] with the next target slide placed [slideLead] ms ahead of now. */
    public fun tick(slideLead: Long): Boolean = Native.rtTick(h(), slideLead.coerceAtLeast(0))

    /**
     * Advances timers, tickers and player-driven objects. Returns true when a redraw is due: when
     * something that shows changed, a visualizer that moves only once its 25 ms step has passed.
     */
    public fun tick(): Boolean = Native.rtTick(h(), -1)

    /** Every window's drawing with its place in the stack; draw each translated to its rectangle. */
    public fun drawWindows(): List<Pair<Rect, List<DrawCmd>>> = frame(now()).windows.map { it.rect to it.cmds }

    /**
     * Every window's drawing as [drawWindows] gives it, with a plan for each ([WindowPlan]): what a
     * renderer may keep of the window between frames, worked out by the engine at [nowMs] in any
     * clock that only moves forward. A command unchanged since the frame before is the same object
     * as in that frame.
     */
    public fun drawPlanned(nowMs: Long): Planned =
        frame(nowMs).windows.let { windows -> Planned(windows.map { it.rect to it.cmds }, windows.map { it.plan }) }

    /** Nanoseconds the engine spent planning its frames, the drawing itself left out; for timing runs. */
    public val planNanos: Long get() = Native.rtStats(h())[PLAN_NANOS]

    /** Windows the engine planned from the start, as against those that kept their plan; for tests and timing runs. */
    public val fullPlans: Long get() = Native.rtStats(h())[FULL_PLANS]

    /** Nanoseconds in the native draw call (the drawing, its planning and its packing), over every frame so far; for timing runs. */
    public var nativeDrawNanos: Long = 0L
        private set

    /** Nanoseconds reading the packed frames into [DrawCmd]s, over every frame so far; for timing runs. */
    public var decodeNanos: Long = 0L
        private set

    /** The packed frames' bytes, over every frame so far; for timing runs. */
    public var frameBytes: Long = 0L
        private set

    /** Each window's commands as the last frame had them, which the next frame keeps stretches of. */
    private var kept = HashMap<WindowId, List<DrawCmd>>()

    private fun frame(nowMs: Long): PackedFrame.Frame {
        val t0 = System.nanoTime()
        val bytes = Native.rtDrawWindows(h(), nowMs)
        val t1 = System.nanoTime()
        val frame = PackedFrame.decode(bytes) { kept[it] }
        val next = HashMap<WindowId, List<DrawCmd>>(frame.windows.size * 2)
        for (w in frame.windows) next[w.id] = w.cmds
        kept = next
        decodeNanos += System.nanoTime() - t1
        nativeDrawNanos += t1 - t0
        frameBytes += bytes.size
        return frame
    }

    // ---- touches -------------------------------------------------------------------------------

    /**
     * Pointer events take points of the stack (see [windowRect]); objects hear points of their
     * window. [seq] names this touch for [menuTarget], [moveTarget] and [rightClick].
     */
    public fun pointerDown(
        x: Int,
        y: Int,
        seq: Int = 0,
    ): Unit = Native.rtPointerDown(h(), x, y, seq)

    /** [pointerDown] at a point of [window], in that window's pixels. */
    public fun pointerDown(
        window: WindowId,
        x: Int,
        y: Int,
        seq: Int = 0,
    ): Unit = Native.rtPointerDownIn(h(), window.raw, x, y, seq)

    public fun pointerMove(
        x: Int,
        y: Int,
    ): Unit = Native.rtPointerMove(h(), x, y)

    /** [pointerMove] at a point of [window], in that window's pixels. */
    public fun pointerMove(
        window: WindowId,
        x: Int,
        y: Int,
    ): Unit = Native.rtPointerMoveIn(h(), window.raw, x, y)

    /**
     * A mouse or a pen moves to a point of the stack with no button held: the object under it
     * hears it come in and move, the one it left hears it go, and a button shows its hover
     * picture. While a press is held this does nothing.
     */
    public fun pointerHover(
        x: Int,
        y: Int,
    ): Unit = Native.rtPointerHover(h(), x, y)

    /** [pointerHover] at a point of [window], in that window's pixels. */
    public fun pointerHover(
        window: WindowId,
        x: Int,
        y: Int,
    ): Unit = Native.rtPointerHoverIn(h(), window.raw, x, y)

    /** A mouse or a pen has left the skin's windows. */
    public fun pointerLeave(): Unit = Native.rtPointerLeave(h())

    /** A key went down: notifies `System.onKeyDown` and the focused window's `onKeyDown`. */
    public fun keyDown(key: String): Boolean = Native.rtKeyDown(h(), key)

    /** A key went up: notifies the focused window's `onKeyUp`. */
    public fun keyUp(key: String): Boolean = Native.rtKeyUp(h(), key)

    /** A character was typed: notifies the focused window's `onChar`. */
    public fun keyChar(ch: String): Boolean = Native.rtKeyChar(h(), ch)

    /**
     * The tooltip to show beside the mouse now, or null: from 350 ms after the mouse came onto an
     * object, for 3 s, as Winamp shows it. Ask again at [nextDueAt].
     */
    public val tooltip: String?
        get() = Native.rtTooltip(h()).ifEmpty { null }

    public fun pointerUp(
        x: Int,
        y: Int,
    ): Unit = Native.rtPointerUp(h(), x, y)

    /** [pointerUp] at a point of [window], in that window's pixels. */
    public fun pointerUp(
        window: WindowId,
        x: Int,
        y: Int,
    ): Unit = Native.rtPointerUpIn(h(), window.raw, x, y)

    /** A second tap of a double tap, at a point of the stack; [seq] names it as [pointerDown]'s does. */
    public fun doubleTap(
        x: Int,
        y: Int,
        seq: Int = 0,
    ): Unit = Native.rtDoubleTap(h(), x, y, seq)

    /** [doubleTap] at a point of [window], in that window's pixels. */
    public fun doubleTap(
        window: WindowId,
        x: Int,
        y: Int,
        seq: Int,
    ): Unit = Native.rtDoubleTapIn(h(), window.raw, x, y, seq)

    /**
     * The seq of the last [pointerDown] or [doubleTap] when it landed on an object with a skin menu,
     * else null: [rightClick] with that seq opens the menu.
     */
    public val menuTarget: Int? get() = Native.rtMenuTarget(h()).takeIf { it != Int.MIN_VALUE }

    /**
     * The seq of the last [pointerDown] when it landed on no object, or the object it pressed moves
     * the window, else null; a [doubleTap] clears it. The host moves the skin when such a press
     * turns into a drag.
     */
    public val moveTarget: Int? get() = Native.rtMoveTarget(h()).takeIf { it != Int.MIN_VALUE }

    /**
     * A right click on the object the touch [seq] landed on, at the point it landed (see
     * [menuTarget]), as a separate touch. Nothing happens for an older touch's seq, or when the
     * object is no longer on screen.
     */
    public fun rightClick(seq: Int): Unit = Native.rtRightClick(h(), seq)

    /**
     * Runs [block] as a touch the listener made, from which a script may pop a menu. The pointer
     * calls run in it; a host that opens the skin's menu itself wraps that call in it too. [fresh]
     * starts a new touch, whose menu count starts over.
     */
    public fun <T> gesture(
        fresh: Boolean = true,
        block: () -> T,
    ): T {
        Native.rtGestureBegin(h(), fresh)
        try {
            return block()
        } finally {
            Native.rtGestureEnd(h())
        }
    }

    /**
     * The listener's pick from [menu], a menu a script popped, by command id, or 0: shown through
     * [SkinHost.chooseFromMenu] when a touch is in progress ([gesture]), at most a few times per
     * touch, and not after one closed without the listener.
     */
    public fun menuChoice(menu: SkinMenu): Int {
        hostBridge.offered = menu
        try {
            return Native.rtMenuChoice(h(), PackedMenu.encode(menu))
        } finally {
            hostBridge.offered = null
        }
    }

    /**
     * Ends the press under the finger without a release: a button no longer shows pressed and gives
     * no click, a slider stops dragging without a final position. For a host that takes the touch,
     * such as a long press that opens the app's menu.
     */
    public fun pointerCancel(): Unit = Native.rtPointerCancel(h())

    /**
     * Makes the moves and the release of the press now held land exactly where they say, as a
     * mouse's do: no touch slop keeps the press on its control. For a host's magnifier, which
     * steers the press with a finger geared down; the next [pointerDown] turns it off.
     */
    public fun setPointerPrecise(precise: Boolean): Unit = Native.rtSetPointerPrecise(h(), precise)

    // ---- classic skins -------------------------------------------------------------------------

    /**
     * A classic skin's switches the host keeps in step with its own settings: a press on the time
     * or the vis, or on the equalizer's auto, changes them in the skin, and a host reads them back
     * after a touch; a host's own setting changing sets them. See [ClassicSwitches].
     */
    public var classicSwitches: ClassicSwitches
        get() =
            Native.rtClassicSwitches(h()).let {
                ClassicSwitches(it[0] != 0, it[1] != 0, ClassicVisMode.entries.getOrElse(it[2]) { ClassicVisMode.ANALYZER })
            }
        set(value) = Native.rtSetClassicSwitches(h(), value.timeRemaining, value.eqAuto, value.visMode.ordinal)

    /**
     * Shows [rows] as a classic playlist's selection, as the host's playlist has it after its
     * select all or invert; the host is not told back. A tap on a row selects that one alone again.
     */
    public fun setClassicPlaylistSelection(rows: Collection<Int>): Unit =
        Native.rtSetClassicPlaylistSelection(h(), rows.toIntArray())

    /**
     * Scrolls the playlist by [rows], down for more than 0, within its songs: a classic skin's, or
     * a modern skin's. For a mouse wheel over the list.
     */
    public fun scrollPlaylist(rows: Int): Unit = Native.rtScrollPlaylist(h(), rows)

    /**
     * Scrolls the list under the point ([x], [y]) of the stack by [rows], down for more than 0: a
     * playlist, classic or modern, or a list of color themes, each within what it holds. False
     * when no list is under the point. For a mouse wheel, wherever a skin shows its lists.
     */
    public fun scrollAt(
        x: Int,
        y: Int,
        rows: Int,
    ): Boolean = Native.rtScrollAt(h(), x, y, rows)

    /**
     * What a press at ([x], [y]) of the stack would take hold of in a modern skin: a divider
     * between panes or a window's resize grip, by the way it is dragged, else the arrow. While
     * one of them is dragged the answer is its shape wherever the pointer is. For the pointer
     * icon of a device with a mouse.
     */
    public fun pointerShapeAt(
        x: Int,
        y: Int,
    ): PointerShape = PointerShape.entries.getOrElse(Native.rtPointerShapeAt(h(), x, y)) { PointerShape.ARROW }

    /** The first song a classic playlist shows: how far it is scrolled. */
    public val classicPlaylistScroll: Int
        get() = Native.rtClassicPlaylistScroll(h())

    /**
     * Scrolls a classic playlist as little as brings song [row] (from 0) into view: to the top row
     * when it lies above what shows, to the bottom row when it lies below, and not at all when it
     * shows already. For a selection moved by the arrow keys, and for following the song that plays.
     */
    public fun showClassicPlaylistRow(row: Int): Unit = Native.rtShowClassicPlaylistRow(h(), row)

    /**
     * Scrolls the playlist as little as brings song [row] (from 0) into view, as Winamp's playlist
     * does for a selection the keys moved: a classic skin's, or a modern skin's.
     */
    public fun showPlaylistRow(row: Int): Unit = Native.rtShowPlaylistRow(h(), row)

    /**
     * Whether the playlist has the keyboard: since a press on it, or while its own window has the
     * focus. A host sends the keys there, as Winamp sends them to its playlist window: the arrow
     * keys move the playlist's selection, where in the main window they turn the volume.
     */
    public val playlistHasKeys: Boolean
        get() = Native.rtFocusedPart(h()) == 1

    /**
     * Brings song [row] (from 0), the one that plays, into the middle of the playlist when it does
     * not show, as Winamp's playlist follows the song: a classic skin's, or a modern skin's.
     */
    public fun followPlaylistSong(row: Int): Unit = Native.rtFollowPlaylistSong(h(), row)

    /**
     * Lets a classic skin's windows switch to their shade bars, from their shade buttons and a
     * double tap on their title bars, or not; turning it off puts every shaded one back in its
     * normal layout. On unless the host says otherwise.
     */
    public fun setClassicShades(on: Boolean): Unit = Native.rtSetClassicShades(h(), on)

    /**
     * Puts [marks] on a classic playlist's rows ([RowMarks]); the host sets them again when its
     * playlist changes. [RowMarks.NONE] takes them off.
     */
    public fun setClassicRowMarks(marks: RowMarks): Unit =
        Native.rtSetClassicRowMarks(
            h(),
            marks.marks.map { it.pixels.joinToString("\n") }.toTypedArray(),
            marks.marks.map { it.text }.toTypedArray(),
            marks.rows.map { it ?: -1 }.toIntArray(),
            marks.place.ordinal,
        )

    /**
     * The keys held with the next press, from a keyboard beside a mouse or a finger: a classic
     * playlist's row takes Ctrl and Shift as Winamp's does, Ctrl adding the row to the selection
     * or taking it out and Shift selecting the rows from the last one picked. They hold until the
     * host says again; the host hears the selection as `PLAYLIST_SELECTION` with the rows.
     */
    public fun setPointerModifiers(
        ctrl: Boolean,
        shift: Boolean,
    ): Unit = Native.rtSetPointerModifiers(h(), ctrl, shift)

    /**
     * The controls of the window the press now held is on, in stack pixels, for a host's
     * magnifier to show and steer the press between; empty without a press. A classic window
     * lists each control by the box it answers in, and, while one of its playlist buttons is held,
     * the pictures of its menu ([TouchControl.magnify]).
     */
    public fun pressControls(): List<TouchControl> =
        Native.rtPressControls(h()).toList().chunked(TOUCH_CONTROL_INTS) {
            TouchControl(Rect(it[0], it[1], it[2], it[3]), it[4] != 0)
        }

    private companion object {
        /** Ints [Native.rtPressControls] gives each control. */
        const val TOUCH_CONTROL_INTS = 5

        /** The screen a skin may place windows on before the host sets a view size: a Full HD portrait phone. */
        const val VIEWPORT_W = 1080
        const val VIEWPORT_H = 1920

        /** Where the planner's numbers sit in what `rtStats` gives, after the engine's four. */
        const val PLAN_NANOS = 4
        const val FULL_PLANS = 5
    }
}
