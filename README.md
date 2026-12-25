# U‑Download

**Videos, files and torrents in one app, with ZERO dependencies!** ✨

Paste a video page, a direct file link, a torrent or a magnet link - no installation of external tools required. Everything you need is bundled right in the app.

## ⚡ What Makes U-Download Special

- 🎯 **Zero Dependencies**: All tools bundled (yt-dlp, aria2c, ffmpeg) - just install and go!
- 🚀 **Lightning Fast**: Multi-connection downloads with aria2c acceleration
- 💎 **Beautiful UI**: Modern, clean interface with smooth animations
- 🎨 **Cross-Platform**: Works on Linux, Windows, and macOS
- 🎵 **Flexible Formats**: Download as MP4 video or MP3 audio
- ✂️ **Precise Trimming**: Cut videos with per-second accuracy
- ⏯️ **Pick Up Where You Stopped**: Pause, quit or restart; downloads carry on from their last byte
- 📋 **Whole Lists at Once**: Paste many links and they all queue; drop `.torrent` files on the window
- 📊 **Live Progress**: Real-time speed, ETA, and progress tracking

## 📥 Download & Install

**Latest Version: v4.1.0** (December 2026)

### Quick Links
- **Latest Release**: https://github.com/DecodeDedan/U-Download/releases/latest
- **v4.1.0 Release**: https://github.com/DecodeDedan/U-Download/releases/tag/v4.1.0

### Installation by Platform

#### Linux
```bash
# AppImage (any distribution)
chmod +x U-Download_*.AppImage && ./U-Download_*.AppImage

# Debian/Ubuntu
sudo dpkg -i U-Download_*_amd64.deb

# Fedora/RHEL/openSUSE
sudo rpm -i U-Download-*.x86_64.rpm
```

#### Windows
1. Download `U-Download_*_x64-setup.exe`
2. Run the installer
3. Launch from Start Menu

#### macOS
Paste this into Terminal (Intel and Apple Silicon, picks the right build):

```bash
curl -fsSL https://raw.githubusercontent.com/DecodeDedan/U-Download/main/scripts/install-macos.sh | bash
```

It downloads the latest DMG, checks it against the sha256 GitHub publishes, and
copies U-Download into Applications ([script](scripts/install-macos.sh)). After
that the app updates itself.

> **Why not just the DMG?** U-Download is not notarized by Apple. A DMG opened
> from a browser download is flagged as "downloaded from the internet", and
> macOS then refuses it with "Apple could not verify U-Download is free of
> malware". Files fetched with `curl` do not get that flag. If you already
> downloaded the DMG in a browser, drag it to Applications, try to open it once,
> then go to System Settings → Privacy & Security and click **Open Anyway**.

#### Android (7.0 and newer)
The Android app has its own version line (2.x) and releases
([`android-v*`](https://github.com/DecodeDedan/U-Download/releases?q=android-v&expanded=true)).

**Download:** https://github.com/DecodeDedan/U-Download/releases/download/android-latest/U-Download-Android.apk

This link always serves the newest version and runs on any Android phone.
Smaller builds for a single CPU type (`arm64-v8a`, `armeabi-v7a`) are attached to
each versioned release.

1. Open the link on your phone and download the APK.
2. Open it; when Android asks, allow installs from your browser or Files app.
3. In YouTube, tap **Share → U-Download**, then **Download**.

The app tells you when a new version is out, and keeps its download engine
(yt-dlp) up to date by itself.

## ✨ Features

### Download Options
- **Multiple Formats**: Download as MP4 (video) or MP3 (audio)
- **Quality Presets**: 360p, 480p, 720p, 1080p, or Best available
- **Smart Defaults**: Optimized settings for best quality and speed

### Advanced Features
- **✂️ Precise Video Trimming**:
  - Per-second slider control
  - Manual time inputs (SS, MM:SS, or HH:MM:SS)
  - Powered by bundled FFmpeg
- **📊 Real-Time Progress**:
  - Live download speed (MB/s)
  - Accurate time remaining (ETA)
  - Visual progress bar
- **📁 Folder Control**:
  - Choose any output directory
  - Settings persist between sessions
  - Smart file naming

### User Experience
- **🎨 Modern UI**: Clean, intuitive interface with smooth animations
- **🌓 Theme Support**: Automatic dark/light theme
- **✅ URL Validation**: Instant feedback on valid YouTube links
- **🔍 Dependency Check**: Built-in tool verification (all bundled!)
- **🚨 Clear Error Messages**: Helpful troubleshooting information

### Technical
- **Zero Installation Required**: All tools bundled (no PATH configuration needed)
- **Multi-threaded Downloads**: aria2c with 16 connections for maximum speed
- **Stays Current**: yt-dlp updates itself between releases (or press Update in Settings)
- **Cross-Platform**: Native installers for all major operating systems

## 🚀 How to Use

1. **Launch U-Download** - All dependencies are already bundled!
2. **Paste YouTube URL** - Supports various YouTube link formats
3. **Choose Format**:
   - MP4 for video downloads
   - MP3 for audio-only downloads
4. **Select Quality** - From 360p to 1080p or Best available
5. **Pick Output Folder** - Choose where to save your downloads
6. **Optional: Trim Video**:
   - Toggle "Trim Video" checkbox
   - Use sliders or manual time inputs (HH:MM:SS)
   - Set precise start and end times
7. **Start Download** - Click the big download button!
8. **Monitor Progress** - Watch real-time speed, ETA, and progress bar

### First Time Setup

On first launch, the app will verify bundled binaries (yt-dlp, aria2c, ffmpeg). Settings → Download engines → **Check** lists each one; if all show ✅, you're ready to download!

## 🔧 Troubleshooting

### Common Issues

**"Download failed" or "Format not available"**
- The site may have changed - press **Update** next to "Download engines" in Settings
- Try a different quality setting
- Ensure you have a stable internet connection

**Linux AppImage won't start**
```bash
# Make sure it's executable
chmod +x U-Download_*.AppImage

# Run from a writable location (not /tmp in some distros)
mv U-Download_*.AppImage ~/Downloads/
cd ~/Downloads/
./U-Download_*.AppImage
```

**macOS: "Apple could not verify U-Download is free of malware" / "Move to Bin"**
1. Click **Done**, not Move to Bin
2. Go to System Settings → Privacy & Security and click **Open Anyway**
3. Or reinstall with the Terminal command under [macOS](#macos), which avoids the prompt

**Windows: "Windows protected your PC" warning**
1. Click "More info"
2. Click "Run anyway"
3. This is normal for unsigned applications

### Still Having Issues?

1. **Check for updates**: Visit the [releases page](https://github.com/DecodeDedan/U-Download/releases)
2. **View bundled tools**: Click "Check Dependencies" button in the app
3. **Report bugs**: Open an [issue on GitHub](https://github.com/DecodeDedan/U-Download/issues)

## 📚 Documentation

- **User Guide**: See `USER_GUIDE.md` for detailed instructions
- **Installation Guide**: See `INSTALLATION.md` for platform-specific notes
- **Developer Guide**: See `DEVELOPER.md` for building from source

## 🛠️ Building from Source

The `yt-dlp`, `ffmpeg`, and `aria2c` binaries bundled into releases are **not** stored in this Git repository — they're fetched from upstream releases at build time to keep the repo lightweight. Before running a dev build or packaging the app yourself, fetch them once:

```bash
scripts/fetch-binaries.sh
```

This detects your platform automatically and downloads the three binaries into `binaries/<platform>/`. Pass a platform name (e.g. `linux-arm64`) to cross-fetch for another target, or `--force` to re-download. See `scripts/fetch-binaries.sh --help` for details. Once fetched, `npm run tauri dev` / `npm run tauri build` will find and bundle them exactly as before — end users of a built release still get everything bundled with zero extra setup.

## 🔒 Privacy & Security

- **No Telemetry**: We don't track or collect any data
- **No Hidden Network Calls**: Only your downloads, update checks with GitHub, and SponsorBlock if you turn it on
- **Open Source**: Full source code available for review
- **Local Processing**: All downloads and trimming happen on your machine

## 🤝 Contributing

Contributions are welcome! Please see `DEVELOPER.md` for:
- Building from source
- Development setup
- Testing guidelines
- Commit conventions

## 📄 License

MIT License - See `LICENSE` file for details

## 🙏 Credits

U-Download is powered by excellent open-source tools:
- **[yt-dlp](https://github.com/yt-dlp/yt-dlp)**: YouTube video extraction
- **[aria2](https://aria2.github.io/)**: Multi-connection download acceleration
- **[FFmpeg](https://ffmpeg.org/)**: Video processing and trimming
- **[Tauri](https://tauri.app/)**: Cross-platform desktop framework
- **[React](https://react.dev/)**: UI framework

## ⭐ Support

If you find U-Download useful, please:
- ⭐ Star the repository
- 🐛 Report bugs
- 💡 Suggest features
- 📢 Share with others

---

**Made with ❤️ by the U-Download team**

