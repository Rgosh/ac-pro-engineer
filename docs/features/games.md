[← What the core does](README.md) · [Main README](../../README.md)

# Games

`games/assetto_corsa/`, `games/assetto_corsa_competizione/`, `games/rfactor2/`,
`games/automobilista2/`, `games/assetto_corsa_evo/`, `games/raceroom/`, `games/registry.rs`.

One folder per game, each a `Source` that reads the game's shared memory into
the same `Reading`, and says honestly what it can report in `Capabilities` —
**"not measured" and "measured as zero" are different answers.**

| | Assetto Corsa | Competizione | AC EVO | rFactor 2 | Automobilista 2 | RaceRoom |
|---|---|---|---|---|---|---|
| Tyre temperatures across the tread | yes | no (core only) | yes | yes | yes | yes |
| Tyre wear | yes | no | no (published, always nought) | yes | yes | yes |
| Brake pad wear | no | yes | yes | no | no | no |
| Ride height | yes | no | yes | yes | yes | yes |
| Wind | yes | no | no | yes | no (published, its unit unproven) | no |
| Track grip as a number | yes | no (named states only) | no | no | no | no |
| Wheel slip | yes | yes | yes | yes | no | no |
| Sector times | yes | yes | no | yes | yes | yes |
| Setups | read and written | no | no | read | no | no |

`cargo run -p ac_core --example capability_matrix` prints the full table from
the registry. Which game is read is a choice on the launcher (`config.game`),
never a guess: Assetto Corsa and Competizione publish under the same shared-memory names.
Where another of these games runs and the chosen one does not, the program says
so and offers to switch.

Two of them publish nothing by themselves: rFactor 2 needs its plugin, and
Automobilista 2 needs *Options, System, Use Shared Memory* set to
"Project CARS 2".

On Linux the game runs under Proton and the bridge (`wineshm.exe`) mirrors its
shared memory into `/dev/shm` — see the [guide](../guide/linux.md).
