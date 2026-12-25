[← Guide](README.md) · [Main README](../../README.md)

# Linux / Steam Deck / Proton

Getting **Assetto Corsa, CSP and Content Manager** to run under Proton at all is
a separate problem from this application, and the reason the in-game panel works
once it is solved: CSP loads through Windows libraries Proton ships only as
stubs. Without them the launcher opens on a black screen and the game crashes as
soon as a Lua script runs.

**All the commands, in order.** `244210` is Assetto Corsa's Steam app id.

```bash
protontricks 244210 --force vcrun2019 corefonts
```

```bash
protontricks 244210 d3dcompiler_47
```

```bash
protontricks 244210 dwrite
```

What each one is for:

- **vcrun2019** — the Microsoft Visual C++ 2015–2022 runtimes CSP compiles and
  runs its Lua against. `--force` overwrites conflicting older versions already
  in the prefix.
- **corefonts** — Arial, Times New Roman and the rest, so interface layout does
  not fall apart around missing metrics.
- **d3dcompiler_47** — Direct3D's shader compiler. WPF, which Content Manager is
  written in, cannot draw its own controls without it.
- **dwrite** — switches DirectWrite to the native Windows library. This is what
  removes the invisible text inside Content Manager, and the same override is how
  CSP hooks the game.

**The registry entry that removes the black screen.** Open the prefix's registry
editor:

```bash
protontricks 244210 regedit
```

Under `HKEY_CURRENT_USER\Software\Microsoft\`, create a key named
`Avalon.Graphics`, and inside it a 32-bit DWORD called `DisableHWAcceleration`
set to `1`. That turns off the broken hardware acceleration the launcher window
would otherwise ask for.

**Steam launch options** for Assetto Corsa:

```
PROTON_NO_ESYNC=1 PROTON_NO_FSYNC=1 WINEDLLOVERRIDES="winemenubuilder.exe=d;dwrite=n,b" %command%
```

`PROTON_NO_ESYNC` / `PROTON_NO_FSYNC` trade a little throughput for the absence
of micro-stutter while Lua scripts and heavy traffic run. The override is what
makes Wine load the libraries installed above instead of its own stubs — CSP does
not load at all without `dwrite=n,b`.

**If CSP crashes on track load with `segoeui.ttf is missing`,** drop that font
into `steamapps/common/assettocorsa/content/fonts/system/`.

**To start over**, `protontricks 244210 wipe` removes the prefix's Windows
environment without touching cars, tracks or mods — then run through the steps
above from the top.

---

## iRacing

**It opens on Linux and does not let you drive.** Its anti-cheat, Easy
Anti-Cheat, has no Linux module for iRacing: on the way to the track the game
says "No anti-cheat module has been found for this game and platform". Only
iRacing can change that, and this program does nothing to get round it.
Checked in December 2026.

What does work here is reading its recordings. Drive on Windows with telemetry
on (Alt+L in the car), copy the `.ibt` file from `Documents\iRacing\telemetry`
to any folder, and open it:

```bash
cargo run --release -p ac_core --example ibt_import -- drive.ibt
```

RG Pro Engineer lists them by itself, on RECORDS, from the folder of the same
name in your documents.

To look at the menus and the garage under Proton, two things were needed:

- **A Proton with a DNS service in it**: `proton-cachyos-11.0-20260702-slr` got
  through the sign-in, and Proton Experimental closed right after it.
- **`uiSafeMode=1`** in `Documents/iRacing/app.ini` inside the game's prefix,
  where the menu is a black window.

## RaceRoom

It runs under Proton and shares its data with nothing to switch on. On one
machine it stopped at the start with "could not build the shader
postprocessing.fx": Wine's own `d3dx9_43` and `d3dcompiler_43` do not build that
shader, and Microsoft's do. The usual way to put those in a prefix is
protontricks:

```bash
protontricks 211500 d3dx9_43 d3dcompiler_43
```

Here the same two files were taken out of the DirectX folder Steam keeps for its
games, and the game has started since. Checked in December 2026.
