# Steam and Proton setup

## Linux

Steam's Linux `%command%` expansion can replace the game's launcher argument with Bethesda Resolution Changer. Put the wrapper beside the game files for automatic detection, or select the game folder in the setup wizard.

In the game's Steam **Launch Options**, use:

```text
bash -c 'exec "${@/*GAME_LAUNCHER.exe//absolute/path/to/bethesda-resolution-changer-win-x64.exe}"' -- %command%
```

Replace:

- `GAME_LAUNCHER.exe` with the exact launcher executable in the game's normal Steam/Proton command.
- `/absolute/path/to/bethesda-resolution-changer-win-x64.exe` with the wrapper's absolute Linux filesystem path.

For example, if the game's command contains `SkyrimSELauncher.exe` and the wrapper is at `/home/YOUR_USER/Games/Skyrim Special Edition/bethesda-resolution-changer-win-x64.exe`:

```text
bash -c 'exec "${@/*SkyrimSELauncher.exe//home/YOUR_USER/Games/Skyrim Special Edition/bethesda-resolution-changer-win-x64.exe}"' -- %command%
```

To run setup again, add `-setup` after the substitution:

```text
bash -c 'exec "${@/*SkyrimSELauncher.exe//home/YOUR_USER/Games/Skyrim Special Edition/bethesda-resolution-changer-win-x64.exe}" -setup' -- %command%
```

Use the matching launcher name and wrapper path in both commands. The substitution replaces the matching executable argument; Steam continues to run the wrapper in that game's existing Proton environment. Do not use a Windows `C:\...` path here.

## Windows

Run the wrapper directly or from a shortcut. Windows Steam's Launch Options field passes arguments to the game's configured executable; unlike Linux Steam, it does not provide `%command%` substitution to replace that executable. To start the wrapper from Steam, add it as a separate non-Steam game. That entry may not retain the official game's achievements or playtime.

## Setup notes

- The app initially scans the folder containing the wrapper. Detection checks file names in that folder, not subfolders.
- The launch step lists detected script extenders, game executables, and official launchers. If several are found, choose one explicitly; setup preselects a target only when there is exactly one. You can browse for an executable manually.
- The selected preferences INI must exist before setup can finish. For a known profile, the wizard shows its expected Documents path. Use the launcher to generate a missing INI, scan again, or select another existing file.
- Completed configuration is saved beside the app. An unfinished setup can be resumed. `-setup` starts over but keeps the previous completed configuration unless the new setup is saved successfully.
- Before writing changed INI values, the app creates a `.bak` copy if one does not already exist. It preserves unrelated settings, comments, and line endings.
