# Reforged Alliance: the launcher

(Launcher 0.16.0 still shows the earlier name, "Supreme Commander Reforged", on its installer and window; the next
release takes the new one.)

The Reforged launcher (Tauri 2: a Rust core, `launcher/src-tauri`, and a web page, `launcher/ui`): it finds your copy of
Forged Alliance, installs and updates the Reforged game build from the Reforged server (each update signed by the
project's update key, whose public half is in `launcher/online.json`; the launcher installs only what it signed), and
holds the skirmish setup, the online lobbies, the 1v1 queue, friends and chat, replays, maps and mods. The game itself
is in [Reforged-Alliance](https://github.com/drexilareforged-maker/Reforged-Alliance), the Reforged fork of FA Remastered; the server
is [reforged-server](https://github.com/drexilareforged-maker/reforged-server). `launcher/online` is a command-line client of the server, used by the tests.
Downloads: [reforgedalliance.com](https://reforgedalliance.com).

## Building (Windows)

    rustup default stable, then: cargo install tauri-cli --version "^2"
    python tools/launcher_notices.py      (when the Rust dependencies change: licenses/THIRD-PARTY-NOTICES.txt)
    cd launcher/src-tauri && cargo tauri build     -> target/release/bundle/nsis/...-setup.exe
    cargo test --release                            (the core's tests)

A build made from this source is unsigned (the project's own releases are signed by the project). The page alone can be
opened in a browser for a look: it runs on sample data then and starts nothing.

## How Reforged is made

Reforged is designed, directed and tested by its project lead. Much of its code was written with an AI coding
assistant (Claude, by Anthropic), working to the project lead's plans and checked by the project's tests before each
release.

## Licences

MIT (see LICENSE). The libraries it is built from keep their own licences: `launcher/licenses/THIRD-PARTY-NOTICES.txt`.
The Fatboy hologram on the home page (`launcher/ui/media/fatboy-holo.webm`) shows mochegonni's model of the Fatboy:
their work, used and published with their permission and not covered by the MIT licence. Thank you, mochegonni!
Supreme Commander and Forged Alliance are trademarks of their owners; this project is not affiliated with or endorsed
by them.
