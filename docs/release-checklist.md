# Release checklist

How to cut a release and what to test before telling friends.

## Cutting a release

1. Make sure `main` is green in CI (the Latest run on the commit you will tag). Neither that run nor a release waits for the Mac tests, so look at the last `Mac tests` run too: that is where a Mac fault shows. A red one is fixed first; one still waiting for a Mac holds nothing up. To rehearse without publishing, run the Release workflow by hand from the Actions tab (Run workflow on `main`): it does everything except create the release.
2. Set `version` under `[workspace.package]` in the root `Cargo.toml`, write what is new in plain words in `docs/releases/v0.2.0.md` (the tag's name), and commit both. The game shows this version and the commit (from `crates/gc_game/build.rs`).
3. Tag the commit and push the tag, which must be `v` plus that version:
   `git tag v0.2.0` then `git push origin v0.2.0`. The workflow refuses a tag that does not match the version or has no notes.
4. The Release workflow builds both zips from the tagged commit and attaches them to a GitHub Release for the tag. It runs no Mac test. It runs the Linux and Windows tests only if the commit's Latest run has not already passed them (so it is quickest once that run has finished). If a job fails, nothing is published.
5. Open the release page. Check the files are there: `Grubcraft-macOS.zip`, `Grubcraft-Windows.zip`, `SHA256SUMS` (the checksum of each zip, for anyone who wants to check a download), and what the game's Update button needs: `build.txt` and the two zips called `without-art`. From this moment on, players of older versions are offered this one.
6. Run the tests below. If one fails, delete the release and the tag, fix, and tag again.

Everyone in a LAN game must run the same build. Send all friends the same release.

The newest build from `main` is always on the Releases page too, as the prerelease called "latest" (made by the Latest workflow after all of CI passes on each push to `main`). It holds the two zips, the same two `without-art`, `SHA256SUMS` and `build.txt` (which the game reads to offer updates). Builds from "latest" update to the newest "latest", versioned releases to the next versioned release (docs/10, Updates). Use it for quick tests; use a versioned release when everyone needs the same build.

## What to test

Do this from the downloaded zip on a machine with no repo checkout. Not from `target/`.

### Windows

- The zip holds a `Grubcraft` folder with `grubcraft.exe`, `grubcraft.pdb` and `Read me.txt`.
- SmartScreen shows. More info, then Run anyway, starts the game.
- The main menu appears within half a minute of the first start (a black window for longer means the shaders are being built slowly; see docs/10, Windows).
- Try it once on a PC without the Visual C++ Redistributable (a fresh Windows install or a Windows Sandbox): the game must start there too.
- The firewall question appears when hosting. Allow on Private networks.
- The main menu, a battle with AI, and sound all work.

### Mac

- The zip holds `Grubcraft.app` and `Read me.txt`.
- Right-click, Open, confirm starts the game. Try it on both an Apple Silicon and an Intel Mac if you can.
- The local network question appears. Allow it.
- The main menu, a battle with AI, and sound all work.
- Updates (Mac or Windows): on a machine with the version before this one, the main menu offers this version. Click Update, then Restart now; the new version starts and the text at the bottom left shows its number.

### LAN battle (one Mac and one Windows PC, same Wi-Fi)

- Each machine shows the other's game in the Join list.
- Joining by join code works. Joining by address works.
- The lobby shows the same version on both. Start works.
- A short battle ends with no desync message.
- Quit one game mid-battle and start it again. It rejoins.

### Crash reports

- Start the game from a terminal as `grubcraft --crash-test` (on a Mac: `Grubcraft.app/Contents/MacOS/grubcraft --crash-test`). It panics on purpose. The game folder (`%APPDATA%\Grubcraft` on Windows, `~/Library/Application Support/Grubcraft` on a Mac) now holds a `crashes/crash-….txt` naming the build, the GPU and a backtrace with function names, and `logs/grubcraft.log` ends with a `PANIC` line.
