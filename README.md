<p align="center"><img src="assets/readme-brand.svg" width="260" alt="Sunohozen"></p>

Back up and play your Suno songs on Windows.

<p align="center"><img src="assets/screenshot.png" width="840" alt="Sunohozen song library and player with synced lyrics"></p>

## Features

- Save lyrics, covers, prompts, and settings.
- Group song versions in a family tree.
- Choose your own cover.
- Download audio in FLAC, WAV, MP3, or M4A when available.<br>
  Sunohozen converts WAV to FLAC using lossless compression.
- Play songs offline with synced lyrics.

## Get started

1. Get [Sunohozen.exe](https://github.com/kannagi0303/Sunohozen/releases).
2. Put it in its own folder and run it.
3. Connect your Suno account.
4. Open a song and click **Back up**.
5. For audio, click **Download**. The default is FLAC.

> **Lyrics** — Updates keep the lyrics from your first backup. You can still edit them by hand.
>
> **Downloads** — Audio downloads may cost a credit. The app asks you to confirm first.

## Your files

Files are saved next to `Sunohozen.exe`.

| Location | Contents |
| --- | --- |
| `Songs/<UUID v7>/` | One folder per song |
| `Data/Families/` | Song families |
| `Data/Auth/` | Login data protected by Windows |
| `Data/Cache/` | Account and library cache |
| `Sunohozen.yaml` | Settings |

**Backup** — Close the app. Copy `Songs/` and `Data/Families/`.

**Privacy** — Share only `Sunohozen.exe`. Songs and cache files are not encrypted.

## Author

- [Kannagi](https://github.com/kannagi0303)

  When I make music, I like to keep my lyrics, artwork, and notes together.

  I wanted to download my songs and listen to them offline in their original quality.

  That’s why I made Sunohozen.

## License

[MIT License](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md)

Suno is a trademark of Suno Inc. Sunohozen is an unofficial app.
