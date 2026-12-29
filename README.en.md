<div align="center">

![AvaType: speak, it types](docs/en/hero.png)

[فارسی](README.md) | **English**

[![Latest version](https://img.shields.io/github/v/release/rezaahmadiza/avatype?label=version&color=1f63cc)](https://github.com/rezaahmadiza/avatype/releases/latest)
![Windows 64-bit](https://img.shields.io/badge/Windows-64--bit-243a63)
![Linux 64-bit](https://img.shields.io/badge/Linux-64--bit-243a63)
[![GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-243a63)](LICENSE)

### [⬇ Download AvaType for Windows](https://github.com/rezaahmadiza/avatype/releases/latest/download/AvaType-Setup.exe)

[Linux](#linux) | [Without installing](https://github.com/rezaahmadiza/avatype/releases/latest/download/AvaType.exe) | [All versions](https://github.com/rezaahmadiza/avatype/releases)

</div>

**AvaType** is a floating microphone button for Windows and Linux. Click it, speak Persian or English, and the text appears where your cursor is: in Word, a browser, Telegram or any other program.

- **Your voice stays with you.** Speech is recognized on your own computer, without the internet.
- **Free and open source**, with no account and no administrator rights.
- **Made for Persian and English**, with voice commands, a personal word list and subtitles.

## Start in three steps

<table>
<tr>
<td align="center" width="33%"><img src="docs/idle.png" width="88" alt="Ready"><br><b>1. Click</b><br>Put the cursor in a text field and click the button, or press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Space</kbd>.</td>
<td align="center" width="33%"><img src="docs/recording.png" width="88" alt="Recording"><br><b>2. Speak</b><br>The button turns red. Click or press the keys again to finish.</td>
<td align="center" width="33%"><img src="docs/processing.png" width="88" alt="Working"><br><b>3. Read</b><br>The text is typed into the field that is active at that moment.</td>
</tr>
</table>

> [!NOTE]
> The windows are in English or Persian: AvaType picks one from your Windows keyboards, and you can change it in **Settings > General**. The language you speak is chosen there too.
>
> The installer is not digitally signed. If SmartScreen warns you, choose **More info**, then **Run anyway**.

## What it does

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/en/dictation-dark.png"><img src="docs/en/dictation.png" alt="The dictation page of the settings"></picture>

- **Types while you speak**, or all at once when you finish, which is a little more accurate.
- **Voice commands:** comma, full stop, question mark, exclamation mark, new line, new paragraph.
- **Personal word list:** names and terms it should recognize, and fixed replacements.
- **Recent texts:** the last 15 are one click away. They are kept in memory only.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/en/files-dark.png"><img src="docs/en/files.png" alt="The audio file page of the settings"></picture>

- **Audio files to text:** drop audio, video or a Telegram or WhatsApp voice message on the button. The text is saved next to the file as `.txt`, and with "Make subtitles" on, also as `.srt`.

<table>
<tr>
<td width="66%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/en/general-dark.png"><img src="docs/en/general.png" alt="The general page of the settings"></picture></td>
<td width="34%"><img src="docs/en/menu.png" alt="The right-click menu"></td>
</tr>
<tr>
<td align="center">Settings, light or dark like your Windows</td>
<td align="center">The right-click menu</td>
</tr>
</table>

## Linux

For 64-bit Linux with GTK 3, for example Ubuntu 20.04, Debian 11, Fedora 32 or newer. No root needed:

    curl -fL -o avatype https://github.com/rezaahmadiza/avatype/releases/latest/download/AvaType-Linux-x86_64
    chmod +x avatype && ./avatype --install

AvaType then runs and is among your applications. Everything works as on Windows; the differences:

- **X11 desktops** (such as Xfce, Cinnamon, MATE): the text is typed directly and the shortcut works everywhere.
- **Wayland on GNOME and KDE:** the desktop asks once whether AvaType may press keys. If you allow it, the text goes to the clipboard and is pasted where your cursor is; otherwise it stays on the clipboard for you to paste with <kbd>Ctrl</kbd>+<kbd>V</kbd>. If the shortcut does nothing on your desktop, make one in its keyboard settings with the command `~/.local/bin/avatype --toggle`.
- **Wayland on Sway, Hyprland and similar:** install `wtype`, and bind a key to `avatype --toggle`. `wl-clipboard` is recommended on every Wayland desktop.
- **Audio files** are read with `ffmpeg` if it is installed, else with GStreamer.
- **Settings and word list:** `~/.config/avatype`. To remove the program: `~/.local/bin/avatype --uninstall`.

## Updates and removal

AvaType looks for a new version on GitHub once a day and installs it only if you agree. You can turn this off. No audio or text is sent. To remove the program from Windows: Settings, Apps, AvaType.

The program was called VoiceTyper up to 1.1.1. If you have such a version, download and run the new installer once: it replaces the old one and keeps your settings.

## Build

With Rust (`x86_64-pc-windows-gnu`):

    cargo build --release
    cargo test --release

On Linux the same, with the packages `libgtk-3-dev` and `libxtst-dev` (Debian, Ubuntu). `tests/linux` uses the program on real desktops.

## Credits

Made by **Reza Ahmadi** with ❤️ for Iranians

Speech recognition by [tinyasr](https://github.com/dkaraush/tinyasr), font [Vazirmatn](https://github.com/rastikerdar/vazirmatn) ([OFL](fonts/OFL.txt)). AvaType is licensed under GPL-3.0-or-later.

Found a problem or have an idea? [Open an issue](https://github.com/rezaahmadiza/avatype/issues).
