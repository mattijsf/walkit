# Changelog

## [1.3.1](https://github.com/mattijsf/walkit/compare/v1.3.0...v1.3.1) (2026-12-18)


### Bug Fixes

* **playground:** emit Winamp-compatible MAKI imports and returns ([#62](https://github.com/mattijsf/walkit/issues/62)) ([99ead29](https://github.com/mattijsf/walkit/commit/99ead29a532e64283137c133cc7dc67295d084d2))


### Performance Improvements

* **runtime:** reduce allocations in MAKI calls and draw list construction ([#61](https://github.com/mattijsf/walkit/issues/61)) ([2579cd6](https://github.com/mattijsf/walkit/commit/2579cd6fe4f0a54752f4ee4426731261516a2500))

## [1.3.0](https://github.com/mattijsf/walkit/compare/v1.2.0...v1.3.0) (2026-12-15)


### Features

* support track ratings in Player, MAKI runtime, and Android JNI ([07f6076](https://github.com/mattijsf/walkit/commit/07f60760a974c1d0f798c3f3f8aba75b9b85e8e6))


### Bug Fixes

* **skins:** balance transport icons and classic skin element alignment ([#60](https://github.com/mattijsf/walkit/issues/60)) ([77817cb](https://github.com/mattijsf/walkit/commit/77817cbd41e18fa4273a467bbeccdd6b534f0d70))

## [1.2.0](https://github.com/mattijsf/walkit/compare/v1.1.0...v1.2.0) (2026-12-13)


### Features

* add walkit-studio workbench, schema-driven skinning docs, and brand icons ([#53](https://github.com/mattijsf/walkit/issues/53)) ([25ea5a1](https://github.com/mattijsf/walkit/commit/25ea5a1fccac1deeaeed627f1060a1e951e9199f))

## [1.1.0](https://github.com/mattijsf/walkit/compare/v1.0.0...v1.1.0) (2026-12-11)


### Features

* support [@2x](https://github.com/2x) bitmaps and cache web picture canvases ([#51](https://github.com/mattijsf/walkit/issues/51)) ([aeb95a1](https://github.com/mattijsf/walkit/commit/aeb95a1a66463de1024f0ee7669b26cfc2268942))

## [1.0.0](https://github.com/mattijsf/walkit/compare/v0.10.7...v1.0.0) (2026-12-11)


### Features

* add MAKI window, region, layout, wheel and key APIs ([2ebc731](https://github.com/mattijsf/walkit/commit/2ebc731da18c54c5324c49da148ecf37a8dd1d94))
* add window_content slot info for holders, buckets and browsers ([1436736](https://github.com/mattijsf/walkit/commit/143673685419bef71f3632ab7f2582e9e2712fa3))
* **android:** expose openDynamicWindow, closeWindowById and windowContentRect ([1f86c20](https://github.com/mattijsf/walkit/commit/1f86c20f8f436fdddd8f986514166af8570e17fc))
* **classic:** add windowholders for library/video and dynamic gen template ([526a571](https://github.com/mattijsf/walkit/commit/526a57128dffe8c3b7f8ed86f22df4ce0c4e420f))
* **demo:** add Home button to embedded browser address bar ([c882fa6](https://github.com/mattijsf/walkit/commit/c882fa6174122d4603b8a1078f3b4572f904f467))
* **examples:** add toggleable debug event drawer to web demo ([17c753c](https://github.com/mattijsf/walkit/commit/17c753c9cb492fb4d6c30e933e170cf470094941))
* **examples:** auto-detect, persist, and reload Wasabi base in web demo ([3038fb2](https://github.com/mattijsf/walkit/commit/3038fb2c6a20c5c5353e12f799717d5c6837023e))
* **examples:** draw animated SMPTE color-bar test signal on video surface ([fba4b51](https://github.com/mattijsf/walkit/commit/fba4b5171547f16d7041bf99193522bffb90c3f4))
* **examples:** render embedded iframe browser with address bar for browser slots ([cb593dd](https://github.com/mattijsf/walkit/commit/cb593dd3b95592808250dd14a2b7b4ea287e5fe4))
* expose skin palette colors, multi-slot window_contents, and demo overlays ([c824410](https://github.com/mattijsf/walkit/commit/c8244101894c09d7d0f3f42a57e91ef29cd978ea))
* support dynamic containers via newDynamicContainer and hold=[@all](https://github.com/all)@ templates ([959dc5d](https://github.com/mattijsf/walkit/commit/959dc5dbfd1e3e016ff27d93c4dd1e26fcb098d5))
* support track album art and web player tags/decoder metadata ([326bdce](https://github.com/mattijsf/walkit/commit/326bdcedf008e0e598e11bd263e09a3194319901))
* **web:** expose skin options and color themes and wire Options menu in demo ([501f61d](https://github.com/mattijsf/walkit/commit/501f61d8972fea80727fc08b6a50cc37620ef2bf))
* **web:** expose structured chooseFromMenu and add popup menu in demo ([c678d82](https://github.com/mattijsf/walkit/commit/c678d82e266754f0a5267fa8316f059855b97ada))
* **web:** support sibling skins in embed.mjs and demo ([ee54029](https://github.com/mattijsf/walkit/commit/ee54029d420e0cb6a1b92284551815cf7410718a))


### Bug Fixes

* answer isinvalid, isloading and refresh on AlbumArtLayer ([2a28226](https://github.com/mattijsf/walkit/commit/2a2822689088128f2177c16db520608a005ecf69))
* **examples:** keep startup-resized windows inside stage bounds ([ae967f2](https://github.com/mattijsf/walkit/commit/ae967f2433a7e875ddcf1b3b157458905a688098))
* **examples:** match Winamp 3 container ids case-insensitively in Thinger buttons ([3394cba](https://github.com/mattijsf/walkit/commit/3394cba33213eb97d187be39eb92fdf212df6fc5))
* keep titlebar drags from hitting occluded top resize grips and stabilize demo overlay DOM ([1b644da](https://github.com/mattijsf/walkit/commit/1b644da9e945fbb7e8351a5e8dba0da0a3cc0259))
* let TOGGLE open skin containers unless host claims window via window_open ([fd17bd8](https://github.com/mattijsf/walkit/commit/fd17bd8a070c7099a7a9947dc45b9bfafd2c51cc))
* pass stage viewport and haveLibrary before load, support Winamp:Browser, avoid top-left resize jump ([4f3ef51](https://github.com/mattijsf/walkit/commit/4f3ef51b70d5f871ee39156560d23d0738677126))
* **walkit:** handle scrollbar arrows, track, and thumb on modern lists ([d951985](https://github.com/mattijsf/walkit/commit/d9519858cfd491169f936731164d71499155bd91))
* **walkit:** shape grid sysregions, clear faded windows, and keep script layout sizes ([598e481](https://github.com/mattijsf/walkit/commit/598e481f52d5ca2578a754439febe4e319d6893e))
* **walkit:** size componentbucket entries to first slot and ceil web text width ([bd52a3d](https://github.com/mattijsf/walkit/commit/bd52a3d2e4fa9a5d6248d3b698af19d7b27dd3a6))
* **web:** read GDI line metrics from font bytes for default font ([8168018](https://github.com/mattijsf/walkit/commit/8168018c62113169eb994cd49c9764d1d0c73ad6))


### Documentation

* update Rust guide and release notes for walkit 1.0 ([26d6544](https://github.com/mattijsf/walkit/commit/26d6544f7bc188e6b1b3fcf4623d73e67bab9609))

## [0.10.7](https://github.com/mattijsf/walkit/compare/v0.10.6...v0.10.7) (2026-11-28)


### Features

* hosts ask which windows changed and draw only those ([d91718e](https://github.com/mattijsf/walkit/commit/d91718e3b0e62f16e7ebe85287b57a40dda6d30b))
* players number their playlist, read once per change ([1c5171b](https://github.com/mattijsf/walkit/commit/1c5171b473fcafcd2ceba1365aa019bdab609c38))


### Bug Fixes

* a seek bar following the song redraws its own window only ([ddf9971](https://github.com/mattijsf/walkit/commit/ddf99713e32ad5abb2cf211e946f4c2baf5c54d4))
* classic gen windows show their resize grip ([abdd912](https://github.com/mattijsf/walkit/commit/abdd91237817fd5b65520f7b31805564ca7a204c))

## [0.10.6](https://github.com/mattijsf/walkit/compare/v0.10.5...v0.10.6) (2026-11-28)


### Features

* **examples:** modern equalizer presets and band levels ([#42](https://github.com/mattijsf/walkit/issues/42)) ([6daeda3](https://github.com/mattijsf/walkit/commit/6daeda3d7672ed33d473daaad354cd64c0594280))


### Bug Fixes

* **classic:** pressed look for EQ shade, playlist and shade bar buttons ([#41](https://github.com/mattijsf/walkit/issues/41)) ([2644043](https://github.com/mattijsf/walkit/commit/2644043a6e525c65a92678ec496155deadc4d065))
* **examples:** classic title lines and button art match Winamp ([#40](https://github.com/mattijsf/walkit/issues/40)) ([e3e9da3](https://github.com/mattijsf/walkit/commit/e3e9da34cbd060dda80ad0b679d08575a6fd0e63))

## [0.10.5](https://github.com/mattijsf/walkit/compare/v0.10.4...v0.10.5) (2026-11-27)


### Features

* `focus_window`, classic playlist row into view, modern playlist scrolling ([#26](https://github.com/mattijsf/walkit/issues/26)) ([a2205ad](https://github.com/mattijsf/walkit/commit/a2205ad96a072fe5bd28b1e804bd1badcfb14ea9))
* `scroll_at` scrolls the list under the mouse wheel ([#27](https://github.com/mattijsf/walkit/issues/27)) ([c57a36d](https://github.com/mattijsf/walkit/commit/c57a36de3235cfaa32e74e093235891fba8a6716))
* add tooltips with Winamp's timing ([#35](https://github.com/mattijsf/walkit/issues/35)) ([579197e](https://github.com/mattijsf/walkit/commit/579197eec87a2fefa1eba1bd92832bc28f1f42b9))
* configurable snap reach for EQ and balance sliders ([#30](https://github.com/mattijsf/walkit/issues/30)) ([ca1cc08](https://github.com/mattijsf/walkit/commit/ca1cc08bfa05b2f31eabc1d9eeb97728210b4b12))
* draggable frame dividers and `pointer_shape_at` for cursors ([#28](https://github.com/mattijsf/walkit/issues/28)) ([02438dc](https://github.com/mattijsf/walkit/commit/02438dc5a49b171a31f4739c0d3fed85eac01dff))
* **examples:** modern skin adds equalizer, visualizer and library windows ([#39](https://github.com/mattijsf/walkit/issues/39)) ([625ace3](https://github.com/mattijsf/walkit/commit/625ace348c90ea73773e1efc11a7c16cc2e84138))
* modern playlist scrolls to a row and follows the current song ([#32](https://github.com/mattijsf/walkit/issues/32)) ([992e947](https://github.com/mattijsf/walkit/commit/992e947b98ec0a4470a068515b60c0668b2d6eed))
* mouse hover and inactive windows on app focus loss ([#34](https://github.com/mattijsf/walkit/issues/34)) ([5196f5c](https://github.com/mattijsf/walkit/commit/5196f5cc4a87aa892ccf255cf739fab554d7a66c))
* persist frame divider positions ([#31](https://github.com/mattijsf/walkit/issues/31)) ([bcb3ae4](https://github.com/mattijsf/walkit/commit/bcb3ae4179ea403fb0e327e815c25a5541ca246b))
* playlist keyboard focus and modern playlist multi-select ([#33](https://github.com/mattijsf/walkit/issues/33)) ([746add6](https://github.com/mattijsf/walkit/commit/746add65c748b96b631a2f9f7990288b74204af9))


### Bug Fixes

* debug assertion in the classic analyzer during playback ([#24](https://github.com/mattijsf/walkit/issues/24)) ([0abaad2](https://github.com/mattijsf/walkit/commit/0abaad24e8c5e9162a2928bfb43633bb73159c15))
* **examples:** classic skin frames the visualizer and library windows ([#38](https://github.com/mattijsf/walkit/issues/38)) ([07c533b](https://github.com/mattijsf/walkit/commit/07c533bbfc956ffd39a592a9755c49b5f6517692))
* playlist frame and scrollbar match Winamp on older skins ([#37](https://github.com/mattijsf/walkit/issues/37)) ([4ac65ef](https://github.com/mattijsf/walkit/commit/4ac65efefa83d0d5d00b8ffc5baa9932f99dcfee))

## [0.10.4](https://github.com/mattijsf/walkit/compare/v0.10.3...v0.10.4) (2026-11-13)


### Features

* walkit::info reads what a skin says about itself ([#21](https://github.com/mattijsf/walkit/issues/21)) ([414fc2a](https://github.com/mattijsf/walkit/commit/414fc2a2a1905c73376ffd3b4f8f9f2b4c12a65b))

## [0.10.3](https://github.com/mattijsf/walkit/compare/v0.10.2...v0.10.3) (2026-11-12)


### Features

* SkinRuntime::unknown_objects lists the undefined tags in the windows on screen ([#19](https://github.com/mattijsf/walkit/issues/19)) ([7b502b6](https://github.com/mattijsf/walkit/commit/7b502b6cb5b9488f8a3941034c3f6d3a0293dd39))

## [0.10.2](https://github.com/mattijsf/walkit/compare/v0.10.1...v0.10.2) (2026-11-12)


### Miscellaneous Chores

* release 0.10.2 ([5641634](https://github.com/mattijsf/walkit/commit/564163411b8a461826386e8b5a7884de66e21245))

## [0.10.1](https://github.com/mattijsf/walkit/compare/v0.10.0...v0.10.1) (2026-11-12)


### Miscellaneous Chores

* release 0.10.1 ([6ca5f47](https://github.com/mattijsf/walkit/commit/6ca5f47158702b541fee4bf461a6a5233468748e))
