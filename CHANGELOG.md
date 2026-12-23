# [1.34.0](https://github.com/huulanka/roastmcp/compare/v1.33.0...v1.34.0) (2026-12-23)


### Bug Fixes

* first crack's recipe steps take the place of the clock's ([#86](https://github.com/huulanka/roastmcp/issues/86)) ([b6eb1d1](https://github.com/huulanka/roastmcp/commit/b6eb1d188e07c12688b839edb33debbbb5454ff5))
* releases carry the installers and the Homebrew cask installs ([#87](https://github.com/huulanka/roastmcp/issues/87)) ([cfd3059](https://github.com/huulanka/roastmcp/commit/cfd30593add116ca529225d322a2700d4b391120))
* the bean cooling no longer cools the drum in the simulator ([#92](https://github.com/huulanka/roastmcp/issues/92)) ([07cdba6](https://github.com/huulanka/roastmcp/commit/07cdba6e11fc4dc3689a621be2188c1adfafa0a2))
* the emergency stop stays in view while an AI has control ([#93](https://github.com/huulanka/roastmcp/issues/93)) ([141bab4](https://github.com/huulanka/roastmcp/commit/141bab4c34bfff11226feccc32e936ba0c7d3de0))


### Features

* a demo mode with invented coffees and roasts ([#95](https://github.com/huulanka/roastmcp/issues/95)) ([9b78c9e](https://github.com/huulanka/roastmcp/commit/9b78c9e8b42a9881bf10971fe58431888af84f46))
* a heard crack asks the person before anything follows ([#89](https://github.com/huulanka/roastmcp/issues/89)) ([eee2e6d](https://github.com/huulanka/roastmcp/commit/eee2e6d57a57c383d6de32c7d0c7d9ee9b73f7dc))
* the digital twin learns from your roasts, and shows how well ([#94](https://github.com/huulanka/roastmcp/issues/94)) ([e581fba](https://github.com/huulanka/roastmcp/commit/e581fbac227ee230da16398046150c55f48505b7))

# [1.33.0](https://github.com/huulanka/roastmcp/compare/v1.32.1...v1.33.0) (2026-12-12)


### Features

* a dashboard with key figures and charts of the roasts ([#80](https://github.com/huulanka/roastmcp/issues/80)) ([bf4d4bf](https://github.com/huulanka/roastmcp/commit/bf4d4bfee0cd842818cd5cf3abadff44ed20dde3))

## [1.32.1](https://github.com/huulanka/roastmcp/compare/v1.32.0...v1.32.1) (2026-12-12)


### Bug Fixes

* the autopilot guards against a crash of the rate of rise after first crack and warns at CHARGE without it ([#79](https://github.com/huulanka/roastmcp/issues/79)) ([bd5e199](https://github.com/huulanka/roastmcp/commit/bd5e1992a591aadf041fc0c7c484f30132d8029a))

# [1.32.0](https://github.com/huulanka/roastmcp/compare/v1.31.3...v1.32.0) (2026-12-12)


### Features

* an autopilot switch in the start dialog and the Archive screen renamed to Roasts ([#76](https://github.com/huulanka/roastmcp/issues/76)) ([1eefbc0](https://github.com/huulanka/roastmcp/commit/1eefbc00d0f29aaedd911483d8bbb370d0cb590b))

## [1.31.3](https://github.com/huulanka/roastmcp/compare/v1.31.2...v1.31.3) (2026-11-29)


### Bug Fixes

* the bean cooling no longer starts at CHARGE, and DROP turns the air up ([#68](https://github.com/huulanka/roastmcp/issues/68)) ([0c9471a](https://github.com/huulanka/roastmcp/commit/0c9471aeb9cabf5d2742ec4e832d6e91c5472f2b))

## [1.31.2](https://github.com/huulanka/roastmcp/compare/v1.31.1...v1.31.2) (2026-11-29)


### Bug Fixes

* first crack is heard only from 175 °C, not from the pops of loading the beans ([#67](https://github.com/huulanka/roastmcp/issues/67)) ([9781354](https://github.com/huulanka/roastmcp/commit/97813547664ef9872b7bdb439e604634ba5b70da))

## [1.31.1](https://github.com/huulanka/roastmcp/compare/v1.31.0...v1.31.1) (2026-11-28)


### Bug Fixes

* the roaster's values are checked, and a missed presence confirmation never ends a roast ([#65](https://github.com/huulanka/roastmcp/issues/65)) ([5af3b86](https://github.com/huulanka/roastmcp/commit/5af3b8609c74c25ce5da8cc4fe7cc231d5570c9e))

# [1.31.0](https://github.com/huulanka/roastmcp/compare/v1.30.0...v1.31.0) (2026-11-18)


### Bug Fixes

* the microphone hears first crack only from three minutes after CHARGE, and no stale end ([#60](https://github.com/huulanka/roastmcp/issues/60)) ([8bc6403](https://github.com/huulanka/roastmcp/commit/8bc64039bdf46b379e652e9f945e633812b70413))
* the preheat keeps holding after a recording starts, and a hand ends an armed autopilot ([#57](https://github.com/huulanka/roastmcp/issues/57)) ([1b01c54](https://github.com/huulanka/roastmcp/commit/1b01c544b306b108e2436e2eae7fc259acf28e4a))


### Features

* a detected CHARGE must look like beans, and a runaway roast loses its automation ([#59](https://github.com/huulanka/roastmcp/issues/59)) ([2910417](https://github.com/huulanka/roastmcp/commit/2910417e8f179f69ce7e5dc5951e2cf697c1b300))
* first crack is expected from marked cracks, and the plan says which drop target wins ([#61](https://github.com/huulanka/roastmcp/issues/61)) ([316e594](https://github.com/huulanka/roastmcp/commit/316e594967bdc335fb15e810c53a687a2299f439))
* the trim ignores stray readings, keeps out of the development and gives corrections back ([#58](https://github.com/huulanka/roastmcp/issues/58)) ([e0d8534](https://github.com/huulanka/roastmcp/commit/e0d8534b3a8877c4780b01bf113b52fa869e1f07))
* without a first crack mark the recipe asks, then runs from where it was expected ([#62](https://github.com/huulanka/roastmcp/issues/62)) ([92769e9](https://github.com/huulanka/roastmcp/commit/92769e9f6b7cfe7e19a7c48904c136d0e4a49f81))

# [1.30.0](https://github.com/huulanka/roastmcp/compare/v1.29.0...v1.30.0) (2026-11-14)


### Features

* train a small crack model that decides first crack once it hits the marks better ([#53](https://github.com/huulanka/roastmcp/issues/53)) ([570c599](https://github.com/huulanka/roastmcp/commit/570c599bff4591de1728485373e792048426e5e9))

# [1.29.0](https://github.com/huulanka/roastmcp/compare/v1.28.0...v1.29.0) (2026-11-14)


### Features

* keep a roast's sound on request, learn the fan, and evaluate and mix crack sound ([#52](https://github.com/huulanka/roastmcp/issues/52)) ([2b87302](https://github.com/huulanka/roastmcp/commit/2b8730235f6c9e6a53afd17444599853b642c5c8))

# [1.28.0](https://github.com/huulanka/roastmcp/compare/v1.27.0...v1.28.0) (2026-11-14)


### Features

* the app shows what the microphone hears, with pops, undo and a sound view ([#51](https://github.com/huulanka/roastmcp/issues/51)) ([4aa1a66](https://github.com/huulanka/roastmcp/commit/4aa1a6639f9408307bf7616810dbf419323a9e58))

# [1.27.0](https://github.com/huulanka/roastmcp/compare/v1.26.0...v1.27.0) (2026-11-14)


### Features

* the daemon listens during a roast and marks heard first and second crack ([#50](https://github.com/huulanka/roastmcp/issues/50)) ([f986132](https://github.com/huulanka/roastmcp/commit/f9861320c4a790460ce865220700644944c36106))

# [1.26.0](https://github.com/huulanka/roastmcp/compare/v1.25.0...v1.26.0) (2026-11-14)


### Features

* hear crack pops in sound, tell first and second crack, and analyze recordings ([#49](https://github.com/huulanka/roastmcp/issues/49)) ([040e42f](https://github.com/huulanka/roastmcp/commit/040e42f140b497c79619e1c9141d9d130fc5b747)), closes [hi#band](https://github.com/hi/issues/band)

# [1.25.0](https://github.com/huulanka/roastmcp/compare/v1.24.0...v1.25.0) (2026-11-14)


### Features

* expect first crack where earlier roasts of the lot cracked, and ADR 0021 ([#48](https://github.com/huulanka/roastmcp/issues/48)) ([123dab9](https://github.com/huulanka/roastmcp/commit/123dab9c2d636f6b39191a29c138fa05d335c728))

# [1.24.0](https://github.com/huulanka/roastmcp/compare/v1.23.0...v1.24.0) (2026-11-14)


### Features

* experiments in the profiles tab, with their roasts, tastings and result ([#47](https://github.com/huulanka/roastmcp/issues/47)) ([a66848b](https://github.com/huulanka/roastmcp/commit/a66848bdf34c300d5f2df0822727746d56cadf08))

# [1.23.0](https://github.com/huulanka/roastmcp/compare/v1.22.0...v1.23.0) (2026-11-14)


### Features

* plan from the best tasted roast, keep a note for the next roast and translate alarms ([#46](https://github.com/huulanka/roastmcp/issues/46)) ([5e328a0](https://github.com/huulanka/roastmcp/commit/5e328a0343dd5bdea7ae0bf207a44a0fe32892ad))

# [1.22.0](https://github.com/huulanka/roastmcp/compare/v1.21.0...v1.22.0) (2026-11-14)


### Features

* the archive shows rest and tastings and compares roasts on first crack ([#45](https://github.com/huulanka/roastmcp/issues/45)) ([9fdc7a9](https://github.com/huulanka/roastmcp/commit/9fdc7a915cd3d4832ca5c939ed66df0dfa6d71e7))

# [1.21.0](https://github.com/huulanka/roastmcp/compare/v1.20.0...v1.21.0) (2026-11-14)


### Features

* a Care tab for maintenance and a check page before every roast in the app ([#44](https://github.com/huulanka/roastmcp/issues/44)) ([ddf288d](https://github.com/huulanka/roastmcp/commit/ddf288d03606a297b5dee063d0363afcad19bdbd))

# [1.20.0](https://github.com/huulanka/roastmcp/compare/v1.19.0...v1.20.0) (2026-11-13)


### Features

* compare roasts on first crack, consistency per lot and experiments for AI clients ([#42](https://github.com/huulanka/roastmcp/issues/42)) ([b3b8098](https://github.com/huulanka/roastmcp/commit/b3b8098bb20c830680aa3a15b1aa4d50d9674d86))
* cuppings, rest windows, maintenance log and a pre-roast checklist for AI clients ([#43](https://github.com/huulanka/roastmcp/issues/43)) ([415a758](https://github.com/huulanka/roastmcp/commit/415a758f323aa8a5550614e258d8e184dcb43906))

# [1.19.0](https://github.com/huulanka/roastmcp/compare/v1.18.0...v1.19.0) (2026-11-13)


### Features

* the autopilot runs a profile's recipe and keeps the roast on its curve (ADR 0020) ([#41](https://github.com/huulanka/roastmcp/issues/41)) ([25e8112](https://github.com/huulanka/roastmcp/commit/25e8112f185c077a5454b6d17827225878007b7a))

# [1.18.0](https://github.com/huulanka/roastmcp/compare/v1.17.0...v1.18.0) (2026-11-10)


### Features

* roasts, inventory and profiles live in a SQLite database with checked backups (ADR 0003) ([#40](https://github.com/huulanka/roastmcp/issues/40)) ([4251482](https://github.com/huulanka/roastmcp/commit/4251482f5400f5769ea14eadf662c7e0358fecc1))

# [1.17.0](https://github.com/huulanka/roastmcp/compare/v1.16.0...v1.17.0) (2026-11-10)


### Features

* the archive compares two roasts, takes the roast colour and imports .alog files ([#39](https://github.com/huulanka/roastmcp/issues/39)) ([52f3df3](https://github.com/huulanka/roastmcp/commit/52f3df36d0e515ee33934687136cbbf67ec7e90f))

# [1.16.0](https://github.com/huulanka/roastmcp/compare/v1.15.0...v1.16.0) (2026-11-09)


### Features

* the AI takes over before CHARGE and the daemon runs the recipe (ADR 0019) ([#38](https://github.com/huulanka/roastmcp/issues/38)) ([2af48d6](https://github.com/huulanka/roastmcp/commit/2af48d62539f75a8001fd01609accaa73daa0c3e))

# [1.15.0](https://github.com/huulanka/roastmcp/compare/v1.14.0...v1.15.0) (2026-11-09)


### Features

* an AI can write profiles and follow their recipe, and the preheat runs at the roast's start air with a presence gong (ADR 0018) ([#35](https://github.com/huulanka/roastmcp/issues/35)) ([4d71369](https://github.com/huulanka/roastmcp/commit/4d71369695b5655a20484374f3ee2befe30bbbbe))
* the burner goes off and the cooling on at DROP, the AI sets filter and cooling ([#36](https://github.com/huulanka/roastmcp/issues/36)) ([3174c72](https://github.com/huulanka/roastmcp/commit/3174c72b20247b4bee20715caca9dd7b1817ed69))

# [1.14.0](https://github.com/huulanka/roastmcp/compare/v1.13.1...v1.14.0) (2026-11-09)


### Features

* a profile designer, and profiles as the plan with recipe cues ([#33](https://github.com/huulanka/roastmcp/issues/33)) ([eedb130](https://github.com/huulanka/roastmcp/commit/eedb13039451606fdc358888858e8429904a6986))

## [1.13.1](https://github.com/huulanka/roastmcp/compare/v1.13.0...v1.13.1) (2026-11-09)


### Bug Fixes

* **app:** following the curve tracks the live value, not the reference's end ([#32](https://github.com/huulanka/roastmcp/issues/32)) ([ebc8d5e](https://github.com/huulanka/roastmcp/commit/ebc8d5e2ef0f5775c538dc7c4fbec71c41bf7791))

# [1.13.0](https://github.com/huulanka/roastmcp/compare/v1.12.0...v1.13.0) (2026-11-09)


### Features

* **app:** a tidier roast screen, and a curve that can follow and zoom ([#31](https://github.com/huulanka/roastmcp/issues/31)) ([b0afb90](https://github.com/huulanka/roastmcp/commit/b0afb90389c356ab55a9d8c564c564e6236dbc9e))

# [1.12.0](https://github.com/huulanka/roastmcp/compare/v1.11.0...v1.12.0) (2026-11-09)


### Features

* batch numbers per bean, and deleting roasts from the archive ([#30](https://github.com/huulanka/roastmcp/issues/30)) ([9f6167d](https://github.com/huulanka/roastmcp/commit/9f6167d4e6c1c98a497d7cfa6c2deb0c2dcb9275))

# [1.11.0](https://github.com/huulanka/roastmcp/compare/v1.10.0...v1.11.0) (2026-11-09)


### Features

* preheat by step, wait and learn, instead of constant adjusting ([#29](https://github.com/huulanka/roastmcp/issues/29)) ([08ee147](https://github.com/huulanka/roastmcp/commit/08ee14711e9ca433c6ad7377f543336ff6397ad9))

# [1.10.0](https://github.com/huulanka/roastmcp/compare/v1.9.1...v1.10.0) (2026-11-09)


### Features

* **app:** the roast curve runs from CHARGE to DROP, with the whole rate of rise ([#28](https://github.com/huulanka/roastmcp/issues/28)) ([4f95223](https://github.com/huulanka/roastmcp/commit/4f95223d960fc92a69bec6e5d94fdfe40908c54a))

## [1.9.1](https://github.com/huulanka/roastmcp/compare/v1.9.0...v1.9.1) (2026-11-09)


### Bug Fixes

* **daemon:** revalidate the app page so an update never shows the old UI ([#27](https://github.com/huulanka/roastmcp/issues/27)) ([e3ca3a7](https://github.com/huulanka/roastmcp/commit/e3ca3a7b3591762025118fc00e69b8a703041ad1))

# [1.9.0](https://github.com/huulanka/roastmcp/compare/v1.8.0...v1.9.0) (2026-11-09)


### Features

* **app:** green coffee inventory as its own tab, with a purchase wizard ([#26](https://github.com/huulanka/roastmcp/issues/26)) ([95fbb29](https://github.com/huulanka/roastmcp/commit/95fbb2905ba5cd2561821414bbb933986184759c))

# [1.8.0](https://github.com/huulanka/roastmcp/compare/v1.7.0...v1.8.0) (2026-11-09)


### Features

* **app:** start a roast with the bean from the inventory, a goal and a plan ([#25](https://github.com/huulanka/roastmcp/issues/25)) ([7f78213](https://github.com/huulanka/roastmcp/commit/7f78213e540c6e579037704791d2b3c38fd204d0))

# [1.7.0](https://github.com/huulanka/roastmcp/compare/v1.6.0...v1.7.0) (2026-11-09)


### Features

* record green coffee lots with the details of an offer sheet ([#24](https://github.com/huulanka/roastmcp/issues/24)) ([9fbdce0](https://github.com/huulanka/roastmcp/commit/9fbdce0491bed02e9e4fb0b9254e263348d3d776))

# [1.6.0](https://github.com/huulanka/roastmcp/compare/v1.5.0...v1.6.0) (2026-11-09)


### Features

* green coffee inventory and roast plan in the daemon and over MCP ([#23](https://github.com/huulanka/roastmcp/issues/23)) ([2ac1f56](https://github.com/huulanka/roastmcp/commit/2ac1f565c0987376c14d5274d73a13cebbfa00b0))

# [1.5.0](https://github.com/huulanka/roastmcp/compare/v1.4.0...v1.5.0) (2026-11-09)


### Features

* detect DROP from the bean temperature, like Artisan's auto DROP ([#22](https://github.com/huulanka/roastmcp/issues/22)) ([6070181](https://github.com/huulanka/roastmcp/commit/60701818ed4cb01f81624cb40dcb294416b7390a))

# [1.4.0](https://github.com/huulanka/roastmcp/compare/v1.3.0...v1.4.0) (2026-11-09)


### Features

* compute the rate of rise over 20 s, like Artisan ([#21](https://github.com/huulanka/roastmcp/issues/21)) ([ab05fcb](https://github.com/huulanka/roastmcp/commit/ab05fcbfdacbb4b0e1ed20eaad8497b0122a7ec8))

# [1.3.0](https://github.com/huulanka/roastmcp/compare/v1.2.0...v1.3.0) (2026-11-08)


### Features

* connect Bluetooth roasters directly over RFCOMM on macOS ([#20](https://github.com/huulanka/roastmcp/issues/20)) ([6c9c2ea](https://github.com/huulanka/roastmcp/commit/6c9c2eaec3b26bd3d345b5aaaa819d01faaf9361))

# [1.2.0](https://github.com/huulanka/roastmcp/compare/v1.1.0...v1.2.0) (2026-11-08)


### Features

* show the drum in rpm and stop false "limited" toasts ([#19](https://github.com/huulanka/roastmcp/issues/19)) ([e0f7c25](https://github.com/huulanka/roastmcp/commit/e0f7c2533cd65f17dc53e47ee5129d09d7e8bd45))

# [1.1.0](https://github.com/huulanka/roastmcp/compare/v1.0.1...v1.1.0) (2026-11-08)


### Features

* **app:** offer "I'm at the roaster" when an AI asks for control ([#17](https://github.com/huulanka/roastmcp/issues/17)) ([e51d668](https://github.com/huulanka/roastmcp/commit/e51d668f3bb43b9abe751fa6d59a5a535349181a))

## [1.0.1](https://github.com/huulanka/roastmcp/compare/v1.0.0...v1.0.1) (2026-11-08)


### Bug Fixes

* set the safe state on connect and keep reconnecting after a lost link ([#16](https://github.com/huulanka/roastmcp/issues/16)) ([495a26a](https://github.com/huulanka/roastmcp/commit/495a26af8497f9481eef32ea4fabbf8e8f317306))

# 1.0.0 (2026-11-08)


### Bug Fixes

* **daemon:** hide passed milestones; ending preheat by hand no longer reports the AI as paused ([96ac0ff](https://github.com/huulanka/roastmcp/commit/96ac0ff6b1bb81aa2d9797d2f4c2e314a8a1519c))
* **daemon:** report a silent roaster honestly, stop retrying after three silent attempts, trace wire lines, add Show Log menu ([53690c3](https://github.com/huulanka/roastmcp/commit/53690c3727db7f5754bef28e4af2ad9726163faa))
* **daemon:** warn when the heater runs idle and stop waiting for acknowledgements the Cubean+ never sends ([#8](https://github.com/huulanka/roastmcp/issues/8)) ([a91669b](https://github.com/huulanka/roastmcp/commit/a91669badcabacc17c3aafda7d5e25c8fa3a5231))
* **driver:** a port that cannot flush its input no longer breaks reading ([b156cf4](https://github.com/huulanka/roastmcp/commit/b156cf43c3ce1b85b3813f6ea5f3f3ea62e1cfbe))


### Features

* **app:** a web UI for live roasting and the archive ([879cda9](https://github.com/huulanka/roastmcp/commit/879cda98d6f3dc00c64e4480fcc05d4c908c7582))
* **app:** action list and stepped burner/air curves on the roast screen, with previous values and instant updates ([ed444db](https://github.com/huulanka/roastmcp/commit/ed444db800f2ceee2feb6cc5357586cff0dfc7d8))
* **app:** action list and stepped burner/air curves on the roast screen, with previous values and instant updates ([ba67e89](https://github.com/huulanka/roastmcp/commit/ba67e890538a53c7e9665e766982e564fab53bb9))
* **app:** ask for the roasted weight right after the drop ([#12](https://github.com/huulanka/roastmcp/issues/12)) ([1151302](https://github.com/huulanka/roastmcp/commit/115130256effeb4e4dfdf154742fdd971a2a0e51))
* **app:** calmer roast screen, drop saves the roast ([#10](https://github.com/huulanka/roastmcp/issues/10)) ([bf6d005](https://github.com/huulanka/roastmcp/commit/bf6d0050d51ff690cad07c9cb5c0859ece64a439))
* **app:** native desktop app that starts the daemon and adds a system-wide emergency stop ([81d9c34](https://github.com/huulanka/roastmcp/commit/81d9c347f27492a372f18d1b65c0cf6d9fe22567))
* **app:** roast screen redesign "Röstfarbe" with light and dark themes ([3a7fb12](https://github.com/huulanka/roastmcp/commit/3a7fb12488901eeadbe2c83192250d9ddfdaa793))
* **app:** the roast screen fits one window, with events right under the curve ([dc66e65](https://github.com/huulanka/roastmcp/commit/dc66e6502137c9e81da382e7c50043900c952bb4))
* **cli:** import Artisan .alog files into the archive ([88dd00f](https://github.com/huulanka/roastmcp/commit/88dd00ffd32f77788b69a45de4659906ede56a9d))
* **core:** green lots, profiles, experiments, cupping and maintenance as domain types ([0c4c5c6](https://github.com/huulanka/roastmcp/commit/0c4c5c62d0a9e082b3b250abecc89a884d4e37ad))
* **daemon:** preheat to a target temperature as a supervised autopilot ([c40c16c](https://github.com/huulanka/roastmcp/commit/c40c16c1bf0f2489bc2daca5ba348ba838f3a88c))
* **daemon:** reference curve and short-term projection for the live roast ([2e0ad9c](https://github.com/huulanka/roastmcp/commit/2e0ad9cda50834245af2c518da9cbca0bdf52130))
* **daemon:** roast with the simulator or a Cubean+ from the browser or an AI ([3bee165](https://github.com/huulanka/roastmcp/commit/3bee165d7715e976fcc9c3464cd1755628751196))
* **driver:** a TC4 driver for serial and Bluetooth machines, and a simulator ([dc1efda](https://github.com/huulanka/roastmcp/commit/dc1efda696780a565c4627dc92b2d32c356074a9))
* rate of rise, live event detection, machine profiles and the .alog format ([f2682a6](https://github.com/huulanka/roastmcp/commit/f2682a65447495c4f854c7fdbd96bd8efd243b78))
* **safety:** AI may cut heat and add air freely; only moves away from safe are bounded ([6569b89](https://github.com/huulanka/roastmcp/commit/6569b89c3a3c8b7eb775bc12ce61aafc9eaf5333))
* **safety:** the safety layer arbitrates every actuator command ([8baaa09](https://github.com/huulanka/roastmcp/commit/8baaa09a5a50a1b0dceb9ba8edcc5697484093a8))
