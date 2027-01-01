# 🏎️ Pro Engineer — Assetto Corsa, AC EVO, ACC, rFactor 2, Automobilista 2, RaceRoom, Le Mans Ultimate, iRacing & BeamNG Telemetry, Race Engineer & In-Game Overlay

[![GitHub release (latest by date)](https://img.shields.io/github/v/release/Rgosh/ac-pro-engineer)](https://github.com/Rgosh/ac-pro-engineer/releases)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/Rgosh/ac-pro-engineer)](https://github.com/Rgosh/ac-pro-engineer/stargazers)
[![Windows](https://img.shields.io/badge/Windows-0078D6?style=flat&logo=windows&logoColor=white)](#windows)
[![Linux](https://img.shields.io/badge/Linux-FCC624?style=flat&logo=linux&logoColor=black)](docs/guide/linux.md)
[![Rust](https://img.shields.io/badge/Rust-000000?style=flat&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Release](https://github.com/Rgosh/ac-pro-engineer/actions/workflows/release.yml/badge.svg)](https://github.com/Rgosh/ac-pro-engineer/actions/workflows/release.yml)

> ### 🆕 rFactor 2, Automobilista 2, Assetto Corsa EVO, RaceRoom, Le Mans Ultimate, iRacing and BeamNG.drive are supported — on `main` now, in the next release
>
> rFactor 2 is read through its shared-memory plugin: dashboard, tyres across
> the tread, wear, brakes, ride height, sectors, track limits, strategy and lap
> analysis all work on it, and the engineer judges the car by the class the
> game names. The map is drawn from the circuit's own files — the AI's path,
> the road's width, the pit lane and the DRS zones. The layout was pinned to
> two recorded sessions rather than copied from a header file. Pick the game
> on the launcher: `GAME: < … >`.
>
> One thing to do before it works: **install the rF2 Shared Memory Map
> Plugin** — rFactor 2 publishes nothing without it. The program says what is
> missing and can switch it on for you; [the rFactor 2
> notes](#which-simulator-and-what-it-reports) are below.
>
> Automobilista 2 is read through the page it shares in Project CARS 2's
> format: the car, laps and sectors, tyres and their wear, brakes, fuel, the
> pits and everybody around you. One thing to do there too: in the game, open
> *Options → System* and set **Use Shared Memory** to **Project CARS 2**.
>
> Assetto Corsa EVO is read as it is, with nothing to switch on: the car and the
> lap, tyre pressures and temperatures across the tread, brakes and their pads,
> fuel, the pits and everybody around you.
>
> RaceRoom has nothing to switch on either: the car and the lap, sectors and
> track limits, tyres across the tread, their wear and the load on each, brakes,
> fuel, the pits and everybody around you.
>
> Le Mans Ultimate has nothing to switch on: the car and the lap, sectors and
> track limits, tyres across the tread and their wear, brakes, fuel, the pits
> and everybody around you.
>
> iRacing has nothing to switch on either. **It is read from its published SDK
> and from its own recordings, and nobody has driven with it here yet**: its
> anti-cheat does not run on Linux, so it is for Windows. It measures its tyres
> only at a stop. Tell us what you see.
>
> BeamNG.drive needs one file of ours in the folder the game keeps for such
> things; the launcher puts it there at a press and touches nothing else. With
> it the car and the circuit by name, laps, the map, pedals, tyre pressures,
> brake temperatures, wheel slip and fuel are read.
>
> Assetto Corsa Competizione has been supported since v0.4.0.

**Pro Engineer** is a free, open-source **Assetto Corsa telemetry app** and
**virtual race engineer** for sim racing, and it reads **Assetto Corsa
Competizione**, **Assetto Corsa EVO**, **rFactor 2**, **Automobilista 2**, **RaceRoom**, **Le Mans Ultimate**, **iRacing** and
**BeamNG.drive** too. It takes the game's telemetry directly, analyses tyre
temperatures and pressures, brake heat, fuel, lap deltas and driving style, and
gives you spoken-plain engineering advice while you drive — in a fast terminal
dashboard on your second screen **and**, on Assetto Corsa, in an **in-game
overlay** built as a Custom Shaders Patch (CSP) Lua app.

**Nine simulators do not measure the same things**, and the program says which
is which rather than filling the gaps in: ACC and AC EVO publish no tyre wear,
and ACC no temperatures across the tread, so the wear and camber advice go quiet
there and brake pad life takes their place; rFactor 2 publishes no driver aids and no
delta of its own, and Automobilista 2 and RaceRoom no wheel slip, so those read "not
measured" rather than zero. [What each game
reports](#which-simulator-and-what-it-reports) is a table below, and the
launcher shows the same list for whichever game you pick.

It runs on **Windows** and on **Linux / Steam Deck under Proton**, costs about
**0.1 % of one CPU core**, and touches nothing in your game folder except its own
overlay app.

> **Keywords:** Assetto Corsa telemetry, ACC telemetry, rFactor 2 telemetry,
> Assetto Corsa EVO telemetry, AC EVO telemetry app, Automobilista 2 telemetry, AMS2 telemetry app, RaceRoom telemetry, R3E telemetry app, BeamNG.drive telemetry, rF2 telemetry app, rF2 shared memory plugin, Assetto Corsa
> Competizione telemetry app, AC telemetry app, sim racing telemetry software,
> virtual race engineer, GT3 brake wear, tyre pressure calculator, cold pressure
> calculator, fuel strategy calculator, stint planner, FFB clipping meter,
> MoTeC CSV export, ghost lap comparison, Custom Shaders Patch app, CSP Lua
> overlay, Assetto Corsa Linux, ACC Linux, rFactor 2 Linux, AMS2 Linux, Assetto Corsa Proton, Steam Deck sim
> racing, shared memory telemetry, ratatui TUI, Rust sim racing tools.

![Pro Engineer launcher, showing the Assetto Corsa install, CSP and bridge it found](screenshots/Launcher.png)

> ⭐ **If this is useful, star the repo.** It is the only marketing this project
> has.

---

## Contents

**In this README:** [what it does](#what-it-does) · [which simulator](#which-simulator-and-what-it-reports) · [install](#install) · [the family](#the-family-and-the-core-underneath) · [licence](#licence-and-credits)

**The guide** — every part of it on a page of its own, in [`docs/guide/`](docs/guide/README.md):

| | |
|---|---|
| [The in-game overlay](docs/guide/in-game-overlay.md) | the CSP panel window by window, and the Linux bridge |
| [Every screen](docs/guide/screens.md) | the terminal's tabs and the panel's windows, with pictures |
| [Sharing a session](docs/guide/sharing-a-session.md) | two machines, one network |
| [Keyboard](docs/guide/keyboard.md) | defaults, and how to rebind them |
| [Command line](docs/guide/command-line.md) | every flag of every binary |
| [Configuration file](docs/guide/configuration.md) | every key, and where it lives |
| [The UDP feed](docs/guide/udp-feed.md) | writing your own front end |
| [Troubleshooting](docs/guide/troubleshooting.md) | symptoms, causes, fixes |
| [Linux / Steam Deck / Proton](docs/guide/linux.md) | getting AC + CSP + CM to run at all |
| [For developers](docs/guide/developers.md) | architecture, tests, contributing |
| [Security](docs/guide/security.md) | why a telemetry reader looks suspicious |

**What the core does** — the engineer, the analysis and everything the
front ends draw, feature by feature, in [`docs/features/`](docs/features/README.md).

---

## What it does

**While you drive**, on a second screen or in the game itself:

- **Tyre thermal and pressure work.** Live pressure and inner/middle/outer
  temperature per corner, the distance from your target hot pressure, and a
  **cold pressure calculator** that tells you what to set in the setup screen to
  arrive at that target once the tyres are up to temperature.
- **A race engineer that groups what it sees.** Four cold tyres is one sentence,
  not four. Advice is ranked by severity, and the same lines reach the in-game
  overlay — up to eight of them, however many you ask for.
- **Advice as a plan, not a pile.** Within a severity the findings follow the
  order a race engineer changes things in — pressures, then what the tyre does
  at that pressure, then camber, the brake bias and the car around it — and a
  finding another one moves says it waits for it: tyre heat and camber wait
  for the pressure, the brakes' heat waits for the bias. When there is more
  than one change to make, the first one says *start here: one change at a
  time, three clean laps before the next*.
- **Every finding explains itself.** The mechanism, the measurement, and what
  to look at on the next run to know whether the change worked — with the
  setting to change and the number to change it to, in the car's own units.
- **A coach after every lap.** The corner that cost the most against your best
  becomes one instruction — "brake 12 m later into T5" — and stays on that
  corner until it is fixed.
- **Fuel and stint strategy.** Consumption per lap measured from your own laps,
  laps remaining, fuel needed to finish, and how short you are.
- **Lap timing with a real ghost.** Delta against your own recorded best lap
  rather than whatever reference the game picked, plus sector splits on tracks
  with two, three or four sectors.
- **FFB clipping.** Whether your wheel is saturating and losing every detail
  above the clip point.
- **Driving style analysis.** Smoothness, aggression, trail braking, lockups,
  wheelspin, coasting and scrubbing, counted rather than guessed.

- **Somebody else's session, on your screens.** One person drives; the other
  presses `W` and watches — the dashboard, the traces, the map, the corner
  table and the engineer, all of the driving happening on the other machine,
  in your own units and your own language. It works between the terminal and
  the window in any combination, and the two copies find each other on the
  network rather than anybody reading an IP address out loud.

**Between sessions:**

- **Lap history and comparison**, with a ghost trace overlaid on yours.
- **MoTeC-compatible CSV export**, named after the car, track and lap.
- **Setup Cloud** — browse community setups by car and install them into AC
  without restarting the game.
- **A built-in guide**: sixteen chapters on braking, differentials, aero,
  tyre thermodynamics, suspension frequencies, dampers, FFB and wet setups.

**And the things that are usually missing:**

- **It computes nothing in the game.** The desktop side does the work; the CSP
  panel reads a 2484-byte struct and draws it. Lua runs on Assetto Corsa's render
  thread, so anything else would be a stutter.
- **Everything in the overlay can be switched off**, block by block.
- **Every keyboard shortcut can be rebound**, and every on-screen hint is printed
  from the binding, so it cannot tell you the wrong key.

---

## Which simulator, and what it reports

Pick the game on the launcher — `GAME: < … >`, on every platform. It is a
choice rather than a guess, because Assetto Corsa and Competizione publish their telemetry
under *the same three names*, and on Linux the helper that carries it has to be
started inside the chosen game's own Proton prefix. There is nothing
to detect at the moment it matters, and a wrong guess is expensive: the helper
in the wrong prefix, or a race engineer running the other game's thresholds.

| What the game reports | Assetto Corsa | Competizione | AC EVO | rFactor 2 | Automobilista 2 | RaceRoom | BeamNG.drive | Le Mans Ultimate | iRacing⁴ |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:| :---: | :---: |
| Live telemetry — speed, revs, fuel, position | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Tyre pressures and temperature | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅³ | ✅ | ✅⁴ |
| Tread temperatures — **the camber advice** | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ |
| Tyre wear | ✅ | ❌ | ❌ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ |
| Brake temperatures | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ |
| **Brake pad and disc wear** | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| Ride height | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ |
| Wind | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ |
| Track grip as a number | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| Wheel slip — **wheelspin and lock-ups** | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ |
| Track limits — whether the lap counted | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ |
| Sector times | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ |
| TC, ABS and engine map | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ❌ | ✅ | ✅ |
| A live delta of the game's own¹ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ✅ | ✅ |
| The other cars — gaps and the spotter² | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ |
| Bodywork damage | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| The circuit's own map — line, road width, DRS, pit lane | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ |
| Setups read from disk | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| The in-game panel | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| Track length in metres | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅³ | ✅ | ✅ |

¹ Where the game has none, the delta is measured against your own best lap of
the session, and shows a dash until there is one.

² Competizione publishes where the other cars are and nothing else: no names,
classes, places or laps.

³ BeamNG.drive works out no heat for most of its tyres: they stay as warm as the
air, and then only the pressure is shown. The length is known once a whole lap
has been driven.

⁴ iRacing measures its tyres at a stop and not on the move. Written from its
published SDK and checked on its own recordings; not yet driven with live.

**A cross is a feature, not a gap.** A field a game does not publish reads as
zero, and zero is a confident wrong answer — four tyres with no tread left, a
perfectly cambered car, an ice-rink of a track. So the advice that rests on a
measurement a game does not make says nothing at all, and the launcher tells
you which those are before you start. `cargo run -p ac_core --example
capability_matrix` prints this table out of the program itself.

Two things are worth knowing before downloading for ACC:

- **The panel is Assetto Corsa's.** It is a Custom Shaders Patch app and CSP is
  an AC mod; ACC is Unreal Engine and has nothing to load it. On ACC the
  product is the terminal and the network feed.
- **ACC's telemetry is measured, its thresholds are not verified.** The layout
  was pinned to a recorded session — a GT3 at Spa, 337 seconds of it, in this
  repository — so the numbers are right. The engineer's temperature thresholds
  were chosen against Assetto Corsa's cars and have not yet been read against a
  GT3 stint. `docs/plan-acc.md` §10 is the list of what that still needs.

And three about rFactor 2:

- **It needs a plugin, and it is not ours.** rFactor 2 publishes nothing by
  itself; its telemetry comes from TheIronWolf's [rF2 Shared Memory Map
  Plugin](https://github.com/TheIronWolfModding/rF2SharedMemoryMapPlugin/releases).
  Put `rFactor2SharedMemoryMapPlugin64.dll` in the game's `Bin64/Plugins`. It
  then has to be switched on in `UserData/player/CustomPluginVariables.JSON`
  with `EnableDirectMemoryAccess` at 0 (at 1 the game crashes at startup),
  and under Proton the stock TrackIR plugin switched off (it crashes the game
  the same way). The program says which of these is wrong while it waits for
  the game, and RG Pro Engineer can install the plugin and set all three with
  one button — it downloads it from its author's link and checks it first.
- **The map comes from the game's own archives.** The first time you drive a
  circuit, its layout files are taken out with the game's own `ModMgr.exe` and
  kept, which takes a few seconds in the background. Encrypted paid circuits
  cannot be opened; there the map is drawn from where you drive, as on any
  track with no files.
- **Checked under Proton, on Linux.** The layout was pinned to two recorded
  sessions on the owner's machine (a Corvette at Monza). On Windows the same
  pages are read directly; that has not been tried on a Windows machine yet.
  The thresholds are per car class, measured on Assetto Corsa's cars, as they
  are for ACC.

And three about Assetto Corsa EVO:

- **It is in early access.** Everything here was compared with version 0.10.2's
  own screen in one race weekend at Paul Ricard under Proton. An update of the
  game can move its numbers, and has before.
- **What is not read.** It publishes fields for tyre wear and the wheels off
  the track, and leaves them at nought; it
  has no sector times and no wind; its setups are in files this program cannot
  read.
- **It names a session once.** After a practice it goes on calling the
  qualifying a practice, and so does this program. A race is told apart by its
  laps, and one against the clock is not yet.

And three about Automobilista 2:

- **It shares nothing until it is told to.** In the game, *Options → System →
  Use Shared Memory* has to be **Project CARS 2**, not Project CARS 1 and not
  Off. The program says so while the game runs and no numbers come.
- **What is not read.** Its setups are in files this program cannot read. It
  publishes no wheel slip, so nothing is said about wheelspin or locked
  wheels. It publishes the wind and not its unit, so the wind is not shown.
- **Its numbers are measured, its thresholds are not.** Every value was
  compared with the game's own screen in one session at Interlagos under
  Proton. The windows a tyre and a brake are judged by come from other games'
  cars, and the program marks them as unproven here.

And three about RaceRoom:

- **A lap over the track limits keeps its clock.** The game stops publishing the
  time of a lap that no longer counts, while its own screen counts on. This
  program times it itself until the line, where the game says the whole time.
- **What is not read.** It publishes how fast each tyre turns and not how much
  it slips, so nothing is said about wheelspin or locked wheels. It has no
  temperature of the air or the road and no wind; its setups are not read.
- **Its numbers are measured, its thresholds are not.** Every value was
  compared with the game's own screen in one weekend at the Algarve under
  Proton, in an Alpine A110 Cup.

And three about Le Mans Ultimate:

- **Nothing to install.** rFactor 2's plugin is not needed: the game shares a
  page of its own.
- **What is not read.** It says nothing of brake pads and damage, and its
  circuits are packed, so the map is drawn from your own first lap. Its setups
  are listed and never written.
- **Its numbers are measured, its thresholds are not.** They were read in races
  against the game's own drivers under Proton. The windows a tyre and a brake
  are judged by come from other games' cars, and the program marks them as
  unproven here.

And two about iRacing:

- **Not driven with yet.** Its reader follows the published SDK and was checked
  on recordings the sim writes. If a number is wrong, *Report a problem* is the
  quickest way to have it put right.
- **Its tyres are known at a stop.** On the move the sim publishes what they
  were when the car last left the pits, and the program says so instead of
  calling it live. While the sim records its telemetry (Alt+L in the car), the
  recording has them lap by lap.

And three about BeamNG.drive:

- **One file has to be in its folder.** The game can be taught a protocol of
  telemetry by a file in `lua/vehicle/protocols/` of its user folder, and ours
  is one. *SET UP EVERYTHING* on the launcher writes it; start the game once
  before, because it makes that folder itself, and restart it after. Nothing
  else has to be switched on. Without the file the game's own OutGauge and
  MotionSim work as a dashboard, sent to port 4444.
- **A lap has to be timed by the game**, as its time trials and hotlapping do.
  The first whole lap teaches the program the road; the map, the corners and
  the lap traces begin with the next one.
- **What is not read.** Its setups, sectors, damage and other cars. Tyre wear it
  does not have. An electric car's charge is not shown as fuel.

Other simulators are entries in the registry with a sentence each about what
stands in the way — see [For developers](docs/guide/developers.md#for-developers).

---

## Install

### Windows

1. Download the latest `ac_pro_engineer` from the
   [Releases page](https://github.com/Rgosh/ac-pro-engineer/releases).
2. Unzip it anywhere and run `ac_pro_engineer.exe`.
3. Start the game.

That is all. The application finds your Assetto Corsa install by itself, writes
the in-game panel into `assettocorsa/assets/frontends/csp-panel/` on startup, and
creates the shared memory the panel reads. There is no bridge and nothing to
start in a particular order.

### Linux / Steam Deck

1. Install **protontricks**, and **not as a Flatpak** — see below.
2. Download the Linux archive from the
   [Releases page](https://github.com/Rgosh/ac-pro-engineer/releases) and unpack
   it. `wineshm.exe` sits next to `ac_pro_engineer` — keep them together.
3. Run `./ac_pro_engineer` and press **START**. The bridge is launched inside the
   Proton prefix of the game you chose, and stopped when you come back to the
   launcher.
4. Start the game.

**The bridge is not optional, and it is not only for the overlay.** This said the
opposite for several releases, and it cost at least one person an evening. Under
Proton the game is a Windows process and its telemetry pages exist only inside
the prefix; `wineshm.exe` is what mirrors them out to `/dev/shm`, which is
where the Linux binary reads them. Without it running there is no telemetry on
this side at all — for the tabs as much as for the panel. The overlay needs it
for the opposite direction as well: the application writes its frame into
`/dev/shm` itself, and only a Windows process inside the prefix can give that
file the Win32 name CSP is allowed to open.

**Starting it by hand** is the fallback when the application cannot, and the way
to see what it says:

```bash
protontricks-launch --appid 244210 wineshm.exe
```

That is Assetto Corsa's prefix; Competizione's is 805550 and rFactor 2's
365960, and rFactor 2's bridge also needs its nine pages named — let the
application start that one, and Automobilista 2's (1066890) and Assetto Corsa
EVO's (3058630), RaceRoom's (211500) and Le Mans Ultimate's (2399420) for the
same reason.

**protontricks must not be a Flatpak.** A Flatpak has a `/dev/shm` of its own, so
a bridge inside one creates the pages in a tmpfs that exists only in that sandbox
— the bridge reports success, and nothing outside can see a byte of it. Its
private `/tmp` is a second wall: Wine's server socket lives in `/tmp/.wine-$UID`,
so the sandboxed bridge cannot reach the running game's prefix to mirror from in
the first place. This is the default install on some distributions — Bazzite
among them — and it is why "the bridge does nothing" is the most common Linux
report. A user-level `pipx install protontricks` needs no layering and no reboot
on an immutable system.

**With the game running, this is the proof it is through:**

```bash
ls -l /dev/shm/acpmf_physics
```

2048 bytes means the telemetry is reaching the Linux side. No file means the
bridge is not. For rFactor 2 the file is `/dev/shm/$rFactor2SMMP_Telemetry$`,
and it is 241680 bytes; for Automobilista 2 it is `/dev/shm/$pcars2$`, for
Assetto Corsa EVO `/dev/shm/acevo_pmf_physics`, for RaceRoom `/dev/shm/$R3E` and
for Le Mans Ultimate `/dev/shm/LMU_Data`.

If Assetto Corsa itself does not run properly under Proton yet, do
[the prefix setup](docs/guide/linux.md#linux--steam-deck--proton) first — that is a separate problem
and it has its own section.

### From source

```bash
git clone https://github.com/Rgosh/ac-pro-engineer.git
cd ac-pro-engineer
cargo run --release
```

Needs a recent stable Rust. To build the Linux bridge as well you need the
Windows target and MinGW:

```bash
rustup target add x86_64-pc-windows-gnu
```

```bash
cargo build --release --target x86_64-pc-windows-gnu   # in the wineshm checkout
```

Or use the packaging script, which does both and lays out an archive:

```bash
./build_release.sh
```

---

## The family, and the core underneath

Three programs read one core, so they can never tell you two different
things about the same lap:

| Program | What it is | Source |
|---|---|---|
| **Pro Engineer** | this terminal, and the in-game CSP panel | here, AGPL |
| **[RG Pro Engineer](https://proengineer.app/rg/)** | the same engineer in a desktop window — analysis, traces, a map of the real circuit, an overlay drawn inside the game's own picture | closed, free |
| **[Pro Launcher](https://proengineer.app/launcher/)** | an Assetto Corsa launcher for Windows and Linux, with the engineer on both sides of every drive | closed, free |

Everything that *decides* anything lives in this repository's `core`, and the
two closed programs only draw what it says. That is also why the core reads
far more of Assetto Corsa than a telemetry tool needs — it is the launcher's
whole understanding of the game:

| Module (`core/src/games/assetto_corsa/`) | What it reads or does |
|---|---|
| `lobby`, `server_details`, `server_slots`, `local_servers` | the public server list the way the game asks for it; each server's sessions, rules and forced aids; who is on it and which cars have a free place; servers on the local network |
| `join_link` | race invitations — `acmanager://` links and acstuff join pages, as chats mangle them |
| `weather_fx`, `real_weather` | Custom Shaders Patch's thirty-three weather types, rain and snow included, and schedules of them; the weather at the real circuit now from its geotags |
| `csp`, `csp_settings`, `csp_config`, `csp_presets` | the patch installed or not, its modules, every setting as the patch describes it, and presets in Content Manager's format both ways |
| `mod_config`, `apps` | every mod's own INI settings (weather scripts such as Pure and Sol, controllers, filters, apps) with their authors' labels, changed in place with the original kept; Python apps switched on and off |
| `adding`, `packs`, `health` | mods installed from any archive at any depth, archives inside archives; content grouped by pack and brand; every car and circuit checked for what the game will not load |
| `video`, `assists`, `levels`, `setups`, `setup_sheet` | the game's settings and setups, read and written in its own format |
| `results`, `championship`, `backup` | every session's result kept, championships scored from them, the game's settings backed up and restored |
| `content_manager` | what a driver built up in Content Manager — server lists, aid presets, patch presets — found so it can come along |
| `game_log`, `preflight` | why a session never began, and what can be checked before it starts |

Every reader of outside text — links, presets, lists, results, server and
weather answers — is fed thousands of seeded pieces of nonsense by a test
(`robustness`) and must answer or refuse, never fall over.

## Licence and credits

Released under the [GNU AGPL v3](LICENSE). Free to use, free to fork, free to
build on — provided what you build stays open. [LICENSING.md](LICENSING.md) is
the plain-language version:

- **Racing with it, reading it, forking it** — nothing to do, it is free.
- **Changing it for yourself and never passing it on** — nothing to do either.
  The licence conditions distribution, not what runs on your own rig.
- **Building on it and publishing the source** under the AGPL — nothing to ask.
  Keep the notices, credit the project.
- **Keeping your own source closed** — needs written permission, in advance:
  <rgoshbbb@gmail.com>.
- **Selling a product with this inside it** — a commercial licence, same
  address. Terms per case; there is no price list.

Versions up to and including **v0.3.6 were MIT** and stay MIT; that grant
cannot be withdrawn. The AGPL applies from v0.3.7 onward.

`wineshm` began as [Damir Jelić's](https://github.com/poljar) work on bridging
Wine shared memory and is used and extended here **under its own MIT licence**,
which this project's change does not touch.

rFactor 2's telemetry comes from TheIronWolf's [rF2 Shared Memory Map
Plugin](https://github.com/TheIronWolfModding/rF2SharedMemoryMapPlugin)
(GPL-3.0), which you install yourself; it is not shipped with this program.

Built with [ratatui](https://ratatui.rs), [tokio](https://tokio.rs) and
[Custom Shaders Patch](https://acstuff.ru/patch/). Not affiliated with Kunos
Simulazioni, Studio 397 or Reiza Studios.
