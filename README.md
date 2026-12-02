# Bethesda Resolution Changer

Updates a supported Bethesda game's resolution to match your primary display, then starts the game. The standalone Windows x64 app also runs through Proton/Wine and does not require .NET.

## Quick start

1. Download `bethesda-resolution-changer-win-x64.exe` from [Releases](https://github.com/saviu-u/bethesda-resolution-changer/releases).
2. Put it beside the game's executables for automatic detection, or run it elsewhere and choose the game folder during setup.
3. Run the app, choose a game, an existing preferences INI, and what to launch. Saving setup updates the resolution and starts your chosen target.
4. Next time, run the same app to launch the game. Add `-setup` to run setup again.

When multiple games or launch options are found, setup asks you to choose rather than guessing.
The preferences INI must already exist. If it does not, use the game's launcher to generate it or select another existing INI.

Supported games: Oblivion, Fallout 3, Fallout: New Vegas, Skyrim (original and Special/Anniversary Edition), Fallout 4, Fallout 76, and Starfield.

## Steam on Linux

See the [Steam/Proton setup guide](docs/steam-proton.md) for the Launch Options command.

## For maintainers

See [development and release instructions](docs/development.md).
