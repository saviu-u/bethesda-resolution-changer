# Bethesda Resolution Changer

Updates a supported Bethesda game's resolution to match your primary display, then starts the game. The standalone Windows x64 app also runs through Proton/Wine and does not require .NET.

## Quick start

1. Download `bethesda-resolution-changer-win-x64.exe` from [Releases](https://github.com/saviu-u/bethesda-resolution-changer/releases).
2. Put it beside the game's executables for automatic detection, or choose the game folder during setup.
3. Choose the game, its existing settings INI, and what to launch.
4. Choose **Save and Launch** to play now, or **Save** to save and exit. On later runs, the app updates the resolution and launches your selected target.

If the settings INI is missing, open the game or its launcher normally to create it. The setup page checks for it automatically. Use `--setup` to run setup again.

Supported games: Oblivion, Fallout 3, Fallout: New Vegas, Skyrim (original and Special/Anniversary Edition), Fallout 4, Fallout 76, and Starfield.

## `--help`

Run the app with `--help` to show:

```text
Usage: bethesda-resolution-changer-win-x64.exe [OPTIONS] [GAME_ARGUMENTS...]

Options:
  --help, -h       Show this help and exit.
  --setup, -setup  Run setup again.

With no options, update the configured game's resolution and launch it.
GAME_ARGUMENTS are passed to the configured launch target.
Choose Save to save without launching now.
```

## Steam

### Windows

In the game's Steam **Launch Options**, set the wrapper executable path followed by `%command%`:

```text
"C:\absolute\path\to\bethesda-resolution-changer-win-x64.exe" %command%
```

Replace the example path with the wrapper's full Windows path. To run setup again, add `--setup` before `%command%`:

```text
"C:\absolute\path\to\bethesda-resolution-changer-win-x64.exe" --setup %command%
```

### Linux (Proton)

In the game's Steam Launch Options, replace `GAME_LAUNCHER.exe` with its exact launcher executable and use the wrapper's absolute Linux path:

```text
bash -c 'exec "${@/*GAME_LAUNCHER.exe//absolute/path/to/bethesda-resolution-changer-win-x64.exe}"' -- %command%
```

To run setup again, add `--setup` after the substitution:

```text
bash -c 'exec "${@/*GAME_LAUNCHER.exe//absolute/path/to/bethesda-resolution-changer-win-x64.exe}" --setup' -- %command%
```

## Development

See [development and build instructions](docs/development.md).
