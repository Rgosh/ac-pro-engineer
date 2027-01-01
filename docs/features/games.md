[← What the core does](README.md) · [Main README](../../README.md)

# Games

`games/assetto_corsa/`, `games/assetto_corsa_competizione/`, `games/rfactor2/`,
`games/automobilista2/`, `games/assetto_corsa_evo/`, `games/raceroom/`, `games/beamng/`, `games/registry.rs`.

One folder per game, each a `Source` that reads the game's shared memory into
the same `Reading`, and says honestly what it can report in `Capabilities` —
**"not measured" and "measured as zero" are different answers.**

| | Assetto Corsa | Competizione | AC EVO | rFactor 2 | Automobilista 2 | RaceRoom | BeamNG.drive | Le Mans Ultimate | iRacing |
|---|---|---|---|---|---|---|---| --- | --- |
| Tyre temperatures across the tread | yes | no (core only) | yes | yes | yes | yes | no | yes | no |
| Tyre wear | yes | no | no (published, always nought) | yes | yes | yes | no | yes | no |
| Brake pad wear | no | yes | yes | no | no | no | no | no | no |
| Ride height | yes | no | yes | yes | yes | yes | no | yes | yes |
| Wind | yes | no | no | yes | no (published, its unit unproven) | no | no | yes | yes |
| Track grip as a number | yes | no (named states only) | no | no | no | no | no | no | no |
| Wheel slip | yes | yes | yes | yes | no | no | yes | yes | no |
| Sector times | yes | yes | no | yes | yes | yes | no | yes | no |
| Setups | read and written | no | no | read | no | no | no | read | no |

`cargo run -p ac_core --example capability_matrix` prints the full table from
the registry. Which game is read is a choice on the launcher (`config.game`),
never a guess: Assetto Corsa and Competizione publish under the same shared-memory names.
Where another of these games runs and the chosen one does not, the program says
so and offers to switch.

Three of them publish nothing by themselves: rFactor 2 needs its plugin,
Automobilista 2 needs *Options, System, Use Shared Memory* set to
"Project CARS 2", and BeamNG.drive needs one file of ours in its folder of
protocols (`games/beamng/protocol.rs`), which the launcher writes at a press.

On Linux the game runs under Proton and the bridge (`wineshm.exe`) mirrors its
shared memory into `/dev/shm` — see the [guide](../guide/linux.md).
