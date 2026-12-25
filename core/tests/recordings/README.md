# Recordings the tests read

## iracing_red_bull_ring.ibt

One lap of the Red Bull Ring in a Mercedes AMG GT4, recorded by iRacing
(build 2023.04.05.02).

From `race.ibt` of <https://github.com/gmartsenkov/itelem>, Apache License 2.0;
the text of the licence is in `assets/licences/voices.txt`. **Changed here:**
two minutes of it, ten rows a second of sixty, the variables this program
reads, and a session text written again with no person, team or id in it.

## beamng_hirochi.acp1

Two minutes of an ETK K-Series GT-IV at Hirochi Raceway in BeamNG.drive 0.41,
driven by the game's own driver on 25 December 2026: one whole lap and the
beginning of the next, eleven rows a second. This project's own recording.

Each row is a `u32` of milliseconds and a packet as
`assets/frontends/beamng/ac_pro_engineer.lua` sends it. **Changed since it was
recorded**, because the file was: the pressures had the air outside in them,
the tyres were in kelvins, and the names were the game's folders.
