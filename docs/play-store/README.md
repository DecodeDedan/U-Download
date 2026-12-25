# Google Play submission kit

Edition: **Google Play** (`npm run android:play`), app id `com.udownload.files`.
It downloads direct file links, and lists the files an ordinary page links to
(`src/page_files.rs`). Streaming sites are refused.
The full app (`com.udownload.application`) must never be uploaded to Google
Play: it downloads from streaming sites, fetches yt-dlp at run time and offers
its own updates. Each breaks a Play rule, and a suspension can close the
developer account and every account related to it.

## Before the first upload

1. **Make a new upload key.** `udownload.keystore` has been in this public
   repository since its early commits, so it must not sign anything on Play.
   This makes a new one outside the repository, with a random password saved in
   `gen/android/key.properties` (git-ignored). Back up both files:

   ```bash
   bash scripts/make-play-key.sh
   ```

2. **Build the signed bundle:**

   ```bash
   npm run android:play
   ```

   It makes two files in `gen/android/app/build/play/`: one for 64-bit phones,
   one for 32-bit. Upload both to the same release and accept Play App Signing.

3. **Testing rule.** A personal developer account created after 13 November
   2023 needs a closed test with at least 12 testers opted in for 14 days in a
   row before it may publish to everyone.

## Store listing

**App name** (30 max): U-Download: Download Manager

**Short description** (80 max): Save videos, music and files that websites offer. Fast, and it always resumes.

**Full description**

U-Download saves the files that websites offer for download: videos, music, books, documents and apps. Quickly, and without starting over.

Paste a link, or share one from your browser. If it is a file, it downloads. If it is a page, U-Download lists the files the page links to, and you pick the ones you want. It works well with open libraries such as the Internet Archive, Wikimedia Commons and Project Gutenberg.

• Many connections per file, up to 64, for servers that limit each one
• Pause and resume from the last byte, even after the phone restarts
• Several downloads at once, with the rest waiting their turn
• Paste a list of links to queue them all
• A speed limit, for when others need the network
• Keeps working in the background, with a notification
• No account, no ads, no tracking

Files are saved to Download/U-Download.

U-Download does not download from streaming sites or social networks. Please download only what you have the right to.

**Category**: Tools. **Contact**: your support email.
**Privacy policy**: https://u-download.vercel.app/privacy

Graphics in this folder: `icon-512.png`, `feature-1024x500.png`, and
screenshots `1-page`, `2-downloading`, `3-done`, `4-settings`.

## App content answers

| Form | Answer |
| --- | --- |
| Data safety | No data collected, none shared. Links and file names stay on the phone |
| Ads | No |
| App access | Everything works without an account |
| Target audience | 18 and over (nothing in the app is aimed at children) |
| Content rating | Utility; no user content, no violence, no gambling |
| Foreground service: data sync | User-started file downloads that must finish while the app is in the background. Choose "Network processing: Other". The video is `background-demo.mp4` |

## After it is live

The website checks the listing and shows "Get it on Google Play" by itself,
within about half an hour. Nothing needs to be changed there.
