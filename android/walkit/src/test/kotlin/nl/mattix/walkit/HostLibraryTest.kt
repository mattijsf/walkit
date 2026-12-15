// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.walkit

import nl.mattix.walkit.fixtures.Listen
import nl.mattix.walkit.fixtures.heard
import nl.mattix.walkit.fixtures.recordEvents
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** On a plain JVM the engine comes from the test fixtures' host build: a skin loads and draws. */
class HostLibraryTest {
    private val files =
        object : SkinFiles {
            private val m =
                mapOf(
                    "skin.xml" to
                        """<WinampAbstractionLayer version="0.8"><include file="player.xml"/></WinampAbstractionLayer>""",
                    "player.xml" to
                        """<container id="main" name="t" default_visible="1"><layout id="normal" w="200" h="100">""" +
                        """<button id="play" action="PLAY" x="10" y="10" w="20" h="20"/></layout></container>""",
                ).mapValues { it.value.toByteArray() }

            override fun read(path: String): ByteArray? = m[SkinFiles.normalize(path)]

            override fun names(): List<String> = m.keys.toList()
        }

    private val host =
        object : SkinHost {
            override fun imageSize(file: String): Pair<Int, Int>? = null

            override fun textWidth(
                text: String,
                font: FontDef?,
                size: Int,
            ): Int = text.length * size / 2

            override fun log(message: String) = Unit

            override fun invalidate() = Unit
        }

    @Test
    fun `a skin loads and draws on the host build`() {
        SkinRuntime(files, host, FakePlayer(), clock = { 0L }).use { rt ->
            rt.load()
            val main = checkNotNull(rt.mainWindow)
            assertEquals(200 to 100, rt.windowSize(main))
            rt.tick()
            assertEquals(1, rt.drawWindows().size)
        }
    }

    @Test
    fun `a host sets the classic switches and reads them back`() {
        SkinRuntime(files, host, FakePlayer(), clock = { 0L }).use { rt ->
            rt.load()
            assertEquals(ClassicSwitches(), rt.classicSwitches)
            val set = ClassicSwitches(timeRemaining = true, eqAuto = true, visMode = ClassicVisMode.SCOPE)
            rt.classicSwitches = set
            assertEquals(set, rt.classicSwitches)
            rt.setClassicPlaylistSelection(listOf(0, 3))
            // no playlist window is open: the list is not scrolled, and stays so
            rt.scrollPlaylist(2)
            assertEquals(false, rt.scrollAt(10, 10, 2))
            assertEquals(PointerShape.ARROW, rt.pointerShapeAt(10, 10))
            rt.showClassicPlaylistRow(3)
            rt.showPlaylistRow(3)
            rt.followPlaylistSong(3)
            assertEquals(false, rt.playlistHasKeys)
            assertEquals(0, rt.classicPlaylistScroll)
            val main = rt.mainWindow
            assertEquals(main, rt.focusedWindow)
            main?.let { rt.focusWindow(it) }
            assertEquals(main, rt.focusedWindow)
            rt.setAppActive(false)
            assertEquals(main, rt.focusedWindow)
            rt.setAppActive(true)
            rt.pointerHover(10, 10)
            rt.pointerLeave()
            assertEquals(null, rt.tooltip)
            rt.setClassicShades(false)
            rt.setPointerModifiers(ctrl = true, shift = false)
            rt.setClassicRowMarks(RowMarks(listOf(RowMark(listOf("#.#", ".#."), "A"), RowMark(text = "B")), listOf(0, null, 1)))
            rt.setClassicRowMarks(RowMarks.NONE)
        }
    }

    @Test
    fun `dynamic windows, content slots, palette colors and key input work across JNI`() {
        val multiFiles =
            object : SkinFiles {
                private val m =
                    mapOf(
                        "skin.xml" to
                            """<WinampAbstractionLayer version="0.8"><include file="player.xml"/></WinampAbstractionLayer>""",
                        "player.xml" to
                            """<elements><color id="wasabi.list.background" value="18,34,56"/></elements>""" +
                            """<container id="main" name="Main" default_visible="1"><layout id="normal" w="400" h="200">""" +
                            """<component id="vid" x="0" y="0" w="180" h="120" param="guid:video"/>""" +
                            """<browser id="br" x="200" y="10" w="190" h="180"/>""" +
                            """</layout></container>""" +
                            """<container id="panel" name=":componenttitle" dynamic="1" hold="@all@">""" +
                            """<layout id="normal" w="240" h="140">""" +
                            """<windowholder id="h" hold="@all@" x="8" y="20" w="-16" h="-28" relatw="1" relath="1"/>""" +
                            """</layout></container>""",
                    ).mapValues { it.value.toByteArray() }

                override fun read(path: String): ByteArray? = m[SkinFiles.normalize(path)]

                override fun names(): List<String> = m.keys.toList()
            }

        SkinRuntime(multiFiles, host, FakePlayer(), clock = { 0L }).use { rt ->
            rt.load()
            val main = checkNotNull(rt.mainWindow)

            val slots = rt.windowContents(main)
            assertEquals(2, slots.size)
            assertEquals("video", slots[0].kind)
            assertEquals("browser", slots[1].kind)
            assertEquals(slots[0], rt.windowContent(main))
            assertEquals(slots[0].rect, rt.windowContentRect(main))

            assertEquals(Rgb((18 shl 16) or (34 shl 8) or 56), rt.skinColor("wasabi.list.background"))
            assertNull(rt.skinColor("missing.color"))
            assertEquals(24, rt.classicGenexColors().size)

            val dyn = rt.openDynamicWindow("", "guid:ml", "Library")
            assertNotNull(dyn)
            val dynContent = rt.windowContent(dyn!!)
            assertNotNull(dynContent)
            assertEquals("ml", dynContent!!.kind)
            assertTrue(rt.closeWindowById(dyn))
            assertNull(rt.windowContent(dyn))

            assertFalse(rt.keyDown("ctrl+a"))
            assertFalse(rt.keyUp("escape"))
            assertFalse(rt.keyChar("a"))
        }
    }

    @Test
    fun `track rating bridges across JNI for script writes, external changes, and snap-back`() {
        val maki = ratingScriptBytecode()
        val ratingFiles =
            object : SkinFiles {
                private val m =
                    mapOf(
                        "skin.xml" to
                            (
                                """<WinampAbstractionLayer version="0.8">""" +
                                    """<include file="player.xml"/>""" +
                                    """</WinampAbstractionLayer>"""
                            ).toByteArray(),
                        "player.xml" to
                            (
                                """<groupdef id="main.group" w="200" h="100">""" +
                                    """<button id="rate4" x="10" y="10" w="20" h="20"/>""" +
                                    """<button id="rate9" x="40" y="10" w="20" h="20"/>""" +
                                    """<text id="out" text="" x="10" y="40" w="180" h="20"/>""" +
                                    """<script id="rate.script" file="rate.maki"/>""" +
                                    """</groupdef>""" +
                                    """<container id="main" name="t" default_visible="1">""" +
                                    """<layout id="normal" w="200" h="100">""" +
                                    """<group id="main.group" x="0" y="0" w="200" h="100"/>""" +
                                    """</layout></container>"""
                            ).toByteArray(),
                        "rate.maki" to maki,
                    )

                override fun read(path: String): ByteArray? = m[SkinFiles.normalize(path)]

                override fun names(): List<String> = m.keys.toList()
            }

        fun drawnText(rt: SkinRuntime): String? =
            rt
                .drawWindows()
                .flatMap { it.second }
                .filterIsInstance<DrawCmd.Text>()
                .firstOrNull()
                ?.text

        val player = FakePlayer().apply { setRating(2) }
        SkinRuntime(ratingFiles, host, player, clock = { 0L }).use { rt ->
            rt.load()
            rt.recordEvents()
            assertEquals("2", drawnText(rt))
            assertFalse(rt.tick())
            assertEquals(
                emptyList<Pair<String, List<Int>>>(),
                rt.heard(listOf(Listen(null, "oncurrenttrackrated", "rated", 1))),
            )

            // Script-initiated setCurrentTrackRating(4) calls Player.setRating(4) and fires onCurrentTrackRated(4).
            rt.pointerDown(15, 15)
            rt.pointerUp(15, 15)
            assertEquals(4, player.rating)
            assertEquals("4:4", drawnText(rt))
            assertEquals(
                listOf("rated" to listOf(4)),
                rt.heard(listOf(Listen(null, "oncurrenttrackrated", "rated", 1))),
            )
            assertFalse(rt.tick())

            // Out-of-range script value (9) clamps to 5.
            rt.pointerDown(45, 15)
            rt.pointerUp(45, 15)
            assertEquals(5, player.rating)
            assertEquals("5:5", drawnText(rt))
            assertEquals(
                listOf("rated" to listOf(5)),
                rt.heard(listOf(Listen(null, "oncurrenttrackrated", "rated", 1))),
            )

            // External Player rating change propagates on tick().
            player.setRating(1)
            assertTrue(rt.tick())
            assertEquals("1:1", drawnText(rt))
            assertEquals(
                listOf("rated" to listOf(1)),
                rt.heard(listOf(Listen(null, "oncurrenttrackrated", "rated", 1))),
            )
            assertFalse(rt.tick())
        }

        // Unratable host ignores setRating: onCurrentTrackRated(0) still fires so UI snaps back.
        val attempted = ArrayList<Int>()
        val unratable =
            object : Player by FakePlayer() {
                override val rating: Int get() = 0

                override fun setRating(rating: Int) {
                    attempted += rating
                }
            }
        SkinRuntime(ratingFiles, host, unratable, clock = { 0L }).use { rt ->
            rt.load()
            rt.recordEvents()
            assertEquals("0", drawnText(rt))
            rt.pointerDown(15, 15)
            rt.pointerUp(15, 15)
            assertEquals(listOf(4), attempted)
            assertEquals("0:0", drawnText(rt))
            assertEquals(
                listOf("rated" to listOf(0)),
                rt.heard(listOf(Listen(null, "oncurrenttrackrated", "rated", 1))),
            )
            assertFalse(rt.tick())
        }
    }

    /** Minimal compiled MAKI script wiring rate4/rate9 clicks to setCurrentTrackRating and out.setText. */
    private fun ratingScriptBytecode(): ByteArray {
        val out = ByteArrayOutputStream()

        fun u8(v: Int) = out.write(v and 0xff)

        fun u16(v: Int) {
            out.write(v and 0xff)
            out.write((v ushr 8) and 0xff)
        }

        fun i32(v: Int) {
            val b =
                ByteBuffer
                    .allocate(4)
                    .order(ByteOrder.LITTLE_ENDIAN)
                    .putInt(v)
                    .array()
            out.write(b)
        }

        fun str(s: String) {
            val bytes = s.toByteArray(Charsets.ISO_8859_1)
            u16(bytes.size)
            out.write(bytes)
        }

        fun guid(hex: String) {
            val d1 = hex.substring(0, 8).toLong(16).toInt()
            val d2 = hex.substring(8, 12).toInt(16)
            val d3 = hex.substring(12, 16).toInt(16)
            i32(d1)
            u16(d2)
            u16(d3)
            for (i in 16 until 32 step 2) {
                u8(hex.substring(i, i + 2).toInt(16))
            }
        }

        fun method(
            classIdx: Int,
            name: String,
        ) {
            u16(classIdx)
            u16(0)
            str(name)
        }

        fun variable(
            typeOffset: Int,
            isObject: Boolean,
            u1: Int = 0,
            system: Boolean = false,
        ) {
            u8(typeOffset)
            u8(if (isObject) 1 else 0)
            u16(0)
            u16(u1)
            u16(0)
            u16(0)
            u16(0)
            u8(1)
            u8(if (system) 1 else 0)
        }

        val code = ByteArrayOutputStream()

        fun op(opcode: Int) = code.write(opcode and 0xff)

        fun opArg(
            opcode: Int,
            arg: Int,
        ) {
            code.write(opcode and 0xff)
            val b =
                ByteBuffer
                    .allocate(4)
                    .order(ByteOrder.LITTLE_ENDIAN)
                    .putInt(arg)
                    .array()
            code.write(b)
        }

        val push = 0x01
        val pop = 0x02
        val popTo = 0x03
        val call = 0x18
        val ret = 0x21
        val add = 0x40

        // onScriptLoaded (offset 0)
        val offLoaded = code.size()
        opArg(push, 0)
        opArg(call, 1)
        opArg(popTo, 1)
        opArg(push, 1)
        opArg(push, 5)
        opArg(call, 2)
        opArg(popTo, 2)
        opArg(push, 1)
        opArg(push, 6)
        opArg(call, 2)
        opArg(popTo, 3)
        opArg(push, 1)
        opArg(push, 7)
        opArg(call, 2)
        opArg(popTo, 4)
        opArg(push, 4)
        opArg(push, 0)
        opArg(push, 0)
        opArg(call, 5)
        opArg(call, 7)
        opArg(call, 8)
        op(pop)
        op(ret)

        // btn4.onLeftClick
        val offBtn4 = code.size()
        opArg(push, 0)
        opArg(push, 9)
        opArg(call, 4)
        op(pop)
        op(ret)

        // btn9.onLeftClick
        val offBtn9 = code.size()
        opArg(push, 0)
        opArg(push, 10)
        opArg(call, 4)
        op(pop)
        op(ret)

        // System.onCurrentTrackRated(int r)
        val offRated = code.size()
        opArg(popTo, 11)
        opArg(push, 4)
        opArg(push, 0)
        opArg(push, 11)
        opArg(call, 7)
        opArg(push, 8)
        op(add)
        opArg(push, 0)
        opArg(push, 0)
        opArg(call, 5)
        opArg(call, 7)
        op(add)
        opArg(call, 8)
        op(pop)
        op(ret)

        out.write('F'.code)
        out.write('G'.code)
        u16(1027)
        i32(23)

        // Classes
        i32(4)
        guid("d6f50f6493fa49b793f1ba66efae3e98") // 0: System
        guid("45be95e520724191935cbb5ff9f117fd") // 1: Group
        guid("698eddcd8f1e4fec9b12f944f909ff45") // 2: Button
        guid("efaa8672310e41fab7dc85a9525bcb4b") // 3: Text

        // Methods
        i32(9)
        method(0, "onscriptloaded") // 0
        method(0, "getscriptgroup") // 1
        method(1, "getobject") // 2
        method(2, "onleftclick") // 3
        method(0, "setcurrenttrackrating") // 4
        method(0, "getcurrenttrackrating") // 5
        method(0, "oncurrenttrackrated") // 6
        method(0, "integertostring") // 7
        method(3, "settext") // 8

        // Variables
        i32(12)
        variable(0, isObject = true, system = true) // 0: System
        variable(1, isObject = true) // 1: Group
        variable(2, isObject = true) // 2: btn4
        variable(3, isObject = true) // 3: btn9
        variable(3, isObject = true) // 4: out
        variable(6, isObject = false) // 5: "rate4"
        variable(6, isObject = false) // 6: "rate9"
        variable(6, isObject = false) // 7: "out"
        variable(6, isObject = false) // 8: ":"
        variable(2, isObject = false, u1 = 4) // 9: 4
        variable(2, isObject = false, u1 = 9) // 10: 9
        variable(2, isObject = false, u1 = 0) // 11: r

        // Constants
        i32(4)
        i32(5)
        str("rate4")
        i32(6)
        str("rate9")
        i32(7)
        str("out")
        i32(8)
        str(":")

        // Bindings
        i32(4)
        i32(0)
        i32(0)
        i32(offLoaded)
        i32(2)
        i32(3)
        i32(offBtn4)
        i32(3)
        i32(3)
        i32(offBtn9)
        i32(0)
        i32(6)
        i32(offRated)

        // Code
        val codeBytes = code.toByteArray()
        i32(codeBytes.size)
        out.write(codeBytes)

        return out.toByteArray()
    }
}
