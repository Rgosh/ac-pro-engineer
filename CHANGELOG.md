# Changelog - RaceEngineer (Pro Engineer)

All notable changes to this project will be documented in this file.

## [v1.0.0] - unreleased

### Added

- **Automobilista 2**, driven at Interlagos and compared with the game's own
  screen: the car, the lap and its sectors, tyres, brakes, fuel, the pits and
  everybody around you. The game has to be told to share its data: Options,
  System, Shared Memory, "Project CARS 2". It publishes no wheel slip, and its
  setups are not read.
- **Assetto Corsa EVO**, driven through a race weekend at Paul Ricard and
  compared with the game's own screen: the car, the lap and whether it counts,
  tyre pressures and temperatures across the tread, brakes and pads, fuel, the
  pits and everybody around you. There is nothing to switch on in the game. It
  publishes no tyre wear and no sectors, and its setups are not read. The game is in early access and may change what it publishes.
- **Le Mans Ultimate**, driven through races against the game's own drivers: the
  car, the lap, its sectors and whether it counts, tyres across the tread and
  their wear, brakes, fuel, the pits and everybody around you. There is nothing
  to switch on in the game. Its setups are listed and never written.
- **iRacing**, from its published SDK and its own recordings. Nobody has driven
  with it here yet: its anti-cheat does not run on Linux. It measures its tyres
  only at a stop, and the advice about them stays silent on the move.
- **RaceRoom Racing Experience**, driven through a practice and a race at the
  Algarve and compared with the game's own screen: the car, the lap, its sectors
  and whether it counts, tyres across the tread, their wear and the load on
  each, brakes, fuel, the pits and everybody around you. There is nothing to
  switch on in the game. It publishes no wheel slip, and its setups are not read.
- **BeamNG.drive**, driven round Hirochi Raceway by the game's own driver, with
  both programs open beside it: the car and the circuit by name, laps, the map
  and the corners, pedals, tyre pressures, brakes, wheel slip and fuel. It needs
  one file of ours in the game's folder of protocols, which the launcher writes
  at a press. The first whole lap teaches it the road. It publishes no tyre
  wear, no sectors and no other cars, and its setups are not read.
- **Drafted readers for Forza Horizon 4 and 5 and DiRT Rally.**
  These send their telemetry over the network themselves, so on Linux they
  need no bridge. Tested on made-up packets only, and planned like the others.
- **The licences of everything built in** come with the archive and are printed
  by `--licences`. The libraries always asked for that and it was missing.
- **rFactor 2's setups are listed and compared**, in the words the game's own
  garage uses, with the circuit being driven first. They are only read:
  nothing is written into the game's folders.
- Cars of Le Mans Ultimate, Automobilista 2, iRacing and AC EVO are recognised
  by class, and so are karts, stock cars and dirt cars.
- **A whole session as a MoTeC log**, `.ld` and `.ldx`, split into laps: `M`
  on the ANALYSIS tab. Not yet opened in i2 by anybody here.
- **`--import-ibt FILE`** reads the laps out of an iRacing recording without
  the game, and says which were left out and why. Tested on made-up
  recordings only.
- **The cars around you**: the gap to each ahead and behind and whether it is
  closing, in rFactor 2 and Competizione. Assetto Corsa publishes only your
  own car, and is said to.
- **A spotter on the team radio**: a car left, right or on both sides, clear,
  and a faster class behind. In subtitles; the recorded voice does not have
  these lines yet. It can be switched off in the settings.
- **Two setups side by side**, in the garage's own numbers and in plain words:
  only what differs, an axle that agrees as one line, and what each setting
  does. The engineer's change, or one setting out of somebody else's setup, can
  be saved as a new setup; the one it came from is never touched. In the core;
  the window's SETUP tab is being built on it.
- **A driver's journal.** Each session leaves a short page on this computer:
  lap times, and what the corners cost and why. PROGRESS, on the ANALYSIS tab,
  says whether you are really quicker, which corners keep costing time and what
  to work on next. Nothing in it is sent anywhere, and it can be switched off.
- **A race plan.** The fastest race, the one with the fewest stops and the
  safest are worked out with their pit windows, and the one you follow is held
  against the race as it goes. The radio says when the window opens and when to
  box, in subtitles for now. Pit loss, refuelling and tyre times are
  assumptions until you type your own, and are marked as such.
- **A lap in one sentence and a corner taken apart**: where the time went, and
  what to do there, said the same way everywhere. Over many laps a corner also
  says whether it is getting better or worse.
- Every number of a wheel is held against its norm, with one answer about all
  four, and a finding of the engineer comes with the case for it.
- What a corner's grip still allowed, how much later a change up pays, and how
  much of a lap the force feedback was at its limit.
- Every best lap joined with the sessions it came from.
- How much a circuit rises, and where it is steepest.
- **Ink**, a blue-black palette for a window full of numbers.

### Fixed

- **Four cold tyres are no longer asked for air.** Forty seconds into a race the
  advice was to add a little pressure at the next stop, to tyres that were
  gaining it by themselves. A cold tyre is cold first, and its pressure is
  judged when it has warmed.
- **What to set cold is measured where it can be.** The usual five psi a tyre
  gains were seven for a GT-R at Spa, and the advice came out two too high.
  After two laps on tyres that started cold, their own gain is used.
- **One stop belongs to one corner.** Two corners close together both took the
  same press of the brakes for theirs: Raidillon was told twice to brake
  seventeen metres later, and a corner nobody braked for had a stop "from 158
  to 175 km/h". A touch of the pedal that takes nothing off is no stop either.
- **The difference at the start of a lap.** Assetto Corsa puts the car at the
  line a reading before it puts the clock back, so a lap began with the whole
  time of the one before, and the next was a minute ahead of it for a moment.
- **"Brake 15 m later", and "10 m later" for the same lap.** One reading in five
  is kept of a lap, which is six metres at 260 km/h, and the braking point fell
  on whichever that was. The reading where a pedal goes down or comes up is
  always kept now.
- **The terminal's session clock.** A race over laps read "Time Left: -1.7 min";
  it says which lap of how many now.
- **"Cloud Error" where nothing was wrong.** A car nobody has shared a setup for
  was taken for a server that does not answer, and asked about without end.
- **A stop begins where the brakes came on.** One more touch of the pedal at the
  apex was taken for the braking, and the stop before it was charged to the
  straight. A stop begun sixteen metres early at Les Combes read as four metres
  late; it reads "Brake 16 m later" now.
- **Assetto Corsa: a race is called a race.** The session's number was read one
  place out: a race showed as Qualifying, qualifying as Practice and practice as
  Booking. The fuel to the finish was therefore counted as if a race had no
  finish.
- **"The car is bottoming out" was about the wrong thing.** It was read from a
  wheel with little suspension travel, and that is a wheel going light in a
  corner. It is now said when the floor reaches the road, in the games that
  publish how high the car is.
- **A lap the game drove is not yours.** With the car handed to the game's own
  driver, or a replay on, the laps went on being kept, and the quickest of them
  as your record.
- **rFactor 2: tyres at −273 °C.** While the game's own driver has the car the
  tyres are not measured; they are a dash.
- **Assetto Corsa EVO: a race on time in a race weekend is a race.** It read as
  a practice, and the plan and the fuel to the finish with it.
- **A race begun again has a plan of its own.** Restarted from the pits on its
  first lap, it went on with the plan of the one before.
- Automobilista 2: bump and rebound of the dampers were the other way about.
- Wheels off the track are a dash, and not nought, in a game that does not
  count them: Competizione and Assetto Corsa EVO.
- **rFactor 2: the camber the advice names.** The game gives the same sign on
  both sides of the car and Assetto Corsa mirrors them; the program turned the
  right-hand wheels in both, so for a pair of wheels it named a camber near
  nought. Every screen now has one scale: below nought the top of the tyre leans
  in, on all four. Assetto Corsa's saved laps are put right as they are opened.
- **The gear in the overlay was one too low.**
- **A lap joined halfway is not kept.** Opened in the last corners of a lap,
  the program took the game's time for a whole one, and with it a record, the
  fuel for a lap and a few hundred metres of circuit as the map.
- **Every rFactor 2 map was a mirror image**, the circuit's own line and the
  driven one alike, since 0.6.0. Laps saved or shared before this are turned
  when they are read.
- Hot tyres are told by the hottest of them, not by their mean, and the
  pressure is blamed for the heat only when it is too high.
- A drop in pace that did not last is no longer called tyres going off.
- What a setup file does not say is not shown as zero.
- A stop belongs to the corner it is for, the corners of a lap add up to its
  time, and the last corner runs to the line.
- A replayed stint gives the same findings every time.
- **A setup's numbers are read in the form the car's sheet gives.** A ride
  height of 16 clicks was taken for 16 mm, and some damper settings and every
  camber of the cars Assetto Corsa ships were not understood at all.
- Russian advice gives seconds as «с» and not as a Latin "s".
- Russian brake findings read as a sentence: «Передние тормоза перегреты».
- **rFactor 2 no longer crashes at startup after SET UP.** 0.6.0 wrote the
  game's plugin settings with Unix line endings, and the game stops on such a
  file. It is now written exactly as the game writes it, and the set-up button
  repairs a file 0.6.0 left behind.
- A plugin settings file that cannot be read is left alone instead of being
  replaced by one holding only our entries.
- **The Linux bridge is fetched by its own version number**, not the
  program's: 0.6.0 fetched bridge 0.6.0 where it needed 0.7.0.
- Competizione: the player's car on the map is found by its id. The id was
  used as a position in the list, which could show somebody else's car.
- Watching a friend who has gone quiet no longer hides your own game, and
  their laps are not mixed with yours.
- Fuel and tyre wear are no longer averaged over a lap joined halfway; fresh
  tyres start a new stint; a game that publishes no suspension travel or no
  tyre wear is not told it has a problem.
- A records file that cannot be read is kept as `records.json.bak`.
- **An update is installed only when its checksum is published and matches**,
  and a failed swap puts the old program back.
- Setting up no longer reinstalls or downgrades a bridge that is new enough.
- The OBS page answers only requests addressed to this computer, and one slow
  client no longer holds up the rest.
- **A game that does not publish slip, steering or force feedback is not read
  as one where they are zero.** The FFB tab would have called a missing force a
  weak one and advised more gain.
- **No verdict on tyres or brakes without a window to judge by.** A car whose
  class has no trustworthy numbers was judged by a GT3's.
- The libraries that read files and web addresses are updated past four
  published vulnerabilities.
- A game that publishes no tyre pressure is no longer told its four tyres are
  flat.
- **A name from somewhere else can no longer leave the folder it belongs in.**
  A track, a layout or a car named by a shared session, a server, an archive
  or a mod's own files was joined to a path as it came, so `..`, a full path
  or a Windows network path read — and in the mod installer and the tuner,
  wrote — outside the game. Such a name is now refused.
- Mods are unpacked in a folder only this user can open, whole or not at all,
  and a drop that unpacks to more than 64 GB is stopped.
- A car tune that is interrupted can be undone: what it moves is written down
  first.
- A datagram with extreme numbers, a subscription at almost no rate, or a name
  as long as the datagram no longer stops the program.

## [v0.6.0] - 2026-12-12

**rFactor 2**, and the engineer on the team radio. rFactor 2 is the third
game the core reads — tyres across the tread, wear, brakes, ride height,
sectors and track limits, through its shared-memory plugin, with the map
from the circuit's own files. And **what the engineer found, said aloud**
— what is happening, why, and what to do — in a male or a female voice,
through a team radio, on the straights and never under braking.

### Added

- **rFactor 2** (`games::rfactor2`), read through TheIronWolf's rF2 Shared
  Memory Map Plugin and pinned to two recorded sessions: the player's car
  out of the telemetry and scoring pages with a tear check on each,
  tread temperatures turned from left/right into inner/outer, sector 0
  read as the last, the out-lap's negative distance wrapped, Kelvin brakes
  in Celsius, force feedback from the plugin's own page, and the class the
  game names handed to `CarClass`. A car the AI is driving is not the
  driver's session.
- **The circuit's own map on rFactor 2** (`rfactor2::track`): the AI's
  path, the road's width, the pit lane and the DRS zones out of the
  layout's AIW and GDB, taken out of the game's archives with its own
  `ModMgr.exe` on a background thread and kept.
- **The plugin, installed on a click** (`rfactor2::plugin`): fetched from
  its author's link — or this project's copy — checked against the
  3.7.15.1 release before a byte reaches the game, put in `Bin64/Plugins`
  and switched on. Its four failure modes (missing, off, direct memory
  access on, TrackIR on under Proton) are named while the program waits.
- **READY TO DRIVE** (`readiness`): every game the registry knows,
  planned ones included — installed or not, the Linux bridge, Assetto
  Corsa's panel, rFactor 2's plugin — and `fix_all` for what can be put
  right. The terminal's launcher shows it; **I** sets up the rest.
- **The engineer talks about your pace, not only your car.** A lap under
  your own stored record for that car and circuit — over every session the
  program has kept, not just this one — is called as a record; every other
  lap gets its gap to the best in tenths ("zero point four off your best",
  up to a second and a half); three laps within three tenths of each other
  are "that's the rhythm". One line about pace a lap, the best news of them.
- **And about the race.** Laps to go (15, 10, the last five, and "last
  lap, bring it home"), minutes to go in a race to a clock, and your place
  once it has changed and held for four seconds — never the grid, never a
  pass and a pass back in one corner. Only in a race.
- **Louder.** The radio's volume goes to 200 %, held under a soft limiter
  so it carries over an engine without clipping; the default is 100 %.
- **Where a lap left the road** (`incidents`): the trace keeps how many
  wheels were off at each instant, and `off_track` turns it into stretches —
  three wheels or more, Assetto Corsa's own rule. A lap saved before this
  says nothing rather than claiming it was clean.
- **The stream overlay shows what you choose**: `?hide=radio,speed,gear,
  delta` in its address, so two OBS scenes can carry two sets.
- **The terminal shows your record here** — `REC:` beside the session's
  best in the footer, your own fastest at this circuit over every session
  kept (`RecordManager::own_best`, which never answers with the static
  reference).
- **"Not measured", not zero, for aids and the delta**: two capabilities,
  `aids` and `lap_delta`. rFactor 2 publishes neither, and its screens
  say so instead of "TC 0" and "+0.000".

- **The radio** (`radio`): one line for every finding the engineer can
  make, written for the ear, plus the radio check, a personal best, fuel
  every five laps and the start of a drift. The core decides when: a calm
  line waits for 0.9 s of straight road, an urgent one (a locking rear,
  fuel gone) only for the brakes to come off and goes first; one line at a
  time, a finding said once and again only when it gets worse, a line
  that waited 45 s dropped rather than said late. `radio::Station` is the
  whole of it as a front end holds it; the terminal and the window each
  tick one, so the two engineers say the same.
- **Two voices, built in.** Made by `tools/voicebank/build.sh` with nobody
  recording a word: Kokoro voices blended into a voice that belongs to no
  real person, every line spoken and then checked by recognition, packed
  at 1.2 MB a voice. Saying a line is decoding its Ogg in pure Rust and a
  few filters — the radio's band, saturation, compression, hiss and the
  button's click — on a thread that sleeps between lines; played through
  PlaySound on Windows and pw-play, paplay or aplay on Linux.
- **Subtitles everywhere the engineer speaks.** The terminal's footer, the
  in-game panel (a flag and three message slots, no frame version), and the
  UDP message, as an optional `radio` field.
- **A stream overlay for OBS** (`broadcast::obs`): a transparent page on
  127.0.0.1 with the engineer's line as a subtitle and the speed, gear and
  delta — `overlay.obs_enabled` and `overlay.obs_port`; `obs_demo` serves it
  with a made-up frame.
- **Ctrl+R** in the terminal turns the voice off and on; the subtitles stay.

### Fixed

- **One engineer on the machine.** With the terminal and RG Pro Engineer
  both running, both spoke every line, a moment apart. The first to speak
  holds the radio; the other shows subtitles and takes over if the first
  closes.
- **A line is timed by the voice that says it**, and the radio's clicks
  around it, rather than by the male voice's clips.
- **Two personal bests a few minutes apart are both said.** The radio's
  four-minute cooldown held back the second.
- **A car's setups are listed before the server answers.** The folder's
  were published only after the network fetch, so on a slow connection a
  car with a dozen setups read "none found"; `has_looked` says whether the
  folders have been read at all.
- **The Linux bridge is started as a helper, not as the game.** `proton
  run` registered it with Steam under the game's app id, so Steam refused
  to start the game while it ran and closed a running rFactor 2 when it
  connected. It goes through `proton runinprefix` now, without the ids.
- **A paused rFactor 2 is not a closed one.** It pauses on Alt+Tab, and
  the bridge's heartbeat blanked every page after five quiet seconds;
  the screens emptied and refilled. It has no heartbeat now.
- **The terminal's bridge follows the game**: started when the game's
  process appears and stopped six seconds after it has gone, so a bridge
  left in the prefix no longer keeps Steam from starting the game again.
- **A test never reaches the speakers.** `cargo test` ticked the radio
  with the developer's own configuration and played lines out loud.

## [v0.5.8] - 2026-11-22

Where across the road the time went, and a lap of your best corners you
can trust. The core now measures the racing line against the reference
in metres, and the best-corners lap no longer counts corners a lap was
never there for. **And for the two crowds a racing engineer had nothing
for — drifters and traffic runners — a measure of their own**, with the
engineer keeping quiet about grip while somebody is sideways on purpose.

### Added

- **Drifting, measured** — the drift angle from the velocity in the
  car's own axes (both games publish it; the neutral reading now carries
  it); a drift from 15° and 30 km/h until it straightens; points for
  angle and speed, a combo that grows with every transition; a spin, a
  hit or four wheels off keeps nothing. After five drifts the coach says
  whether you spin out, drift too shallow, or let the angle wander
  (`drift`).
- **Traffic runs (weaving at speed)** — a run from 100 km/h until you slow down
  for three seconds; points for speed squared and a multiplier that
  climbs every fifteen clean seconds above 140, to ×5; contact ends it
  with nothing. No near misses: AC publishes nothing about other cars,
  and a score built on guesses rewards the guess (`street`).
- **A car's class and tags changed in place, for one car or hundreds** —
  only those two values in `ui_car.json`, every other byte the author's;
  read back before it is written, the original kept to put back exactly
  (`ui_car`). Cars now carry their tags.
- **The same car or circuit installed twice, found** — grouped by their
  model and confirmed byte for byte: identical copies, with the space
  they waste, and copies of the same model with other files different,
  said and not judged (`duplicates`).
- **The mod check finds the crashes it missed**: a model a car's
  `lods.ini` or a circuit's `models.ini` names and the disk does not
  have, and layouts with no description — and it checks several folders
  at once (`health`).

- **The racing line, in metres** — where the car was across the road
  against the reference lap, at every corner's turn-in, apex and exit;
  toward the inside of the corner or away from it, whichever way round
  the game's axes go; and in one sentence when it cost time ("T5: 1.8 m
  wide of your reference at the apex · +0.21 s"). Under a metre is the
  same line, and a lap saved before positions were kept, or two cars on
  different roads, is no measurement rather than a number (`line`).
- **The terminal: YOUR BEST CORNERS** under CONSISTENCY — the lap your
  own best corners add up to, how far under your best lap it is, and the
  corners that wander most; and a **Line** row in the worst corner's
  breakdown on CORNERS.

### Changed

- **The engineer does not tell drifters to fix their oversteer.** In a
  drift session, and whenever the last twenty seconds or so were mostly
  sideways, the rules about grip — balance, tyre temperatures and wear,
  camber, pressures, rake — keep quiet; brakes, the wheel and fuel still
  speak.

### Fixed

- **A lap of your best corners that nobody drove.** A lap whose trace
  began late — joined halfway round, or recorded from after the line —
  was counted as driving every corner before it in a fraction of a
  second, so the best-corners lap came out seconds too quick and
  WHAT TO PRACTISE pointed at a lap that never went through the corner.
  A lap now counts only in corners it was there for; a trace whose clock
  runs backwards is left out; and a corner a fifth quicker than the
  session's typical time there is a gap in the data, not a better corner.
- **Worked out once a lap, not once a frame** — the analyser keeps the
  corners' repeatability when a lap finishes, so no screen walks the
  whole session to draw it.

## [v0.5.7] - 2026-11-14

What the launcher's new profile, quests and online page are built on —
all of it in the public core, so the terminal, RG Pro Engineer and the
in-game panel read the same answers: the driver's record and personal
bests from the game's own results, achievements, recaps and quests of a
driver's own; the wheel's pedals, rotation and every button binding;
Steam friends read offline; a feed any program can subscribe to; race
invitations, Custom Shaders Patch's weather and every mod's settings.
And the Linux build runs on glibc 2.31.

### Added

- **The pedals' curves** — each pedal's dead zone, saturation, direction
  and gamma read and written in `controls.ini`, the output worked out by
  the game's own arithmetic so a curve drawn from it is the curve the car
  gets; the wheel's rotation as the game takes it, and whether it agrees
  with the wheel's own (`pedals`).
- **A whole button layout kept and put back** — every binding at once, by
  each device's own identity, so a layout for GT cars and one for Formula
  cars survive the devices being plugged in another order
  (`bindings::layout`, `with_layout`).
- **Who the driver is on Steam, and their friends, with no account to
  make** — the friends' names (and the names they raced under before) from
  the Steam client's own `localconfig.vdf`, the avatar it cached, the
  account id from the SteamID; read offline, nothing sent anywhere
  (`steam_profile`, with a small key-value reader that nothing in a file
  can make panic).
- **Wheel and button-box bindings, set by pressing the button** — every
  action the game binds to a button (paddles, DRS, brake bias, TC, ABS,
  engine brake, hybrid, lights, horn, views, an H-pattern shifter's
  gears), read and written in `controls.ini` with the section names the
  game and Content Manager use; the device matched by its DirectInput
  product rather than its place, added when new, and a copy kept before
  every change (`bindings`).
- **The feed, for anybody's program, with nothing to configure** — a
  program sends one line to UDP port 9003 and gets the engineer's frame as
  JSON at the rate it asked, for as long as it keeps asking; this machine
  always, the local network when the driver allows it, the internet never
  (`broadcast::subscribe`). A reader for Rust (`subscribe::Client`), Python
  and Node, a JSON schema of every key that a test holds to the wire, and a
  demo server with a made-up car for writing a dashboard without a game
  (`docs/feed/`, `--example feed`, `--example feed_demo`).
- **Race invitations read** — `acmanager://` links and acstuff join pages,
  as chats and forums mangle them (`join_link`).
- **Who is on a server**, by name, from its own list of places
  (`server_slots::drivers`).
- **Custom Shaders Patch's weather**: its thirty-three types, rain and
  snow included; a schedule of types the patch walks through a session;
  the weather controllers installed, Pure's included (`weather_fx`).
- **The weather at a circuit, now**, from its geotags and Open-Meteo —
  rain as rain through the patch (`real_weather`).
- **Every mod's own settings** — weather scripts, controllers, the patch's
  per-mod folders, Lua and Python apps, filters — read with their authors'
  labels and ranges, changed in place with the original kept (`mod_config`).
- **A patch setting chosen from a folder** offers what is installed there
  — Pure and Sol as weather styles (`csp_config::options`).
- **Every session's result kept** from `race_out.json`, read as a
  classification (`results`).
- **Python apps switched on and off** in the game's own file, Lua apps
  listed (`apps`).
- **The game's settings and setups backed up** to one zip and restored,
  the restore itself undoable (`backup`).
- **The engineer's findings as a plan** (`advice_order`): within a
  severity, the order a race engineer changes things in; a finding another
  one moves says it waits for it; the first change says where to start.
- **The patch's presets in Content Manager's format**, read and written
  (`csp_presets`).
- **A driver looked for on many servers at once** (`server_slots::find_driver`).
- **What a driver built up in Content Manager** — server lists, aid presets,
  patch presets — found beside the game's Documents, on Windows and inside a
  Proton prefix (`content_manager`).
- **Every reader of outside text is fed nonsense by a test** and must answer
  or refuse, never fall over (`robustness`).
- **A driver's record from the results kept** — sessions, races against
  other cars, wins, podiums, laps, timed and clean laps, the average
  finish, the days driven and the current and longest run of days
  (`results::record`, `days_driven`, `streaks`).
- **Personal bests by car and circuit**, merged from any number of
  computers the same way in either order (`personal_bests`,
  `merge_bests`).
- **Twelve achievements**, each with the day it was reached or how far
  along it is — first win and podium, ten wins, fifty races, a hundred
  clean laps in a row, seven and thirty days running, a thousand laps, a
  thousand in one car, ten circuits, twenty-five cars, fifty laps in one
  session (`achievements`).
- **A recap of any stretch** — time lapping, sessions, laps, days, wins,
  clean laps, the car and circuit most driven, the new bests and the
  biggest drop in one (`recap`).
- **Quests of a driver's own** — three a day from three slots (driving,
  clean driving, pace and range), all doable alone in practice on any
  server, and three longer ones a week (a week of driving, skill, racing),
  from 388 day and 281 week quests. A permutation keyed by the driver's
  own number takes a slot through every quest it holds before any comes
  back — 90 to 182 days, 66 to 136 weeks — and two drivers through them
  in different orders. **Counted by driving, not by farming**: a lap
  needs a pace within 15 % of the driver's best in that session, a race
  another car and three laps, a top half four cars, a podium or a win
  five; a period's quests give what they give. All three of a day add 50
  experience, of a week 150 (`quests`, `space`, `chosen`).
- **What a kept quest is worth, checked** — a key the table does not give
  is worth nothing, so experience arriving from another computer cannot
  claim more than its quest gives (`ledger_xp`).
- **Levels and titles from experience** — each level a hundred dearer
  than the one before, from 300, and eight titles from Rookie to Legend
  (`level`, `TITLES`, `title`).

### Changed

- **The Linux build runs on glibc 2.31 and newer** — Ubuntu 20.04, Debian
  11, SteamOS and everything since; it needed 2.35 before. The build
  container is Ubuntu 20.04 now, with `PE_LINUX_BASE=22.04` for the newer
  one (`tools/linux-build`).

## [v0.5.6] - 2026-11-07

**The core behind Pro Launcher.** Most of what is new in this release is
the launcher's — the core is what it reads the game with, so it grew every
piece of Assetto Corsa a launcher has to understand. The terminal and the
in-game panel are unchanged in what they do, and the frame layout is
untouched: `OVERLAY_VERSION` stays at 6 and no bridge has to be rebuilt.

### Added

- **The game's settings, read and written without starting it**: video and
  its presets, the driving aids, sound, force feedback and the wheel's values,
  the cockpit camera and the in-game display, whole sets kept and shared as
  one line, and control profiles — each written back in the game's own
  format, with what it does not know left alone.
- **Why a session never began**, read from the game's own log, and what can
  be checked before it starts: a car or circuit not all there, the game on
  NTFS under Linux, Documents in OneDrive.
- **The public server list**, asked the way the game asks; a server that
  requires Custom Shaders Patch told apart; each server's sessions, lengths
  and race rules; for servers on Content Manager's wrapper, the aids they
  force, their weather, their description and the links to what they run.
- **Servers on the local network**, found the way the game finds them.
- **Mods**: switched off without deleting and back on, an install undone,
  7z and rar read through the system's tools, archives inside archives and
  folders opened at any level, and every name found whatever its case.
- **Content in packs** — Kunos's own, its originals from before the `ks_`
  prefix among them, and each mod team's — opened into folders by brand.
- **Every car and circuit checked** for what the game trips over, with their
  sizes and what is switched off; Steam's folders for DLC not owned are told
  apart from broken mods.
- **Championships**: rounds, points and the table, from the game's own
  `race_out.json`.
- **Custom Shaders Patch**: its module switches, and every setting as the
  patch describes it.
- **Setups**: a car's setup sheet read, setups written in the units they were
  read in, and the engineer's pressure advice turned into setup changes.
- **The screenshots and replays** the game leaves in Documents; a car's card
  read without its model.

- **Which of a server's cars are free**: `server_slots` asks the server's
  own HTTP port (`/JSON|-1`) for every place in its entry list and whether
  somebody is in it, and counts the free places per car.

### Fixed

- **The lobby answers again**: it lists servers only for the game's own
  client and a signed-in Steam account, and was being asked otherwise — an
  empty list for a lobby with thousands on it.
- **Black Cat County was recognised as a car.** It ships a `skins/` folder
  of billboards and its models at the top, which is also what a car without
  its ui looks like, and that was asked before the circuit's own signs. A
  circuit dropped on the launcher went into the cars. Found by the test that
  holds the recogniser to a real install; the circuit's signs come first now.
- **A reference time read back as your own lap.** An older build saved the
  static database's answer (`World Record`, dated `Global DB`) into
  records.json as a personal best; the records page then showed a lap at
  Monza in a car never driven. Such entries are no longer read as laps.
- **"Custom Shaders Patch stopped the session" when it had not.** Any line
  with "could not" counted as an error and any "csp" in it as the patch, so
  `WARNING: TaskBarIcon :: COULD NOT FIND TEXTURES FOR CSPRSTATS_ICON` — an
  app without an icon, written in sessions that go well — was the reason.
  Warnings are not errors, the patch is named only as a word of its own, and
  a log that ends in `CLEAN EXIT` is no reason at all.
- **A log from the session before, read as this one's reason.** A start that
  dies before the game rewrites its log left the last session's in place.
  `game_log::why_since` says so instead of quoting it, and
  `steam::signed_in_since` reads Steam's connection log for whether the
  client has signed in, for whoever is about to start the game.

## [v0.5.5] - 2026-10-29

**A program left open for an evening stays as good as it was when it
started.** Most of what is below is one complaint from several sides — "it
needs restarting after it has been sitting there a while" — and each side of
it turned out to be a real fault rather than a feeling.

### Added

- **The coach: one thing to fix after each lap, and whether it got fixed.**
  After every lap the corner that cost the most against your best — or
  against a lap you loaded as the ghost, when it is of the same car and
  track — becomes one instruction in units you can feel: "Brake 12 m later
  into T5", "Back on the throttle 0.20 s sooner out of T9", "Carry 6 km/h
  more through the middle of T3", with what it cost, which part of the corner
  it went in, and what the next lap has to show. It then stays on that
  corner: fixed when it costs half what it did, and on to the next; left
  after four laps without coming. It is first in the engineer's list, in the
  terminal, the in-game panel and a watcher's screens, and the panel's
  debrief of that lap opens with it.
- **The consistency trainer.** How many laps in a row you have kept within
  half a percent of the session's best — 0.6 s round a two-minute lap, never
  tighter than three tenths — the longest run of the session, the share of
  laps inside the window and the lap-to-lap spread. A cut lap, a spin or an
  in-lap ends a run. In the terminal it sits under the lap list on ANALYSIS.
- **A session report you can post.** R on ANALYSIS writes the whole session
  as Markdown into `reports/` beside the CSV exports: every lap with its
  sectors (the session's best in bold, invalid laps struck through), the
  best lap, the best sectors together, the lap of your own best corners, the
  consistency run, fuel per lap, the corners worth practising and what the
  engineer said — worst first, with what to check next time. It renders as
  written on Discord, GitHub and forums. Nothing leaves the machine.
- **The first lap after a break is called a warm-up.** Two minutes standing
  while the simulation runs — not paused, not in the menus — and the engineer
  says, when the car goes out again, how long it stood, how much the tyres
  lost and that this lap is for temperature rather than for judging the
  balance. A warning at twenty degrees or more. Over when the tyres are back
  within five degrees, a lap has been driven or four minutes have passed. It is
  a finding like any other, so the terminal, the window and the in-game panel
  all carry it. Nothing is said on a game that publishes no tyre temperature.
- **A watcher can ask a driver to send to them.** A driver who only shares is
  not listening, so nobody could send them anything — not even a request. The
  pick key on such a driver now asks; the driver's list says "asks to watch
  you" on that row, beside the key that answers it, and nothing is sent until
  they press it. Additive in the announcement, so older copies read it as
  asking nobody.

### Fixed

- **The first-run overlay offer no longer claims an install that did not
  happen.** With no Assetto Corsa found it still offered YES, INSTALL IT,
  and pressing it opened a page headed "THE OVERLAY IS IN THE GAME" above
  the line saying no game was found. Now there is only OK and where to
  install it later; a failed install stays on the offer and says why.
- **Pages made again under the same name are read again.** A mapping is of a
  file, not of a name: a bridge started again makes new pages, and the old
  connection went on reading the frame it stopped at. The window waited for a
  car that was on track; the terminal never reconnected at all. Each page set
  now checks once a second that the file under its name is the one it mapped.
- **A copy that changed networks can be found again.** Discovery joined the
  group on the interfaces it had when it started — so after sleep, a new
  address, or a start before the Wi-Fi came up, nobody could see it and it could
  see nobody. The interfaces are asked for again every ten seconds.
- **Two drivers sending to one watcher are not one car.** Their readings were
  spliced into one session. The first is followed until it goes quiet; the
  other is said out loud.
- **The terminal wrote a friend's lap down as this driver's best**, and the
  demo's laps as well. `records.json` is now only written from this machine's
  own game.
- **`Both` in the terminal sent nothing of this driver's.** A watching copy
  skips its own game; it is now read on a connection of its own and sent.
- **What a key on the network list did is said where it can be seen** — it was
  only drawn while the list was empty.
- **The follow-up was written sixty times a second**, with an `fsync` in each,
  from the first finished lap on. Now when it changed: at once for a new lap,
  at most every fifteen seconds when only the advice moved.

### Changed

- **The bridge is wineshm 0.7.0**, released, and FETCH THE BRIDGE installs it.
  It adds `--window`, which the window's Overlay module uses on Linux to know
  where the game's window is and whether it is in front.

### Also since v0.5.1

Nothing between 0.5.1 and this was released, so this is the first build to
carry these.

- **Ninety-two of ninety-six cars were invisible to the catalogue.** A car
  whose description would not parse was skipped without a word, so its class,
  weight, power and tags were simply absent and the engineer guessed.
- **The bridge ran, published nothing and said nothing was wrong.** It was
  started with the `wine` inside Proton where the game is started with
  `proton run`; it is now started the way the game is. It is no longer a
  console window in the taskbar either — and a bridge too old to know the
  word for that is told to be quiet instead, rather than refused.
- **The panel's FETCH THE BRIDGE refused the bridge that would have carried
  it.**
- The core can now list the installed tracks with their layouts, a car's
  liveries in the order its maker meant, who is signed in to Steam, and what
  a dropped folder is — a car, a circuit or a livery, and for which car.
- Custom Shaders Patch: what is installed, fetching it, putting it in and
  taking it out, refusing anything that is not it.
- The application's version is compiled into its own binary, so another
  program can identify a copy on disk without running it.
- wineshm 0.6 can hand the sections to the game and exit, so a whole session
  runs with one small Linux process instead of a Wine stack.

## [v0.5.1] - 2026-09-22

The bridge out of the Wine prefix is its own project now —
[wineshm](https://github.com/Rgosh/wineshm), MIT — and it stopped letting a
session that has ended read as the one you are in.

### Fixed

- **The pages outlived the game.** A game exits; the section it was writing
  into stays, because the bridge is holding it; and the file under `/dev/shm`
  goes on holding the last frame for ever. A reader opening it found a car at
  some speed on some circuit — real numbers, from a session that ended — and
  starting the game again read that old frame until the first new one landed.
  This is the Huracán at Spa, at its source. The bridge is told which block
  changes while the game is alive (`acpmf_physics`, three hundred times a
  second) and zeroes every block when it goes quiet. Zeroes are the state
  every reader already waits through.
- **A bridge that was killed no longer reads as a working one.** It leaves its
  note and its pages exactly as they were, so the launcher card and the
  diagnostics said the bridge was fine while the pages beside it held a dead
  session. A running bridge touches its note every couple of seconds now, and
  `BridgeStatus::Abandoned` is what an untouched one reads as — not workable,
  and it says the pages are not a live session rather than quoting a version
  at somebody about a process that is gone.
- **"Unreadable" now says what to do about it.** A note this build cannot use —
  another release, or another program's blocks in the same directory — printed
  the fault and stopped, which is a support question rather than a diagnosis.

### Changed

- **`shm-bridge/` is gone from this repository.** It was a fork of
  poljar/shm-bridge carrying two other people's copyright, with its page list
  written into a `const` array so it served one pair of games and nothing else.
  Everything published up to and including v0.5.0 shipped it and is unaffected;
  `LICENSING.md` has the detail.
- **The bridge is versioned separately.** They moved together while it was a
  crate in this workspace, so "is the bridge current" meant "does it say what I
  say". A bridge reading 0.3.0 beside this application is a matched pair.
- Nothing has to be installed to start it: Steam ships the Proton the game is
  set to use and records which one in the prefix it built, so `protontricks` is
  a fallback rather than a requirement. That covers the native, Flatpak, Snap
  and Steam Deck layouts, and libraries on other disks.

### Also in this release

Five faults found in one session and reported in one issue, fixed before
this one was cut.

### Fixed

- **One wrong stride in the packing key, and most cars lost their own tyre
  pressures.** v0.4.6 said every car's own `PRESSURE_IDEAL` was read out of
  `data.acd` for the cars that ship it packed; for 72 of the 83 packed cars on
  the machine this was found on, it never was. The fifth of the key's eight
  components walked the folder name in strides of five where the game strides
  by four, and one wrong byte decrypts the whole file to noise — which is
  discarded here on purpose, so the failure was silent and looked exactly like
  a car that ships no figure. The class table answered instead, and a 90s
  Miata that wants 34 psi on both axles was told to deflate to 27.2. The true
  keys were solved for out of 83 real archives rather than read out of the
  code, and the test carries five of them.
- **The engineer said the car understeers and oversteers at once.** Two
  counters with a threshold each, and a lap understeers into one corner and
  oversteers out of another — so the panel carried "More Front Wing" directly
  above "More Rear Wing". There is one balance finding now: the larger count
  wins, and how much larger it is becomes the confidence, so a car that only
  ever understeers reads exactly as it did and a car that does both in equal
  measure says so by being unsure.
- **And it named parts the car has not got.** A car tagged `street` is
  deliberately `Unknown` rather than pressed into a class, and `Unknown` was on
  the side that has a wing — so a car whose whole setup screen is pressures,
  camber, toe, gears and fuel was told to add front wing and stiffen a bar it
  does not have. `games::catalogue::Adjustables` reads the car's own
  `setup.ini`, which is the file the game builds that screen from, and the
  guess is now only the fallback for Competizione and for a car whose data
  cannot be read.
- **The panel's tread read inner-first on both sides of the car.** The three
  numbers under each corner carry no labels, so their order is the only thing
  saying which edge is which — and on the left of the car the row ran the
  opposite way round to the tyre. The left-hand tyres read outer, middle,
  inner now. The numbers and the spread behind their colour are unchanged.
- **"no finished laps yet" was two different nothings.** A debrief is built
  from a lap watched from green flag to line, so a driver who starts the
  program after setting a time has laps on the game's counter and none here.
  The panel said the same sentence for that as for a session where nobody has
  finished anything, which reads as a fault when there is a lap time beside
  it. They are told apart now, from the lap count already in the frame.

### Added

- **Force feedback advice can be switched off.** Assetto Corsa computes the
  signal whether or not anything is plugged in to feel it, and nothing in
  shared memory says what the driver is holding — so a driver on a pad was
  told to lower a gain they have not got, every lap. Settings -> RACE ENGINEER
  -> Force Feedback Advice, on by default.

### Thanks

- **[@1sad](https://github.com/1sad)** again, who drove a 90s Miata and wrote
  down every one of these. The tyre faults in v0.4.6 and v0.4.8 were his as
  well; this is the third release in a row where the most useful bug report
  came from him.

### Thanks

- **[@Stuntman Daz](https://www.overtake.gg/)**, who could not get any of this
  working on Bazzite and said so in detail. Every Linux fix in this release
  started from that thread: the setting that does not exist, the README that
  said the bridge was optional, and protontricks arriving as a Flatpak whose
  own `/dev/shm` makes a bridge publish where nothing can read it.

## [v0.5.0] - 2026-09-20

The three programs ship under one number, and this is the window's release —
see its own changelog for what moved there. What changed here:

### Fixed

- **`rustls` moved to 0.23.45**, which closes GHSA-2mjx-qc3c-rqvc. The
  advisory is a conformance fault rather than an interception one: rustls
  accepted handshake messages that spanned a key change, which RFC 8446
  forbids, and the transcript stays authenticated throughout — so somebody on
  the network cannot alter or complete a handshake with it. It reaches this
  program through `reqwest`, which talks to one host over HTTPS.

### Changed

- The panel, its manifest and the banner carry 0.5.0, so a build does not
  offer a module newer than itself.

## [v0.4.9] - 2026-09-14

### Added

- **The core says what the brake pedal did wrong.** `braking` turns a
  `corners::Decomposition` into verdicts a driver can act on: braking too soft,
  too early, released too soon, trailed too long, or slowed more than the
  corner asked for. One fault per corner, and the pressure is checked before
  the brake point it would explain — telling somebody to brake later when they
  are not using the brakes they have is the wrong instruction in the right
  place. Judged on the entry-to-apex split rather than the whole section:
  charging an exit to the brakes sends a driver to fix something else.
- **The engineer follows up on itself.** `followup` remembers what was said
  last time in this car at this circuit and compares it with what is said now
  — gone, eased, unchanged, worse, or new. That is the difference between an
  engineer and a warning light that repeats, and it is what "did what I changed
  work" has needed since the first release. Kept by the core rather than by a
  front end, because a second implementation of "what did it say last time" is
  a second set of answers to one question. Matched on the component alone and
  case-insensitively, after a session reported the same tyres as both fixed and
  newly wrong.
- **Where a wheel let go, and how often.** `slips` finds the stretches of road
  where a front locked, a rear locked or a wheel spun, and merges them across
  laps — locking at T3 once is a lap and locking at T3 every lap is a setting.
  Each carries the corner it happened in, how long it lasted, how fast the car
  was going and which wheels were sliding.
- **How the stint is going, and how much of it is left.** `stint` fits the
  trend from the best lap onward rather than from the pit exit, so the warm-up
  is not counted as degradation, and it invents no fuel correction — a number
  nobody measured is worse than no number.
- **A shared-lap library, with no accounts.** `library` makes two random
  numbers on the machine the first time anything is shared: a public one that
  goes beside the lap and a secret one that proves the lap is yours if you come
  back to change or remove it. No email, no password, nothing to log into —
  and so nothing that can ever be sent to anybody. What leaves is decided per
  lap, and the setup is off unless it is asked for.
- **The optimal lap says which of your own laps to watch.** `repeatability`
  records which lap was quickest through each corner, so "practise T16" becomes
  "watch your third lap through T16" — a lap already driven, which is the
  difference between advice and a task.

### Fixed

- **Two screens, one lap, two different best times.** The best-corners lap was
  timed from a trace's last sample, and a trace's last sample is before the
  line by however long the gap between readings is — nine milliseconds on a
  sixty-hertz feed. So one screen said 2:19.304 and another 2:19.313 about the
  same lap. `Repeatability::against` takes the figure the caller already holds.
- **A settled line held still with a number blurring inside it.** `steady`
  exists so a finding on its threshold does not appear and vanish several times
  a second; it kept the line and replaced the *wording* on every call, so
  "FL 99.4 °C" became four digits changing and a driver could read none of
  them. The flicker had not gone, it had moved one level in. The wording
  changes at most twice a second now — and anything that is not the wording
  goes through at once, because a finding that becomes more serious is a
  different instruction and must not wait.
- **Four rules offered a measurement as a setting.** A `Parameter` is the
  number to change and what to change it to. Tyre life said `FL 89.59 % →
  100.00 %`, and nobody turns a tyre back to a hundred percent; the clip ratio
  and the camber spread named settings this cannot know; pad and disc thickness
  are replaced, not set. Each was drawn as the most prominent half of a finding,
  under an action that could be followed, and each was an instruction that could
  not. Every one of those measurements is still said — in the chain, where it is
  an observation — and wear and pad thickness now name all four corners rather
  than the worst, because a set going evenly and a set with one corner going are
  different problems.
- **Two rules read measurements one game does not make.** Found by offering
  Competizione in the window and then looking at every screen as somebody using
  it would. `analyze_aero` computes rake from a ride height Competizione never
  publishes, and was protected by nothing but a `!= 0.0` guard — one frame of
  noise past it would have told a driver to stiffen their rear springs because
  of a measurement their game never made. And `stint::look` read wear behind
  `Detail::measured`, which says a lap carried detail at all and not that every
  field in it was measured, so it offered "about 78 laps of tyre left" where
  there is no wear figure at all.
- **Somebody who restarted appeared in the LAN list twice**, and three times if
  they restarted again: peers were keyed by an id made fresh on every run.
  Keyed by address now, and an arrival clears any other row claiming the same
  id.

### Changed

- **`ideal` is deleted.** It summed the best of thirty slices of distance;
  `repeatability` has summed the best of every *corner* for longer, and one
  screen carried both, two tabs apart, with two different numbers. Deleted
  rather than reconciled: the rule this project keeps is that the moment
  something is worked out twice the copies disagree, and these did. The one
  that survives names corners, which is what somebody can act on.

## [v0.4.8] - 2026-09-07

### Added

- **Findings that hold still long enough to be read.** A verdict is recomputed
  on every reading and a threshold has two sides, so a tyre resting on its
  limit crossed it several times a second: every frame of the advice was
  honest and the panel flickered. `steady::Steady` holds a finding until it has
  been continuously true for two and a half seconds and keeps it for four after
  it stops — the asymmetry is the point, because equal timings just move the
  flicker. It changes no verdict, invents none and reorders none; the wording
  it shows is the latest one, so a temperature that is still climbing keeps
  counting up while the line holds still. **In the core because it is a rule**,
  and three front ends smoothing the same list differently would show different
  advice about the same lap.

- **Named palettes, and a green that is not invented three times.** `Theme`
  had one value, so a front end offering a driver a choice of colours had to
  invent the alternatives — and three front ends inventing them separately is
  how a family of programs stops looking like one. `Theme::all()` is five
  complete palettes with a name and a line each: Terminal (the default,
  unchanged), Amber, Ice, Paper — light, for a daytime desk or a stream
  overlay — and Contrast. `Theme::named` falls back to the default rather than
  failing, because a config naming a palette a later release removed still has
  to open, and `Theme::is_light` comes with them so a front end knows which way
  round to shade its own panels.
- `Theme::good` is a field. Every front end needed a colour for "this reading
  is where it should be" and every one of them picked its own, which is the
  single thing this type exists to prevent. `#[serde(default)]`, so a config
  written before today still reads.

### Thanks

- **[@1sad](https://github.com/1sad)**, who read the tyre table against the
  game's own app and would not let it go. The tread mirror in v0.4.6 was found
  from a frame he sent, and reading each car's own `PRESSURE_IDEAL` — which is
  the only thing that works for mods — was his suggestion. Named here with his
  permission.

## [v0.4.7] - 2026-09-06

**Nothing changed in the terminal or the core.** The number moves because the
two front ends are released together and carry the same version — a bug report
that says "0.4.7" has to mean one build of everything, not a guess about which
half. The work in this release is all in the window; see
[its changelog](https://proengineer.app/changelog/#window).

## [v0.4.6] - 2026-09-06

A patch for three faults a driver found and reported, two of them in what the
engineer was telling people about their tyres.

### Fixed

- **The left of the car had its tread shoulders the wrong way round.** Assetto
  Corsa fills `tyreTempI` and `tyreTempO` across the contact patch in the
  *wheel's* frame, so the array that is the inner edge on the right of the car
  is the outer edge on the left. Read as named, every left-hand tyre came out
  reversed — and because a camber verdict is inner minus outer, the advice for
  that side of the car was the opposite of the right thing to do. The reporter's
  own frame is the regression test: their game showed the inner edge hotter on
  all four, and this program agreed on the right and disagreed on the left.
- **The tyre pressure a car is judged against is the one the car states.** The
  class table added in v0.4.5 could not help most of Assetto Corsa's grid — GT3,
  road and unrecognised all carry 27.5 psi — so a single-seater that wants 21
  was still told to inflate. Every car's own `PRESSURE_IDEAL` is read now, per
  axle, out of `data/tyres.ini` and out of `data.acd` for the cars that ship it
  packed. A figure the car states beats any table; a figure the driver typed
  still beats both; anything unreadable falls back to the class rather than
  guessing.
- **LAN found only one of this machine's addresses.** Which interfaces to
  announce on came from probing three destinations and reading back what the
  routing table chose — one address per destination, so a machine with two ways
  onto the same network revealed only one of them, and which one could change
  between runs. That is the shape of "sharing works sometimes". On Linux and the
  Steam Deck the addresses are now asked of the system; on Windows the probe
  covers all four private ranges instead of two, which closes the `172.16/12`
  and default-route-is-a-VPN holes there.

## [v0.4.5] - 2026-08-28

The release LAN was the point of. Two people, two machines, one network: one
drives and the other watches — every screen, not a summary — and it works
between the terminal and the window in any combination.

Numbered 0.4.5 rather than 0.4.3: the version this jumps over is the one where
the two front ends spoke different protocols, and nothing was released from it.

**The frame does not change.** Every `shm-bridge.exe` and every installed panel
from v0.4.0 onward keeps working, and nobody has to fetch a bridge.

### Added

- **Watch somebody else's session, on your own screens.** `LAN` is the tenth
  tab (`0`): `S` shares this session, `W` watches, `Enter` aims at whoever the
  cursor is on in the list of machines, `O` switches everything off keeping the
  addresses. Nothing else is asked — the port, the rate and being findable are
  chosen, and the one thing left is who to send to.

  What arrives is the **whole reading**, so the watching machine finds the laps,
  builds the traces, draws the map's line and runs its own engineer. A spectator
  gets every tab, in their own units and their own language, rather than four
  sentences written on somebody else's machine.
- **The copies find each other.** A couple of hundred bytes every two seconds
  on a multicast group everybody joins, carrying a name, a role, a port, the car
  and the track — and nothing about the driving. Nobody reads an IP address out
  loud unless the network refuses multicast, and typing one still works.
  Announcing is a switch of its own: off does not stop you seeing anybody.
- **The terminal and the window speak one protocol.** Either can watch either.
  **Both machines have to be on 0.4.5**: v0.4.2's window put a reading's parts
  at the top level rather than under one key, so its datagrams cannot be read —
  the shape changed, not just the name. The name is still recognised, which is
  what lets the screen say "that copy is older" instead of "something arrived
  that is not a session". Discovery *is* compatible: an older copy still shows
  up in the list.
- **Settings → SHARING `[G]`** — readings a second, only-while-on-track, the
  quiet timeout, being findable, and whether a session is accepted from the
  whole network or only from this machine.
- **`lan_probe`** — a probe that says which of the four halves of the network is
  at fault: this machine's address, the port, the group, and whether anything is
  arriving. `docs/lan.md` is the walkthrough, with its real output in it.

### Fixed

- **The tyre pressure a car is judged against is its own class's.** Reported on
  Overtake: "this app will always give you false information ... esp when it
  comes to tyre pressure". Every car was held to one figure — 27.5 psi, which is
  a GT3's — so a single-seater sitting exactly on its own 21 psi was told to
  inflate all four, on every lap, and the alert band it was outside was a band
  it should never have been inside. The class table has carried a hot pressure
  per class since v0.4.0 and the window's PRESSURES view was already reading it;
  the advice was the half that was not. The alert band moves with the target,
  and a number the driver typed still outranks the table.
- **A car with no wing is no longer told to change one.** From the same report:
  "I'm setting up a road car, and its telling me to adjust front downforce."
  Road and vintage cars now get the mechanical half of the same fix — softer
  front springs or anti-roll bar for understeer, softer rear for oversteer —
  and nothing is invented to fill the gap. Advice about a part the car does not
  have is worse than no advice: it is the line that makes somebody stop
  believing the other seven.
- **The camber advice no longer contradicts itself.** Told to add negative
  camber on a car already at -3.5°, a driver would read the reason first — and
  it said "the outer shoulder is not being loaded through corners", which is the
  reason to take camber *out*. Too little negative camber means the tyre stands
  up and the outer shoulder takes the load; that is what it says now, in the
  same words the lap debrief has always used. The message names the edge as
  well: "outer edge hotter" or "heated too evenly", rather than "contact patch
  inefficient" beside a number the reader had to interpret.
- **`engineer_probe` prints the tread it judged.** Inner, middle, outer, the
  inner-minus-outer that every camber verdict is made of, and the camber the
  wheel is running. When that advice was questioned there was no way to ask the
  program what it had *read* — only what it had concluded.
- **A lap saved by an older release loads again.** Selecting your own reference
  lap could answer "not a saved lap: missing field `rpms`". That field was
  added to a sample and not to the format's rules, so every lap saved before it
  stopped opening — and the laps most worth keeping are the oldest ones. `x`,
  `y` and `rpms` default now, and the rule is written where the next field will
  be added: one that arrives after the format shipped defaults, the ones that
  were there from the first version do not, so a genuinely wrong file still
  fails rather than loading as a lap of zeroes. The regression test uses the
  actual file that failed.
- **The demo fills the Analysis tab.** It built one lap, and that tab is the
  half of this program that is *about* comparing: with a single lap the picker
  had one entry, there was no reference to overlay, the sector table had
  nothing to subtract and the delta was flat. Five laps now, a second and a
  half apart and slower in the corners rather than everywhere.
- **An empty mapping is no longer read as a running game.** On Linux the bridge
  creates the shared-memory pages when it starts and leaves them when the game
  quits, so a reader gets a `Reading` of zeros whether or not anything is
  running. `games::Reading::car_is_loaded` is the shared answer — the car's
  name or its rev limit, not the status, because Assetto Corsa reports
  `Status::Off` in the menus and in the garage. A watched session obeys the
  same rule: a friend who has not started their game reads as waiting rather
  than as a nameless car at 0 km/h.

### Changed

- **The summary receiver is gone from the terminal.** Two sockets cannot hold
  one port, and of the two the session is the one worth having.
  `broadcast::receiver` is untouched in the core for relays and for anything
  outside this project, and `broadcast_to` still sends the summary alongside.
- The settings categories, their captions and the letter that opens each are one
  list now. The footer's `[A/S/D/F/G/H]` is built from it, so it cannot go stale
  the way `[A/S/D]` did twice.
- **Sharing and listening each have a switch of their own**, so turning either
  off keeps the address it was using rather than making somebody type it again
  next time.
- **A receiver reports the port it actually got.** Asking for port zero means
  "any free one", and a screen has to be able to say which one that was.
- The hint check walks the tab strip rather than a list of nine tabs written
  out by hand — a tenth added to the program and not to the test is exactly the
  failure that test exists to catch, one level up.

### Known

- **Both machines have to be on 0.4.5 to watch each other.** There is no
  half-working mode with v0.4.2, and the screen says so by name rather than
  calling the datagram noise.
- **A whole reading is 1917 bytes**, which is two IP fragments rather than one.
  On a switched network that is nothing; over a mesh VPN it is why the rate is
  a setting and why the LAN screen counts the readings that never arrived.
- **Assetto Corsa Competizione's advice thresholds are still Assetto Corsa's.**
  Camber and tread verdicts are withheld there and cannot be wrong; the brake
  and pad numbers are owed a driven stint. `docs/plan-acc.md` §10 is the item,
  and it is why the graphical front end still offers one game.

## [v0.4.2] - 2026-08-24

A patch, and the frame does not change — every `shm-bridge.exe` and every
installed panel from v0.4.0 onward keeps working, and nobody has to fetch a
bridge.

Most of what is fixed here looked like something else while it was happening:
laps that vanished, a reference lap that made no sense, advice about a race
nobody was running. Three of the additions are measurements this core could
have made all along and never did.

### Fixed

- **Saved laps no longer depend on which folder the program was started from.**
  `saved_laps/` was a path relative to the working directory. The terminal is
  started from the folder it was unpacked into, a graphical front end from a
  desktop entry whose working directory is your home — so the two wrote to
  different places and neither could see the other's laps. There is one store
  now, beside the settings and the records, and laps from earlier releases are
  moved into it once, at startup.
- **A lap is written atomically.** Everything else that saves your data here
  already was; a lap went out through a plain write, which returns before the
  data is on the disk. A crash or a power cut left a file that failed to parse
  on the day you wanted it.
- **Two laps to the same thousandth no longer overwrite each other.** The name
  was the car, the track and the lap time, so driving the same time twice
  silently replaced the first one. The date is in the name now.
- **A car or track with `:`, `?`, `*`, `"` or `|` in its name saves.** Spaces
  and slashes were handled; the rest of what Windows refuses was not, and the
  save failed with an error about the file system rather than about the name.
- **Changing car or track without restarting kept the old session.** The two
  were read once, when the connection was made, and the shared memory stays
  mapped when you go back to the menu — so laps in the new car were recorded
  under the old car's name, your personal best went into the wrong car's
  record, the analysis compared a GT3 against a lap set in a Miata, and the
  circuit length measured at Spa was used for laps of Monza. A blank frame,
  which both games publish at a menu, is not treated as a change.
- **A lap the game invalidated could become your best lap and your record.**
  The best *sectors* always skipped invalid laps; the best lap and the saved
  personal best did not, so on Competizione a cut lap became the reference
  everything later was compared against — and it outlived the session in
  `records.json`. Assetto Corsa reports no validity, so nothing changes there.
- **A Cup car was judged against GT3 numbers on Assetto Corsa.** The car's id
  says `cup` and the rule for it existed, but the game's own tags are checked
  first and Kunos tags the 911 GT3 Cup `#GT3` — so the rule was unreachable on
  the one game that has tags. A Cup car ran against a GT3's tyre window and
  brake ceilings.
- **The engineer told you to save fuel in practice.** The "you will not reach
  the finish" check fired in any session with a clock, which is every session.
  Practice, qualifying and superpole have no finish to be short of. Running the
  tank dry is still warned about everywhere.
- **A setup is written atomically.** Saving into the game's own setup folder
  used a plain write, so an interrupted save left a correctly named setup with
  half a file in it — found in the pits.
- **Eight security advisories, five of them in the code that downloads
  software.** reqwest 0.11 pinned hyper 0.14, h2 0.3 and rustls-webpki 0.101 —
  including two bugs in how a certificate's name constraints are checked and a
  panic reachable while parsing a revocation list. An update channel is a way
  of running chosen code on your machine, and the part of it that decides who
  it is talking to has to be right. Also memmap2, which maps the simulator's
  shared memory, and anyhow.

### Added

- **Where the time went, along the lap.** `corners::delta_trace` gives time
  gained and lost against a reference lap sampled at the lap's own points —
  what a racing line coloured by time rather than by speed is drawn from. It
  agrees with the corner decomposition at the line by construction, so a
  coloured map and a table of corners cannot tell you two different stories.
- **Braking, measured.** Every corner now carries its braking zone: where it
  started and ended, how long it lasted, the hardest the pedal was pressed, the
  strongest deceleration reached, and the trail — timed from leaving peak
  pressure rather than from reaching it. Against a reference lap: how much
  harder the car was stopped, how much longer the zone was in metres, and how
  much longer the driver stayed on the pedal. A corner taken flat has no
  braking rather than a braking of zeros.
- **Competizione's circuit measures itself.** ACC publishes no track length, so
  every answer this program gives in metres was withheld on it — no "braking
  14 m earlier", no corner distances. The car's own distance travelled between
  two crossings of the line is the length of the lap between them, and both
  games already published that and nothing had ever read it. It is a
  measurement and is marked as one: a published length always wins, nothing is
  reported until the car has been round, and a lap outside 500 m to 30 km is
  not believed.

### In the terminal

- **The delta graph was shifted.** It resampled both laps onto
  a grid and compared sample *i* of one with sample *i* of the other, which is
  the same place on the track only if the two traces start at the same
  distance — a lap from a standing start and a lap joined at speed do not. The
  line is interpolated at matching distances now, and a stretch the reference
  never covered is missing from it rather than drawn flat at zero.
- **Braking, on the worst corner.** Beside "braking 14 m later": how much
  harder the car was stopped, how much longer the braking zone was, and how
  much longer you stayed on the pedal after peak pressure.
- **The Analysis screen says when the metres were measured rather than
  published**, which on Competizione they are.

### For anyone building on it

`ac_core::laps::LapStore` is where a saved lap lives — save, list, load,
delete, and the migration. A front end that still writes `saved_laps/` itself
is writing somewhere its user cannot find.

## [v0.4.1] - 2026-08-18

Five fixes, all of them the program reporting something nobody measured. Four
were found by driving Competizione for the first time; one of them has been
wrong on Assetto Corsa since v0.4.0.

### Fixed

- **One long slide was counted as hundreds of separate incidents.** The
  counters added one per sample, so "Oversteer: 1454x" and understeer at 1105 a
  lap could arrive for the same lap — one condition, counted twice. An episode
  is counted once now, when it starts.
- **A symptom was blamed on the driver even when the driving never varied.**
  The car-versus-driver rule has two halves and only one was checked, so four
  laps driven to the same time came out as "the driving" — the one thing it
  cannot be.
- **The engineer said nothing at all for the first three laps.** It still will
  not say *whose* a symptom is before it has a stint, but it reports what
  happened from lap one. A two-lap sprint was silent.
- **"Bottoming out" was warned on every lap of Assetto Corsa.** Ride height is
  in metres and the threshold was written in millimetres, so an ordinary 62 mm
  read as under the floor — and printed itself back as "0 mm".
- **Ride height, tread temperature and wind were drawn as zeros on
  Competizione**, which the game does not publish. Ice-cold tyres and a car on
  the tarmac are plausible readings, which is what made them worse than an
  error. All three say "not measured" now, and the launcher lists them.
- **A telemetry page left by an earlier run could be read as a live session.**
  The Proton helper sized the file it created and never cleared it. Zeroed, it
  reads as "waiting" — which is what it is.

### Changed

- The Windows build is now **run** in testing, not only compiled:
  `./tools/test-windows.sh` puts the whole suite through Wine.
- Removed a "car control" score that was computed every lap and shown nowhere.

### Linux and Steam Deck

The Proton helper changed. After updating, press **[B]** on the launcher's
overlay card to fetch the matching `shm-bridge.exe` — it is published with this
release.

## [v0.4.0] - 2026-08-18

**The point:** a second simulator, and an engineer that knows what car it is
looking at.

### At a glance, everything since v0.3.6

- **Assetto Corsa Competizione is read.** Its three shared-memory pages, pinned
  to a recorded GT3 session at Spa rather than to a header file. Dashboard,
  tyres, brakes, fuel, strategy and lap analysis all work on it.
- **Which simulator is a choice on the launcher**, not a guess — `GAME: < … >`,
  on every platform, with a list of what that game can and cannot measure.
- **The wrong parser can no longer attach.** Both games publish under the same
  three names; each reader now refuses pages that declare the other's version.
- **The engineer judges a car against its class.** GT3, GT4, Formula, touring,
  road — tyre windows and per-axle brake ceilings from published operating
  ranges instead of one band meant for road cars.
- **Brake pad and disc wear**, on the game that measures it, in place of the
  tyre wear it does not.
- **Track limits**: a lap the game called invalid is stored as invalid.
- **The Proton helper no longer blocks the game from starting.** It comes up
  when you press START and goes away when you return to the launcher, and it
  mirrors pages the game already owns — so the order you start things in
  stopped mattering.
- **Corner-by-corner lap analysis**, confidence beside every line of advice,
  car-versus-driver over a stint, and a cause/effect/check chain on every rule.
- **Licence: MIT → AGPL v3** from this release. v0.3.6 and earlier stay MIT.
- **The name is Pro Engineer.** It read "AC Pro Engineer", which stopped being
  true the moment it read a second game. Nothing about an install changes: the
  binary, the panel's folder and the shared-memory names are what the game and
  Custom Shaders Patch look for, and renaming those would break every existing
  install for a word.

Everything below is the detail.

### 🏎️ The engineer knows what car it is

- **Tyre and brake thresholds come from the class of car.** One band —
  70–105 °C tyres, an 800 °C brake ceiling — was doing for a Formula car and a
  Fiat 500 alike, which is why so little was ever said: a GT3's 520 °C fronts
  never reached it and a Formula car's cold tyre never fell below it. Classes
  are read off the car's id and, on Assetto Corsa, the game's own tags; the
  windows come from published operating ranges, with the sources in
  `docs/plan-0.4.0-car-classes.md`.
- **Brake ceilings are per axle.** Fronts do the work; one number for four
  corners is either too low for the fronts or blind to the rears.
- **An unrecognised car keeps your own settings**, and so does any threshold
  you have set yourself. Only untouched defaults are replaced.
- **Tyre temperature is judged on whatever the game measures** — the tread mean
  where there is one, the core where there is not — and the verdict says which.
  Competizione used to get no word about tyre temperature at all.

**The point:** the Analysis tab drew what happened. It says **where** now, and
how sure it is.

### ⚖️ Licence: MIT → AGPL v3

The project is licensed under the **GNU AGPL v3** from this release onward.
Nothing changes for anyone using the application: it is free, it stays free,
there is no account and no paid tier. What changes is what may be done with the
source.

- **Using it, and changing it for yourself, is unrestricted.** The licence
  conditions passing a copy on, not what runs on your own machine.
- **Publishing something built on it** now requires that your source is open
  too, under the same licence, with this project credited. Under MIT it did not.
- **Keeping your own source closed, or selling a product with this code inside
  it**, needs written permission first — rgoshbbb@gmail.com. There is no price
  list; terms are per case.
- **v0.3.6 and every release before it stay MIT, permanently.** That grant
  cannot be withdrawn, and `LICENSE-MIT-HISTORICAL` keeps its terms. The AGPL
  applies to everything committed after `9ba92a3`.
- **`shm-bridge` is untouched.** It is a fork of poljar's work and keeps its own
  MIT licence.

`LICENSING.md` is the plain-language version — what needs asking, what does not,
and what happens to a closed product found shipping this code without asking.
`CONTRIBUTING.md` covers the sign-off patches now need, and why.

### 🏁 A second simulator: Assetto Corsa Competizione

**Telemetry from ACC arrives.** Its three shared-memory pages are read, turned
into the same neutral reading Assetto Corsa produces, and every screen, the
analyser and the engineer work on it unchanged — none of them knows which game
it is looking at.

- **The layout was measured, not transcribed.** 337 seconds and 8376 samples of
  a Huracán GT3 EVO at Spa, recorded off a running game under Proton, with what
  every four-byte word did over the session. That recording is in the
  repository and it is what the tests assert against: 4.24 litres a lap that
  the tank divides by to give the 14.6 laps the next field holds, 520 °C front
  brakes against 257 °C rear, pad and disc thickness in millimetres.
- **The wrong parser can no longer attach.** Both games publish under the same
  three names — `acpmf_physics` and the rest — and on Linux they mirror into
  the same `/dev/shm` files, so a reader on the wrong pages gets numbers rather
  than an error. Each now refuses a page that declares the other's
  shared-memory version, on connecting and on every tick.
- **What ACC does not measure, it says so.** No tyre wear and no tread
  temperatures across the tyre, so the wear advice and the camber advice stay
  silent on this game instead of reporting four unworn tyres as four destroyed
  ones. The launcher lists what the chosen game reports before you start, so
  advice going quiet reads as a property of the game.
- **Tyre temperature falls back to the core where a game measures no tread.**
  Every screen averaged the three tread readings, which on ACC are zero — so
  four tyres read 0 °C, which is not a gap but a confident wrong answer in the
  direction of "stone cold". The core temperature is a real reading of the same
  tyre and is what is drawn now. The advice that rests on the tread stays
  silent, because inner minus outer has no substitute.
- **Brake wear advice, on the game that measures it.** ACC publishes what is
  left of the pads and discs in millimetres, per corner, and the engineer reads
  it: pads low, pads done, disc thin — with the same chain every other rule
  carries, and a check a driver can take off this screen two laps later. It is
  the trade the two games make, and neither gets the other's rule.
- **A lap the game called invalid is stored as invalid.** ACC reports track
  limits; Assetto Corsa never has, so every lap there was treated as clean —
  which was the absence of a verdict, not one. An invalid lap now sets no best
  sector.
- **Track grip stopped being invented.** ACC does not publish a grip figure, and
  the missing zero was read as the greenest track there is: the cold-pressure
  target quietly gained 0.3 psi on every lap of every session. The Strategy tab
  says "not measured" now, and the calculator adds nothing.
- **No setups on ACC yet, and no in-game panel ever.** Its setups are JSON whose
  numbers are clicks rather than units, and the click-to-value mapping differs
  per car — writing that reader from memory of the format is the mistake the
  recording exists to prevent, and there is no ACC setup file to pin it against
  until one is saved in the game. The panel is a Custom Shaders Patch app, and
  CSP is an Assetto Corsa mod.
- **The simulator stands in for either game.** `simulator acc` publishes
  Competizione's pages — the same drive, in that game's layout, with the arrays
  it does not publish left at zero. `engineer_probe` takes a game as an
  argument and reads it through the registry, so the advice can be read against
  the numbers that produced it on both.

**Which simulator is a choice now, on the launcher** — `GAME: < … >`, on every
platform. It used to be detected, and detection is the wrong tool for this
pair: the Linux bridge has to be running inside one game's Proton prefix
*before* that game starts, so there is no process to detect yet, and both games
publish under the same names. A wrong answer costs a bridge in the wrong
prefix and an engineer running the other game's thresholds. The row also says
what the chosen game can and cannot measure, so advice going quiet reads as a
property of the game rather than as a broken feature. Choosing another game
restarts the bridge in its prefix.

**One thing is still owed, and it is named here rather than left to be found.**
The engineer's temperature thresholds were chosen against Assetto Corsa's cars
and have not been read against a stint on a GT3 — the brake alert sits at
800 °C where ACC's carbon runs at 520, so it is likelier to stay quiet than to
cry wolf, and the brake-wear thresholds are millimetres that want the same
check. `docs/plan-acc.md` §10 is the list, and `engineer_probe` is how it gets
done: every line of advice printed next to the numbers that produced it.

### ✨ Added

- **A CORNERS sub-tab: where the lap actually went.** Corners are found in the
  trace — a stretch where lateral load stays up long enough to be a corner
  rather than a kink — so it needs no track data and works on mods. Each is
  charged the track from its own entry to the next corner's entry, which is
  where a bad exit is paid for, and the per-corner deltas plus the run to T1 add
  up to the lap's own delta. The worst corner is pulled apart: braking point in
  metres, entry, minimum and exit speed, throttle timing after the apex.
- **`F` hides everything that cost less than a tenth.** That filter is the
  point — twenty corners with a number beside each is another table to read.
- **How sure the engineer is**, beside every line of advice rather than after
  it: a count of corroborating observations and their spread, not a number
  picked while writing the rule. One observation is never confident however
  extreme, and four that cancel out are Low rather than a balanced car.
- **The car or the driving, over a stint.** A car that understeers does it on
  the lap you got right and the lap you got wrong; a mistake follows the
  driving. **It refuses to answer below four laps**, which is the feature and
  not a limitation — the wrong answer here sends somebody to change a setup that
  was never the problem.
- **What a setup change did**, measured against the laps either side of it —
  and, in the same breath, everything else that moved at the same time. It never
  claims a cause: the tyres are always older and the track is never the same
  temperature, and a driver told "the ARB gained you 0.2 s" has been misled by
  their own tooling.
- **Advice carries a chain** — cause, effect, and *what to look at next time to
  know whether it worked*. Every rule with a mechanism now states one:
  pressures, tyre temperatures, wear, brakes, brake bias, camber, bottoming,
  rake, force feedback, coasting, understeer, oversteer and over-rotation.
  `confirm` is the field the idea rests on — advice nobody can check is not
  advice — so it names something a driver can actually go and look at, in the
  units they chose.

  **The two fuel rules deliberately have none**, and that is a finding rather
  than an omission: "the fuel will not last" is arithmetic on what is in the
  tank, not a mechanism, and its check is the same number a lap later, already
  on the screen. A chain there would be three fields of ceremony making the
  advice look better researched than it is.

  A third state is also deliberate. A rule that can explain itself but counts
  one whole-lap number rather than several agreeing observations carries a chain
  with **empty evidence** and keeps its hand-picked confidence — one counter is
  one observation however large it gets, and feeding it to the evidence model
  would dress a single number up as corroboration.

  Two rules were sharpened on the way. **Bottoming now knows which corners**
  grounded rather than only that one did — the loop stopped at the first, which
  was enough to raise the alert and not enough to say anything about it — and
  the wear rule says *laps left on the worst corner* where it used to leave a
  percentage, because a percentage is not what a driver deciding whether to stop
  needs to hear.

### 🔌 For anyone building on it

- **The other end of the UDP feed.** Set `overlay.receive_from` and this shows
  another machine's telemetry and *their* engineer's advice in your own panel.
  One network only — two houses behind two routers is NAT, which needs a relay
  that is not built. No discovery and no championship mode: you type an address.
- **A frame knows when it is not yours.** A new flag, which costs no frame
  version, so a lap counter about a car you are not sitting in cannot be
  mistaken for your own telemetry gone wrong.

### 🗑 Removed

- **Attributing a change to a setup**, which was written and then cut before
  release. It rests on identifying the loaded setup, and Assetto Corsa publishes
  fuel, brake bias, pressures and camber and nothing else — so two setups
  differing only in a roll bar are indistinguishable, which is exactly the
  change the feature existed to measure. Worse, fuel burning off mid-stint could
  make a *different* saved setup start matching and invent a change that never
  happened. A feature that misses the real thing and occasionally reports a
  false one is worse than no feature. It comes back when the setup can be
  identified rather than guessed.

### 🐞 Fixed

- **The screenshot mock filled `distance` with metres where AC publishes a
  normalised 0..1.** Every consumer of a trace read that as three thousand
  laps — the delta graph resampled to a ceiling of 1.0 and drew a single
  sample.
- **The POST-STINT column had never been screenshotted**, so it went out
  unreviewed release after release.
- **Confidence markers drew as a dash.** 🟢🟡🔴 are recent enough that the
  terminal font renders all three identically; filled, half and hollow circles
  carry it without needing colour.

## [v0.3.6] - 2026-08-10

**The point:** the panel could tell you what was happening; it had nothing to
say about the lap you had just finished. Now it does, with the last three laps
to page through.

> The frame changed, so **Linux needs a matching `shm-bridge.exe`** — **[B]** on
> the launcher's overlay card fetches one. Everything else is optional and off
> until you turn it on.

### ⚠️ Breaking

- **Overlay frame version 6**, 712 bytes to 2484, so **`shm-bridge.exe` has to
  be updated on Linux**. Everything new is appended — no existing offset moved,
  and a panel or bridge one version behind misreads nothing, it simply does not
  see the debrief.

### ✨ Added

- **A lap debrief in the game.** Its own window: what the engineer made of the
  lap you have just finished — pressures and temperatures against your own
  windows, camber per axle, brakes, and how the lap was driven. `<` and `>` page
  through the last three laps. Eight lines per lap rather than four, because a
  lap can go wrong in more than four ways at once and whatever came fifth used
  to be dropped silently.
- **Sector times against the session's best.** Four tenths spread across a lap
  is a shrug; four tenths in sector three is a corner to go and look at, and a
  lap time on its own cannot tell them apart.
- **What is left**: laps of tyre life in the worst corner, laps of fuel, and how
  long you have been on this set of tyres. All three existed already and only
  ever reached the terminal — which is on the other monitor with a helmet in the
  way.
- **Compare against your best lap, not just the one before.** People race their
  own best; the lap before is what says whether the last change helped.
- **Inner / middle / outer tyre temperatures** under each corner, coloured by
  the spread rather than the heat: a tyre can be in its window and still riding
  on one edge. Off by default.
- **Settings of its own** for all of it — how many lines (zero switches the whole
  thing off), what to show, whether a finished lap pulls the window back to it,
  and its own look: backing plate from transparent to solid black, text size,
  line spacing, a rule between lines, upper case. The window scrolls, which it
  needs to: eight lines plus a header plus sectors do not fit a window sized for
  four.

  Assigning a wheel button to the paging was in this release and has been taken
  out again: the binding was written into Assetto Corsa's own `controls.ini`
  correctly and the press never arrived back. It returns when it works, rather
  than shipping as a control that looks bound and does nothing.

### 🐞 Fixed

- **The camber verdict in a debrief was backwards half the time.** The lap
  summary took the temperature spread's magnitude and threw its sign away, so a
  front tyre whose *outer* edge ran 13 °C hot — a car short of negative camber —
  was told to take camber out. There is a test for each direction now.
- **The terminal and the panel gave different advice about the same lap.** The
  post-stint column computed its own verdicts, in three hundred lines where the
  analysis and the spans that drew it were the same code, and the two had
  already drifted. One implementation now, 311 lines lighter, and a clean lap
  says so instead of leaving an empty column that reads as "it did not run".
- **A lap that published nothing says nothing.** Every average reads zero on a
  session that ended before the analyser had anything to average, and zero
  pressures are not flat tyres.
- **Four corners of one problem are one line** in the lap summary too, the way
  the live advice has been since v0.3.5.
- **`Wear:`, `T:` and `B:` were English in both languages** — the only words in
  the panel that were, sitting under every corner where they are hardest to
  miss.
- **A spent GitHub allowance said "403 Forbidden"**, which reads as a permission
  problem and sends people looking for a token they do not need.
- **The LuaJIT harness reported success on a panel that failed to load.**
- **`README.txt` described an archive that no longer exists** — it was written
  for a Windows-only bundle while the published one holds both builds and the
  bridge.

### 🧱 Under it

- **The core reads the game.** The shared-memory reader lived in the terminal,
  so a user interface owned the connection to the simulator. It is
  `core/src/games/assetto_corsa/` now, behind a `Source` trait, so a second
  simulator becomes a folder beside it rather than conditionals through the
  middle of the engineer. The panel moved to `assets/frontends/csp-panel/`: it
  is the Assetto Corsa front end, not "the overlay".
- **The computed frame goes to a list of sinks** rather than to one hard-wired
  writer, and the producer never waits for any of them — a sink that fails is
  dropped rather than allowed to stall the loop feeding the driver's overlay.
- **A raw UDP feed, for anyone who wants to write a front end.** Set
  `overlay.broadcast_to` and the computed frame goes out as JSON. That is all it
  is: **nothing ships that reads it, and there is no spectating, no LAN mode and
  no relay** — this is a documented hook and an address to point at, off unless
  you set one. `docs/ARCHITECTURE.md` says where it is meant to go.
- The lap summary is **data now, not five hundred lines of ratatui**:
  `debrief::debrief(&LapData, &AppConfig) -> Vec<Recommendation>`, which is
  exactly why the panel had never had a word to say after a lap.

## [v0.3.5] - 2026-08-08

**The point:** the in-game overlay stopped being "the panel that sometimes
works". It opens before the race and in the pits, keeps its settings when you
close its window, and shows up to eight lines of advice instead of four. There
is one overlay now rather than two. In the terminal, every key does what the
screen says it does, and every one of them can be rebound.

Run in a real session on Linux (Proton) and on Windows 10.

### ⚠️ Breaking

- **The overlay frame grew from 440 to 712 bytes** (version 5, eight advice
  slots). On Linux this means **`shm-bridge.exe` has to be updated**: an older
  bridge maps too few bytes, CSP silently refuses the mapping, and the panel
  waits forever for an application that is running. Press **[B]** on the
  launcher's overlay card to fetch a current one, or **[C]** for a report on
  which of the three pieces does not fit.
- **F10 and F11 are no longer bound to anything**, and the `--overlay-test-*`
  flags are gone.

### ✨ Added

- **The panel works outside a session** — in the garage, in the pits, before the
  green. It now tells *waiting for the car* apart from *waiting for AC Pro
  Engineer*; it only ever said the second, which sent people hunting for a
  broken bridge that was fine.
- **Up to eight lines of advice**, with a slider for how many to draw and the
  number the application actually sent printed under it.
- **Rebind any key** — a KEYS category in Settings, stored as text in
  `config.json`, working on both keyboard layouts.
- **A `Changed` tab in the panel's settings**: everything that differs from the
  defaults, what it was, and a reset beside each line. The setting making the
  panel look wrong is the one you do not remember touching.
- **New advice is drawn differently** from advice that has been on screen for
  four laps.
- **`[C]` — the whole overlay diagnosis, in the application.** *Why is the panel
  blank* is the question this program gets asked most; it used to have one
  answer, and it was a `cargo` command.
- **`shm-bridge.exe --verify`** opens the mapping with exactly the call CSP
  makes and prints what is inside it.

### 🗑 Removed

- **The desktop overlay on F10 and its control centre on F11.** There were two
  overlays. That one had no implementation on Linux at all, and on Windows it
  drew a worse copy of what the CSP panel already draws — it did not survive
  exclusive fullscreen, never appeared in VR, and was invisible to AC's own
  screenshots. About 1,500 lines went with it.

### 🐞 Fixed

- **The panel now really does install itself.** Two separate reasons it did
  not. Windows detection started from two literal paths under Program Files and
  read Steam's library list only out of a root found that way, so a machine
  with Steam anywhere else had no libraries at all and the game was
  unfindable — it asks the registry first now, then the environment, then every
  mounted drive, and it will also find a copy that is in no Steam library.
  And the install was attempted once, while the application was starting, and
  never again: whatever went wrong that one time meant no panel for the rest of
  the session, recorded in a log file and nowhere anyone would look. It is
  retried when Assetto Corsa starts, and a failure now says so on the launcher
  card in the operating system's own words.
- **The panel forgot everything.** Closing its window unloaded the script, and
  the settings table was CSP's storage proxy rather than a table — so a ticked
  box was not merely unsaved, it was lost on the next frame. Settings are also
  written to a plain file now, which makes "did it save" a question with an
  answer.
- **The keys the screens named.** Hints promised keys that reached no handler,
  headings named function keys the tabs were never on, and the launcher listed
  two of its six keys. Every hint, heading and help page is printed from the
  bindings now, and a test walks all nine tabs to keep it that way.
- **`[B]` fetched the newest published bridge**, not the one built for this
  release — and then reported "nothing to fetch", which is indistinguishable
  from everything being fine.
- **Pressing `[B]` crashed the application**, and the Setup Cloud was one
  keystroke from the same crash: a blocking HTTP client built inside the async
  runtime.
- **The engineer said one thing four times.** "FL COLD / FR COLD / RL COLD / RR
  COLD" filled every slot in the frame; it is "All four COLD" now, or "Fronts",
  or "Left side".
- **The camber advice fired on every straight**, four lines at a time, about a
  car with nothing wrong with it — a tyre only says something about camber
  while it is loaded sideways. It is judged over cornering now, and the degrees
  in it come from what AC reports the car is running rather than from a step
  index in the setup file that no reading can turn into degrees. The post-stint
  verdict on it was also backwards half the time.
- **Wear no longer screams on lap three**, and the tyre bars scale to your own
  threshold instead of a hard-coded 94 %.
- **Advice comes in the units you chose.** The pressures printed raw psi to
  someone working in bar.
- Plus the panel's plate, its clipped captions, its overflowing corner
  readouts, the console's `Again` button, a checkout running whichever
  `shm-bridge.exe` was nearest rather than the one built for it, and two bugs in
  the test harness that had been agreeing with a panel that was wrong.

### 🧱 Under it

- **The Lua panel is 19 modules instead of one 2,429-line file** — settings,
  language, theme, layout, formatting, frame, blocks, widgets, console, and one
  file per window.
- **Every picture in the README is generated by the code that draws it**, the
  terminal's and the panel's alike, and there are now pictures of the panel
  itself rather than of a window that no longer exists.
- The README was rewritten: installation per platform, every screen, the full
  key table, every command-line flag, and a troubleshooting section for the
  overlay.

## [v0.3.4] - 2026-08-05

> ### ⚠️ The overlay in this release is a DEMO
>
> A preview, not a finished feature. It is published so that it can be checked
> on real machines, which is the one thing that cannot be done while developing
> it.
>
> - **It has never once been run on Windows.** The tests pass by
>   cross-compilation and clippy is clean against the Windows target, but not a
>   line of it has executed there.
> - **It has not been checked in game by the author of these changes.** The
>   panel is driven under LuaJIT and LÖVE and every `ui.*` call it makes is
>   checked against the installed CSP — that is not the same as a session.
> - Some console captions and the `Wear:`, `T:`, `B:` prefixes are not
>   translated yet.
>
> The official release comes after real sessions on both systems. Report what
> breaks: the panel's status window now shows every version at once.

**The point:** before this release the overlay could not work for anyone on
Linux. v0.3.3 was tagged eleven minutes before the commit that taught
`shm-bridge` to map the overlay, so every published bridge created only AC's own
pages. Confirmed by scanning the artifact.

### ⚠️ Breaking

- **Overlay frame version 4**: the application's version was added, so the panel
  can tell that the game is drawing an older copy of it. The field is last, so
  no offset moved. The application, the panel and `shm-bridge.exe` have to come
  from the same release; the panel installs itself, the bridge comes from **[B]**
  on the overlay card.

### 🐞 Fixed

- **The panel did not load at all.** `ui.Icons and ui.Icons.Settings` at file
  level: `ui.Icons` only has to be truthy to be indexed, and the table argument
  is built before `pcall`, so `pcall` does not protect it. Every window drew the
  error text instead of the panel.
- **Both developer-mode switches fell through to nil.** `applyDemo` and
  `DEMO_ADVICE` were declared below their callers, which makes them globals to
  those callers. The fourth instance of that trap here.
- **Both of the panel's versions lied.** `manifest.ini` showed `1.0` for eleven
  releases running, and the panel had no version of its own.
- **Both harnesses reported OK on a broken panel** — LuaJIT drew 27 strings
  instead of 140, and LÖVE did not count a load failure as an error.
- **The overlay card clipped its own diagnostics** at 66 columns.

### 🚀 Added

- **The bridge says who it is.** It writes `/dev/shm/acpe-bridge.info` and
  compiles its version into its own binary, so it can be identified without
  being run.
- **The card judges all three pieces**, and **[B]** downloads the published
  bridge, verifying it before it replaces anything. The old one is kept as
  `.previous`.
- **A bridge update check at startup** — it only looks; fetching is a keypress.
  The application's own version is not touched by this path.
- **The panel says the game is holding an older copy of it** and offers to
  restart AC. Switched off in Panel → Blocks.
- **`bridge_probe`** — which bridge is on disk, which is running, and whether
  the overlay can work at all.
- **`--export-overlay <dir>`** — write the panel out for a manual install.
- **`proton-setup.sh` in the archive** — the `protontricks` commands without
  which CSP does not load at all. There are no fonts in the archive and there
  cannot be: the terminal draws with its own font, the panel through CSP's
  DirectWrite, and fonts are installed into the prefix (`corefonts`), which is
  what the script does.


## [v0.3.2] - 2026-08-04

A small follow-up to v0.3.1. Four pieces of functionality that were fully
implemented but had no way to reach the user are now wired up, one wrong
number in the analysis tab is corrected, and three things that ran far more
often than they needed to no longer do.

### 🚀 New Features

- **Screenshot the interface with Ctrl+S.** A complete SVG renderer for a
  drawn terminal buffer already existed inside `tui_tester`, where it
  generates the images in the README; the application itself had no way to
  capture what it was showing. Frames are written to
  `<data>/screenshots/<timestamp>.svg` and the path is reported in the status
  line. SVG keeps the text selectable and needs no image encoder.
- **Tyre pressure targets are on screen.** `ColdPressureCalculator` and
  `TyrePressureOptimizer` were both fully implemented in `ac_core` and called
  only by the test suite. A third Engineer sub-tab shows what to set the tyres
  to cold so they reach the configured hot target at the current air
  temperature and track grip, and what each corner's inner-versus-outer
  temperature spread says to change.
- **Frame and tick timing in the footer.** The render loop and the background
  tick thread contend for the same state mutex, so when one stalls it is
  usually because the other holds the lock — and from the outside both look
  identical, because the numbers stop moving either way. The footer now shows
  frames per second and how long ago the tick completed, in red past 500ms.

### 🛡️ Fixed

- **A missing sector split no longer zeroes the best sector.** The analysis tab
  computed each best sector as a plain minimum over the raw values, which
  includes the zeroes left by a lap whose split was never captured and by the
  unused third slot of a two-sector track. One such lap pinned that sector to
  0.000 and made the "Optimal" row a lap time no car could set. The analyzer's
  own `theoretical_best_lap_ms` — which filters those out and had no callers
  outside its unit test — is used instead, and a sector with nothing recorded
  renders as a dash rather than as a time.
- **The config is no longer rewritten on every launch.** The decision to save
  compared the file's text against a re-serialisation, so different
  indentation, a different key order, or a serialisation failure all triggered
  a write. The comparison is now between values, and formatting stops
  mattering. Migration and validation still write, which they must.
- **The mouse is no longer captured.** Capture was enabled at startup and no
  mouse event was ever handled, so the only effect was taking selection and
  copy away from the terminal — which is how anyone gets a lap time or an
  error message out of a TUI and into a bug report.
- **The timing readout stays blank until a frame is measured**, rather than
  reporting a fabricated "0fps" before anything has been drawn.

### ⚡ Performance

- **The delta-versus-best series is cached.** It was recomputed every frame,
  and computing it resamples two telemetry traces — cloning and fully sorting
  up to 7200 points each — to arrive at an answer that cannot change, since
  both laps are finished.
- **Setup folders are rescanned on a ten second heartbeat** instead of twice a
  second. The scan walks three directory trees and parses every setup ini in
  them, for a directory that changes only when the user saves a setup from
  inside the game.

### 🧹 Internal

185 tests, up from 171. The SVG renderer moved out of `tui_tester` into
`ui::screenshot` so the binary and the application share one implementation;
the README screenshots regenerate byte-identical from it.

## [v0.3.1] - 2026-08-03

A bug-fix release, and a large one. Three features that the interface has
always advertised — the version carousel, saving your settings, and the Setup
Cloud browser — did not work at all and now do. Four reachable crashes are
gone. Assetto Corsa is finally found on Linux.

47 commits, 171 tests (up from 130), green on Linux and Windows.

### ⚠️ Read This First

- **Your cold tyre pressure targets will change.** The calculator scales its
  recommendation by `surface_grip`, which used to read a constant `0.0` and
  clamp to a floor of `0.80` — so every recommendation carried the same fixed
  compensation regardless of track state. With real grip being read, a
  well-rubbered track (≈0.94) produces roughly a third of the previous
  adjustment. Numbers will differ from v0.3.0 for the same car and track.
  This is the fix working, not a regression.
- **Any settings you saved before this release were never written to disk.**
  The Settings tab did not persist anything, so it comes up with defaults one
  last time. From now on it saves as you edit.
- **Lap records saved before this release may be missing.** Personal bests
  were compared against the world record rather than your own history, so
  `records.json` only ever gained an entry from someone who had beaten it.

### 🚀 New Features

- **Assetto Corsa is found on Linux.** The install root was probed as four
  hardcoded Windows drive letters, so `content/cars` was never located and
  every car-spec lookup returned nothing. Setups were looked for in
  `~/Documents`, but under Proton the game is a Windows process writing inside
  its own prefix. The new `ac_paths` module walks the real Steam roots
  (`~/.steam/steam`, `~/.local/share/Steam`, Flatpak and Snap homes, Program
  Files on Windows), reads Steam's `libraryfolders.vdf` so a library on any
  drive is found rather than guessed at, and locates the Proton prefix by app
  id. `ac_install_path` and `ac_documents_path` in the config override both.
- **The Setup Cloud browser works.** The Setup tab handled only Up, Down and
  B, so pressing B opened a browser onto a permanently empty setup list with
  no way to install anything — while the tab's own hint line, the help overlay
  and the README all documented `D` to download. Arrows navigate, Enter
  reloads a car, `D` installs, PgUp/PgDn scroll the details. Fetching runs off
  the render thread, so the UI no longer freezes on a five-second HTTP call.
- **Fuel strategy no longer waits on AC.** Every fuel figure was gated on
  `gfx.fuel_x_lap`, which reads zero for the whole of lap one and sits in the
  part of the graphics page not yet confirmed against a live capture.
  Consumption measured across completed laps now fills in, so the strategy tab
  works from lap two regardless of that field.
- **Honest connection status.** The footer distinguishes `LIVE`,
  `AC RUNNING - NO DATA` and `AC NOT RUNNING` rather than collapsing three
  tracked states into ONLINE/OFFLINE. Panels with no telemetry say which it is
  instead of drawing nothing.
- **Richer CSV export.** RPM, lateral G, longitudinal G and average slip were
  being dropped even though the trace carries them — the three things an
  external tool is most often opened for. Files are named after the car, track
  and lap instead of colliding on `lap_3_export.csv`, and a failed export now
  reports itself instead of failing silently.
- **Terminal-too-small screen.** Below 80x20 the app shows its current and
  required size instead of drawing into an area that cannot hold the layout.
  The startup resize is now grow-only, so it stops shrinking the window of
  anyone running maximised.
- **Ghost delta.** The `show_ghost_delta` toggle now selects the delta source:
  with it on, the readout compares against your own recorded best lap through
  `calculate_ghost_delta`, which was fully implemented and had no caller.

### 🛡️ Crashes Fixed

- **Narrow terminals.** Four `Rect` fields in the Setup tab subtracted
  constants from a `u16` width and height. Below 20 columns they wrapped to
  around 65530 and indexed out of the render buffer.
- **Mid-download panic.** The updater's progress bar built its trailing
  segment with `"░".repeat(20 - filled)` on an unclamped percentage, so a
  response body longer than its Content-Length aborted the app while the user
  watched it update.
- **NaN from stale shared memory.** `Gauge::ratio` asserts its input is within
  0.0..=1.0 and `clamp` returns NaN unchanged, so a single garbage float from
  a zeroed `/dev/shm` page took the app down. All nine gauge call sites reject
  non-finite input first.
- **100% CPU from a config file.** `AppConfig::validate` had no caller outside
  its own unit test, so `update_rate: 0` reached `event::poll` and
  `thread::sleep` and spun two cores. Validation now runs on load, and covers
  the pressure targets, alert bands, temperature limits and shift point that
  previously had no bounds at all.

### 🛡️ Things That Silently Did Nothing

- **Version carousel arrows.** `check_for_updates` dropped every release older
  than the running one, so on the newest build the list held a single entry
  and Left/Right had nowhere to move — while the launcher rendered a "you
  won't be able to switch back" warning for versions that could never appear.
- **Update checks after being offline.** The check ran once at startup, so a
  machine behind a captive portal kept an empty carousel for the whole session
  with no way to retry. Selecting the UPDATE item now re-checks, debounced to
  once a minute.
- **Saving settings.** `handle_input` mutated the config and nothing wrote it
  back; `apply_config` had no callers, so changes did not take effect until a
  restart. The `auto_save` and `show_ghost_delta` toggles were read by nothing.
- **Personal bests.** Compared against the world record, and the whole block
  was nested inside a car-specs lookup that always failed on Linux — so no
  record was created, compared or saved there at all, which also left
  `world_record` as None and disabled the off-pace advice.
- **Setup auto-detection.** `match_score` can only produce 0/20/25/30/45/50/
  55/75 and the threshold was `> 60`, so only a perfect three-way match ever
  qualified. One lap of burnt fuel dropped it to 55 and silently blanked the
  "(NOW: x%)" hints in the brake-bias and camber advice.
- **Suspension roll-asymmetry warning.** It compared `avg_ride_height[0]`
  against itself, so the difference was always exactly zero. AC publishes ride
  height per axle, not per corner, so the check cannot be written against this
  data and has been removed rather than left looking functional.
- **Simulator detection on Linux.** `is_process_running` matched only
  `simulator.exe`, but the Linux build is called `simulator`, so the launcher
  waited forever on the platform the bridge exists for.

### 🛡️ Wrong Numbers

- **Driving-style aggression** combined the lateral and *vertical* G axes, so
  a stationary car scored 40% and braking or acceleration was invisible to it.
- **Out-laps scored perfect tyre management.** With no sample above the speed
  gate, pressure deviation computed to 0.0 and the score to a perfect 100 — an
  out-lap rated better than a hot lap, and the advice recommended inflating by
  27.5 psi against a 0.0 psi reading.
- **Mistake counts scaled with Update Rate.** Oversteer, understeer, lockup
  and scrubbing counters were divided by a fixed sample count, so changing the
  rate in Settings halved every score and made laps recorded at different
  rates incomparable.
- **The final sector split raced the lap counter** and could land in the
  following lap. It is derived from the lap time now. `AcStatic::sector_count`
  is honoured too, so 2- and 4-sector mod tracks produce a theoretical best.
- **Fuel targets under-fuelled.** A timed race ends when the leader
  *completes* the lap the clock ran out on, and the lap already in progress
  still has to be finished; the target accounted for neither.
- **Stale fuel warnings.** `fuel_laps_remaining` was never cleared, so
  BOX BOX BOX could fire after a refuel on a value measured before the stop.
- **Torn shared-memory reads.** The physics page is rewritten at 333 Hz while
  ~600 bytes are copied out of it. Pages are re-read when AC's `packet_id`
  moves mid-copy, so a frame spliced from two game ticks no longer reaches the
  jerk accumulators and peak-G tracking as a phantom lockup.
- **Track-map bounds** were serialised as `f32::MAX`/`f32::MIN` sentinels when
  a lap had no usable coordinates, so anything computing `max - min` from a
  saved lap got -6.8e38.
- **Units were ignored.** Target pressures printed a hardcoded "PSI" and
  ambient temperatures a hardcoded "C" whatever the Display settings said;
  alert thresholds printed no unit at all. Tyre temperature *spreads* were
  converted as absolute temperatures, adding a 32°F offset that does not
  belong to a difference. Min Speed was folded from a seed of 999.0, so an
  empty trace displayed "999.0 km/h" as if it were a measurement.

### 🛡️ Keys, Text and Alerts

- The first-run prompt could not be exited with Ctrl+C, q or Esc — the first
  screen every new user sees, and Enter was the only way out.
- F1 did not close the help modal that says "PRESS ESC, ?, Q, OR F1 TO CLOSE"
  in nine places.
- Esc in the analysis load menu quit the whole session back to the launcher,
  while the menu's own footer promised "ESC: Close".
- Held keys were dropped on Windows, which reports them as `Repeat` rather
  than `Press`.
- `S` in the analysis tab saved the fastest lap rather than the selected one.
- Tabs were documented as F1–F9 in nine screen titles, the navigation summary
  and the README; they are 1–9. The footer advertised "[H: Help]" for a key
  that is not handled, and F10 was described as a compact UI mode when it
  toggles the game overlay. Keys documented nowhere — Tab/Shift+Tab, F11,
  Ctrl+L, E, PgUp/PgDn, the A/S/D category switches — are now listed.
- Brake and tyre-temperature alerts pushed a fresh recommendation on every
  frame the condition held — roughly sixty a second per corner, burying every
  other message. They now use the same hysteresis as every comparable alert.
- Status messages never cleared, so "Exported CSV: ..." stayed pinned to the
  footer for the session and a stale message looked like a fresh one.
- Twelve locale keys existed only in Russian; a test now enforces parity. A
  malformed locale override produced an empty dictionary in silence,
  degrading the whole UI to raw key names.

### 🛡️ Data, Shutdown and Security

- **Durability.** The records file, config and CSV export renamed a temp file
  into place without flushing it first, so a power loss could publish a
  correctly-named empty file. Two instances saving at once also shared a temp
  path, which is the one way that pattern corrupts rather than merely loses.
- **Records validation.** A zero or negative lap time was accepted, written to
  disk, then dropped by the read path on next load — which reads to the driver
  as a personal best vanishing between sessions.
- **Crash reports and logs** were written relative to the working directory,
  unwritable when launched from a shortcut or installed under Program Files.
  The crash report was then dropped in silence. A logging failure also aborted
  startup before the TUI was drawn.
- **Stale `/dev/shm` mappings.** shm-bridge's cleanup returned on the first
  failure, leaving the remaining pages behind zero-filled — and the app maps
  those without complaint, reporting a healthy connection to a dead feed.
- **Quitting could hang forever** waiting on a bridge that never acknowledged
  the exit request. Bounded to five seconds, and errors inside that task are
  no longer discarded.
- **A missing `protontricks-launch` was fatal**, so anyone running AC natively,
  through another launcher, or simply reviewing saved laps offline could not
  start the app at all.
- **INI injection.** A newline in a downloaded setup's notes field opened a new
  line in the file AC parses as a car setup, letting a `[SECTION]` be smuggled
  past everything the downloader validates.

### ⚡ Performance

- `is_process_running` reads every process on the system and was called twice
  per frame from the launcher — roughly 124 full process-table scans a second
  while sitting in a menu. Cached for one second.
- Loading a car's cloud setups no longer blocks the render thread.

### 🧹 Internal

- **Shared-memory layout tests** parse graphics, physics and static pages
  captured verbatim from a live AC 1.16.4 session through the same zerocopy
  call the app uses. Previously every test built an `Ac*` value in Rust and
  read it back, so none could detect a mismatch with the game.
- **The test suite now compiles under the workspace edition and lints.** It
  was pinned to edition 2021 against the workspace's 2024 and omitted
  `[lints] workspace = true`, so `unwrap_used` and `panic` were silently
  unenforced across it. Two modules that asserted nothing about this project
  were removed — one never imported the crate under test, the other spawned
  `sh` and checked its exit status.
- **CI builds with `--locked`** and runs on `actions/checkout@v6`, matching the
  release workflow.
- **Version numbers come from the manifest.** The release scripts and the
  generated screenshots hardcoded `v0.2.3`, two releases behind.
- **Screenshots regenerated**, including `Help_Modal.svg`, which was
  byte-identical to `Analysis_Radar.svg` because the tester set a field the
  renderer does not read.
- **The commit convention is written down** in AGENTS.md.

## [v0.3.0] - 2026-08-02

### 🚀 New Features & Enhancements
- **Automated Release Pipeline**: Added `cargo-dist` configuration and a GitHub Actions workflow that builds and publishes Linux and Windows binaries, with shell and PowerShell installers.
- **Continuous Integration**: Added a CI workflow running `cargo fmt --check`, `cargo clippy --workspace --all-targets` and `cargo test --workspace` on Linux and Windows.

### 🛡️ Bug Fixes & Stability
- **In-App Updater Platform Selection**: The updater looked for a `-linux` asset suffix that no release has ever published, so on Linux no update was ever offered. Asset selection is now based on the running OS, rejects artifacts that are not the application (`shm-bridge`, installers, checksums), and refuses to install a build for a foreign platform.
- **In-App Updater Archive Support**: The updater now unpacks the application binary out of release archives (`.tar.gz` on Linux, `.zip` on Windows) instead of only handling bare binaries.

---

## [v0.2.3] - 2026-07-30

### 🚀 New Features & Enhancements
- **Live Micro-Sector & Predictive Lap Time Engine**: Real-time sector split analytics (S1, S2, S3) and predictive delta estimation built into `ac_core::analyzer` and UI tabs.
- **Crash Diagnostic Logging & Panic Hook**: Added custom `std::panic::set_hook` diagnostic logger that captures unhandled exceptions and exports detailed crash trace dumps (`crash_report_<timestamp>.log`) to the logs directory.
- **External JSON Localization System**: Moved all UI translations to external `data/locales/en.json` and `data/locales/ru.json` files with embedded compile-time fallbacks.
- **Linux Bash Build Script (`build_release.sh`)**: Added executable Linux release packaging script for native Linux TUI binaries and Wine/Proton `shm-bridge.exe`.
- **Pixel-Perfect PNG Text Glyph Renderer**: Enhanced `tui_tester` tool with bitmap text glyph rendering for readable English PNG screenshots.

### 🛡️ Bug Fixes & Stability
- **Safe Lock Protection**: Converted `SafeLock` mutex primitives to handle poisoned locks without crashing or panicking.
- **Cross-Platform Compatibility**: Gated Win32 file mapping APIs cleanly under Linux target stubs so `cargo check --workspace` passes without errors on all platforms.
- **Clippy Cleanliness**: Resolved all Clippy warnings and enforced strict workspace linting rules (`unwrap_used = "deny"`, `panic = "deny"`).

---

## [v0.2.2] - 2026-07-30

### 🌟 Features
- Added ratatui TUI dashboard, telemetry analyzer, setup manager, and overlay manager.
- Added cross-platform shared memory reader for Assetto Corsa.
