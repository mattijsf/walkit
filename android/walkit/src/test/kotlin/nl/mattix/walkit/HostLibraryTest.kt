// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.walkit

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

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
}
