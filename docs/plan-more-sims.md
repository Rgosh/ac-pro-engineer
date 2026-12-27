# More simulators — the order, and what each one costs

Decided by the owner on 6 December 2026, replacing "no other games for now"
(the launcher's `docs/plan-0.5.9.md` §6, 4 December). Bought for this work:
**Assetto Corsa EVO, Le Mans Ultimate, rFactor 2, Automobilista 2, and a month
of iRacing.** Starts **after 0.6.0** (the voice engineer); nothing here goes
into 0.5.9.

The launcher stays Assetto Corsa's. Every game below is the engineer's: the
core reads it, RG Pro Engineer and the terminal show it, the in-game overlay
draws over it where it can.

## The rule that does not change

`docs/plan-acc.md` is the template, and its two lessons are the whole method:

- **Pin the layout to a recording, never to a header.** Each game is driven
  for a stint with `tools/record-session.sh` (or its equivalent for a game
  that does not publish three fixed pages), and the tests assert against
  those bytes. A header file from the internet is where to start reading,
  not what to trust.
- **"Not measured" is not "measured as zero".** Every capability a game does
  not publish is `false`, and every verdict that rests on it is withheld and
  said to be withheld — on the screen, on the site's `/games/` table, and in
  `capability_matrix`. ACC's thresholds are still Assetto Corsa's (§10 of
  `plan-acc.md`); no new game is "done" while that is true of it.

Per game, the work is the same five steps: **capture → reader and
discriminator → capabilities → thresholds against a stint → the site's
table**. Reading is days; making the advice as good as on AC is weeks.

## The order

| # | Game | How it publishes (to be confirmed by a capture) | Why here | Size |
|---|---|---|---|---|
| 1 | **Assetto Corsa EVO** | Shared memory from Kunos, expected to be close to ACC's | Same family, same audience as the launcher; the reader is the nearest to what exists. The registry entry says to wait for a released build — check what the current build publishes first | M |
| 2 | **Le Mans Ultimate + rFactor 2** | rFactor 2's shared-memory map (the rF2 plugin's format); LMU uses the same engine — whether it needs the plugin or publishes natively is to be confirmed | **One reader, two games.** LMU is where endurance leagues are now | M–L |
| 3 | **iRacing** | The official SDK: one memory-mapped file with a header, variable descriptors and a YAML session string — not fixed pages | The largest paying audience, and the crowded one (Garage 61, VRS, Track Titan, Delta). It will find the wrong assumptions in the boundary, as `roadmap.md` §6 warned. The month's subscription is for the recordings — plan the drives before it runs out. Whether it runs under Proton on the owner's machine is to be checked first | L |
| 4 | **Automobilista 2** | Shared memory in Project CARS 2's format, switched on in the game's options | A live community with few analysis tools; Crew Chief reads it. Not in the registry yet — add a `Planned` entry with what it needs | M |

After these the engineer reads six games — AC, ACC, EVO, LMU, rF2, iRacing —
seven with AMS2. That is the level people expect of a serious tool; more can
wait until these are as good as AC.

## Per game: what to do

### 1. Assetto Corsa EVO

- **First:** start the game, see which mappings appear (`bridge_probe` lists
  them under Linux), and record a stint. Decide from the bytes whether it is
  ACC's layout, AC's, or its own.
- **Discriminator:** it may share page names with AC and ACC; refuse a page
  whose version or size is another game's, as AC and ACC already do.
- **Linux:** the `wineshm` bridge in EVO's own prefix (its own appid), started
  before the game, chosen as `config.game` on the launcher like ACC.
- **Done when:** every screen shows a real number or says EVO does not
  publish it; no advice rests on something EVO does not measure; the overlay
  draws over it.

### 2. Le Mans Ultimate and rFactor 2

- **First:** in each game, find whether the shared-memory plugin has to be
  installed (`Plugins/` and `CustomPluginVariables.JSON`) or the data is
  there already. If a plugin is needed, the program says so and offers to put
  it in place — never silently.
- **One reader:** the same structs for both, the game told apart by its
  process and appid. Hybrid deployment, energy and tyre data are LMU's
  additions to check against a capture.
- **Classes:** LMU's Hypercar, LMP2, GTE/LMGT3 need their own tyre and brake
  windows — the per-class tables in the core grow, they are not copied.
- **Done when:** as for EVO, for both games, with one recording each.

#### What 6 December established on the owner's machine

rFactor 2 moved ahead of EVO by the owner's choice: it goes into **0.5.9**.

- **No telemetry without a plugin.** rF2 ships none that publishes; the
  de facto one is TheIronWolf's rF2 Shared Memory Map Plugin (GPL-3.0,
  3.7.15.1, last released 2023; redistributable with its readme for a free
  program). Downloaded from the author's link and installed into
  `Bin64/Plugins`; the stock files are untouched.
- **Enabled in `UserData/player/CustomPluginVariables.JSON`** — rF2 loads a
  third-party plugin only when told to. Two settings matter:
  - `EnableDirectMemoryAccess` must be **0**: at 1 the plugin scans the game's
    memory for patterns the current build no longer has, and the game dies
    with a C++ exception at startup.
  - **`TrackIR_rF2_Plugin.dll` must be `" Enabled":0`** — it is a stock
    plugin, and under Proton (no TrackIR driver) it crashes the game at
    startup the same way. Disabling it there leaves the game's files alone.
- **Each mapping is 8 bytes larger than its struct**: a version block
  (`mVersionUpdateBegin`, `mVersionUpdateEnd`) comes first. A bridge that
  creates them 8 bytes short is mapped by nobody — the plugin gives up
  silently after its first log line. The sizes, from the plugin's own log:
  Telemetry 241680, Scoring 75312, Rules 45272, MultiRules 39792,
  ForceFeedback 16, Graphics 272, PitInfo 340, Weather 632, Extended 10152.
  `wineshm`'s `rfactor2` preset (one page, 1 MB) is wrong and needs these.
- **Bridge before the game, but not before Steam's first-run install** — the
  DirectX install script hung while a bridge held the prefix. Once installed,
  the AC order works: bridge, then game, and the plugin opens the bridge's
  sections ("owned").
- The prefix is Proton Experimental (11.0), which Steam chose; it runs.

- **Read since 7 December** (`core/src/games/rfactor2/`): the player's car
  out of the telemetry and scoring pages, with a tear check on each page's
  version block, and the bridge given the plugin's nine sections for appid
  365960 (`overlay::bridge::pages_for`). Pinned to two recordings of a
  Corvette C6 at Monza: two timed laps by the owner (2:16.652, 2:04.039), an
  out lap, and the AI.
- **What the recording taught:** the tread triplet is left/centre/right, so
  inner is the right-hand sample on the left wheels; sector 0 is the last;
  sector 2's time is cumulative from the line; the lap distance is negative
  on an out lap until the line; brake temperatures are Kelvin whatever the
  header says; and **with the AI driving, every tyre temperature and
  pressure is zero** — the reader then calls the session off and withdraws
  the tread temperatures.
- **Since, for 0.5.9:** the terminal and RG Pro Engineer both offer it;
  what it does not publish is said, not zeroed (`aids`, `lap_delta`); force
  feedback from the plugin's own page; the map from the layout's AIW and
  GDB, unpacked with the game's own `ModMgr.exe` on a background thread
  (path, road width, pit lane, DRS); the bridge judged for the chosen game
  (`status_for`); the plugin's four failure modes named on the waiting
  screens, with a button in the window that puts the settings right; the
  class the game names handed to `CarClass`.
- **To check in the game before 0.5.9 ships** — none of it can be checked
  without it:
  1. RG Pro Engineer with rFactor 2 chosen, then the game: one bridge
     starts, Mirrored (the plugin got there first), and the dashboard reads.
  2. The map: the road's edges settle the right way round within a lap, the
     DRS zones and the pit lane sit where they are on the track.
  3. The terminal, the same session.
  4. The waiting screen with the plugin switched off, and the button.
- **Not yet:** a GT3 stint (the Corvette is what the owner had), the plugin
  installed by the program rather than by hand, the eight dent zones mapped
  to damage, setups, encrypted layouts (no map; drawn from the car), and
  thresholds of rFactor 2's own — the advice is per class now, from windows
  measured on Assetto Corsa.

### 3. iRacing

- **First:** check that iRacing and its anti-cheat run under Proton on this
  machine; if not, the work is Windows-only and is tested there.
- **Reader:** the header, then the variable list by name and type (offsets
  are not fixed — they come from the descriptors), then the session YAML for
  the track, car and session. Its own `.ibt` files can be read for laps after
  the fact.
- **Setups:** stay unread (the registry says why); the engineer advises in
  words, without writing a setup.
- **Recordings:** the subscription is a month. Record early: a practice stint
  in a road car and in a GT3 or LMP, on two circuits.
- **Done when:** as above, plus a test that a renamed or missing variable is
  "not measured", not zero.

### 4. Automobilista 2

- **First:** switch shared memory to "Project CARS 2" in the game's options
  and record; the program tells the driver to switch it on when it finds the
  game running with nothing published.
- **Registry:** a new `Planned` entry, then a backend.
- **Done when:** as above.

## Drafted on 23 December, before the games were bought

Readers for all four are in `core/src/games/`, written from each game's
published header. **None has met its game**, so the registry still calls them
planned, nothing offers them, and the rule at the top of this file is
unchanged: a recording pins the layout, and then the entry becomes `Playable`.

| Game | Folder | Where the layout came from | Appid |
|---|---|---|---|
| Assetto Corsa EVO | `assetto_corsa_evo` | Kunos's `SharedFileOut.h`, as dSyncro/acevo-shared-memory keeps it | 3058630 |
| Le Mans Ultimate | `le_mans_ultimate` | Studio 397's header, as TinyPedal/pyLMUSharedMemory transcribes it | 2399420 |
| iRacing | `iracing` | the SDK's header; variables are found by name | 266410 |
| Automobilista 2 | `automobilista2` | the game's `SharedMemory.h` v14, as CREST2-AMS2 keeps it | 1066890 |
| RaceRoom | `raceroom` | Sector3's `r3e.h` 3.6; cars and classes are numbers, named by the game's own `r3e-data.json` | 211500 |

Four more send UDP themselves, so they need no bridge under Proton. Their
option has to be switched on in the game once:

| Game | Folder | Port | Where to switch it on |
|---|---|---|---|
| BeamNG.drive (supported) | `beamng` | 4444 | Nothing with our file in `lua/vehicle/protocols/` of the game's user folder; without it, Options → Other → Protocols: OutGauge and MotionSim, for a dashboard only |
| Forza Horizon 4, 5 | `forza_horizon` | 20440 | HUD settings: Data Out, to 127.0.0.1 |
| DiRT Rally | `dirt_rally` | 20777 | `hardware_settings_config.xml`: `<udp enabled="true" extradata="3" ip="127.0.0.1" port="20777" delay="1" />` |

What 27 December established about rFactor 2, in a race of nineteen Skip Barbers
at Loch Drummond with the game's own driver in our car:

- The gaps to the cars either side came within 0.04 s of the ones worked out
  from the game's own list on average, and within 0.16 s at worst.
- The spotter's sides were right each time a car drew alongside.
- The gear is the game's own: 0 is neutral.
- A car the game drives has nought kelvin on every tyre and nought pressure.

What 27 December established about BeamNG.drive, driven round Hirochi Raceway
by the game's own driver:

- **It goes silent when paused.** Not a packet for as long as the pause lasts,
  so silence from a running game is a pause and not its end.
- **The port has to stay open.** Opened afresh every tick it was closed again
  before a packet could arrive: see `Source::listens`.
- The Linux build writes its whole command line as one word, options and all,
  which is why `process::matches_process_name` looks at the first word too.
- An electric car gives its charge in the place of litres, in kWh. The file in
  the game's folder says nought for it.
- The place round the lap is known from the second lap on: the first whole one
  teaches the road.

What that settled without the games:

- **LMU publishes by itself, no plugin**, and its car, wheel, session and
  scoring structs are rFactor 2's at the same offsets to the byte. It goes
  through rFactor 2's conversion, which is pinned to a recording.
- **AMS2's versions 9 to 14 only add to the end**; one set of offsets reads
  them all.
- **iRacing's live page has the tyres as they were at the last stop.** The sim
  does measure the tread's temperature, the pressure and each wheel's speed on
  the move and writes them, with the car's place, only into its recording
  (`.ibt`, Alt+L in the car). Two real ones are read whole. The one being
  written is read as it grows, beside the page (`iracing/ibt/follow.rs`), and
  that is still to be seen working: whether the sim lets the file be opened,
  and how late its rows are. If it does not, the SDK's own `Restart` command
  closes the file and begins another, which gives the tyres lap by lap.
  Wear is measured at a stop and nowhere else.
- **iRacing says a lap's time up to a second after the line**, and counts no
  lap at the end of the one out of the pits. The first is timed here
  (`iracing/line.rs`), the second is told apart by the position.
- `ibt_engineer drive.ibt` plays a recording through the engineer and the radio
  by its own clock: what would be said, and when.

**Checked on 24 December against the headers the games themselves ship:** every
offset the AMS2 reader uses (59) and every one the LMU reader uses (80) is what
the compiler prints. LMU's page was four bytes short, which would have been
silence. The header also carries what nothing reads yet: the tyre's own optimal
temperature, virtual energy, regeneration, the gaps ahead and behind.

`record_game <game> <folder>` waits for a game, joins it and keeps every raw
page for as long as it runs.

### The first drive in each

```bash
cargo run -p ac_core --example game_probe automobilista_2 bridge
cargo run -p ac_core --example game_probe automobilista_2
cargo run -p ac_core --example game_probe automobilista_2 save <folder>
```

The first prints how to put the bridge in the prefix, before the game starts;
the second prints what is read; the third keeps the raw pages for a layout
test. `ACPE_DRAFT_GAMES=1` in the environment makes the drafts selectable in
the terminal.

Check, because the headers do not say or are known to be wrong elsewhere:

- **All:** the process name; braking reads negative and a left-hander has the
  sign Assetto Corsa gives it; the bridge's pages are the ones the game opens.
- **EVO:** `sm_version`; whether the tread and the ride height are ever
  filled; which way tyre wear counts; the unit of `finalFF`; vertical and
  longitudinal g in that order.
- **LMU:** brake temperature is Kelvin, as in rFactor 2, whatever the header
  says; the unit of `FFBTorque`; the Hypercar and LMP2 windows. Virtual
  energy is on the page and nothing reads it yet.
- **iRacing:** on Windows, since its anti-cheat has no module for Linux and
  does not let the car on track. That the engineer has tyres while telemetry
  is recorded; that the car alongside and the gaps are right with a field;
  whether `SteeringWheelAngleMax` is half of lock to lock.
- **Forza Horizon:** suspension travel is sent as 0 to 1, and the bottoming
  rule reads metres; a fully extended wheel may set it off.
- **AMS2:** shared memory set to "Project CARS 2"; pressure really is PSI;
  tyre wear counts up from 0; the time remaining is milliseconds; tread left
  and right are the car's.

## What is needed from the owner

- Each game installed and driven: a stint per game for the recordings, on
  the circuits and cars the plan names.
- The iRacing month timed so that the recordings happen inside it.
- A yes before any of this is announced: the site's `/games/` table and the
  listings say "planned" until a game is done by the rule above.

#### What 25 December established about Assetto Corsa EVO

Version 0.10.2, shared memory "1.0", under Proton, driven through a practice, a
qualifying and the start of a race with nine of the computer's cars. **It is
playable since then**; the pages are in `tests_suite/src/assetto_corsa_evo_pages`.

- The published header's offsets hold. Its comments do not everywhere: the
  place counts from nought, `padLife` is metres of pad and `discLife` repeats it,
  the longitudinal g is the third of the three and not the second.
- The static page is written once for an event. Its session is number 0,
  "Practice", in the qualifying and in the race after it. A race of
  laps has `total_lap` above nought; `lights_on` is −1 in it and stays so in the
  practice of an event begun again, so it says nothing.
- Published and always nought: tyre wear, the number of tyres off the track, the
  gaps ahead and behind, and the tread's temperatures on the physics page. The
  graphics page has those, as the left edge and the right one of every tyre and
  not as the inner and the outer: over 100 seconds the first warmed on all four
  in right-handers and cooled on all four in left-handers.
- `carDamage` counts something on a car nobody has touched: not read.
- The clock of the first race lap began again at 73 seconds, on the game's own
  screen too; the lap was still given its whole time.
- **A race against the clock** (seen on 27 December, in a weekend and as a quick
  race) has no laps to go and is still called "Practice" in a weekend. Its
  start is what tells it: the phase says `Start_Spawn_On_Position` and
  `Start_Countdown_Lights_On`, where every other session begins with
  `Waiting_For_Start`. A quick race is called "Race" on the static page.
- **`time_left` is not always the time left.** It counts to the start on the
  grid, and in `Overtime_Waiting_For_Leader` how long the leader has to finish.
  It is the session's only in the phase `Session`.
- **Not seen yet:** another car's class, rain, a pit stop with work done, more
  than one player.

#### What 25 December established about RaceRoom

Shared memory 3.6, under Proton, driven through a practice and a race against
five of the computer's cars at the Algarve, Grand Prix, in the Alpine A110 Cup.
**It is playable since then**; the pages are in `tests_suite/src/raceroom_pages`.

- The header's offsets hold, and so does `Game/GameData/General/r3e-data.json`,
  where the cars and the classes have their names. 145 of its 362 cars share a
  name with another, and are told apart by their class.
- z grows to the north. The yaw is that of the car's tail. To the left, up and
  back are above nought in the local acceleration.
- A sector's time counts from the start of the lap, and in the first lap of a
  race with a rolling start that is the green light and not the line. The sectors
  themselves are timed two to five metres past where the page says they begin.
- Wear is what is left. Camber is below nought on both sides for a tyre leaning
  in, and the inner third was the hottest on all four at speed.
- **A lap that no longer counts has no time**: −1 for the running time and for
  the sectors, until the line. One cut in its last third spoils the next as well,
  and that one has none from its first metre.
- `current_lap_valid` is nought before the lights go green.
- The delta against the best lap is below nought when faster, within 0.04 s of
  the difference between the two laps recorded.
- **Not seen yet:** a pit stop, another class in the same race, rain, damage,
  more than one player.
