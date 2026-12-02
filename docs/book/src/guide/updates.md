# Updates and privacy

Torno tells you when a newer release is out. It never installs anything without a click, and
the check sends nothing about you or your designs.

The check, the download and the windows are the Nodalia suite's own, the same in every Nodalia
app (`nodalia-update`), drawn in the engineering suite's look: a title bar with a close button,
the new version and the one you have, the release notes in a sunken frame, and the buttons under
a rule.

## What you see

Torno checks once a day, about twenty seconds after it starts, and says nothing unless there is
something to install. When a newer stable release exists, a window offers it with the version,
its release notes and the choices that fit your installation:

- **Update now** downloads the package, checks it and installs it (see the table below).
- **Release page** opens the release in your browser, for copies that something else manages.
- **Later** closes the window; the next check offers the release again.

**Preferences ▸ General ▸ Updates** has **Check for updates automatically** (on by default) and
**Check now**, which checks right away and says what it found. **Help ▸ Check for updates** runs the
same check, including from the macOS menu bar. The window shows progress, offers the update when a
newer version exists, or says **Torno is up to date.** If the check fails, it shows why. Manual
checks work even when automatic checks are turned off.

## Updating in one click

Where Torno can replace itself safely, the window has **Update now**:

| Installed as | Update now does |
|---|---|
| AppImage | Downloads the new AppImage next to the old one, verifies it, replaces the old file and restarts Torno |
| macOS | Downloads and verifies the `.dmg`, replaces `Torno.app` where it is installed, checks that the new app is signed by the same publisher and starts it; if the new copy doesn't start, the old one is put back |
| Windows installer (`.msi`) | Downloads and verifies the `.msi`, then closes Torno and starts the installer, which opens the new version |

Every download is verified before anything changes: its SHA-256 must match the digest GitHub
publishes for that file in the release, and nothing is installed without one. A download that
doesn't verify is deleted and the installed copy is left as it was. A download that drops or
stalls picks up where it stopped instead of starting over.

The install waits until no design has unsaved changes. Torno never closes a design for you: save
it, or close it, and the downloaded update installs.

Copies that something else manages (a package from a distribution, a development build), portable
copies and copies in a folder you cannot write to are pointed at the release page instead: the
window says so and opens it.

## What is sent

One HTTPS request a day, to GitHub's releases for Torno (`getnodalia/torno`), with a generic
`User-Agent`. **Update now** then downloads the one package from the release's own
`github.com/getnodalia/torno/releases/download/…` link. That's all: no version number of yours
beyond what the request itself says, no machine or user identifier, no usage data, no cookies.
GitHub sees the request like any other visit (your IP address, the time); see
[GitHub's privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).
Torno compares the answer with its own version on your computer.

- Offline, or GitHub doesn't answer: nothing is shown by an automatic check, and it is tried
  again at the next start. **Check now** says what went wrong.
- GitHub's limit for anonymous requests (60 an hour per address, shared by everything on the
  network) is respected: when it is spent, the release page, which is not counted, says whether a
  newer version exists, and the window offers that release with its page only.
- Turning off **Check for updates automatically** stops the daily check; only **Check now** asks.
- Setting the environment variable `TORNO_UPDATE_CHECK=0` turns all checks off, for example on
  managed machines.
- On Windows an organization can turn the checks off, or keep them on, for everyone with a
  policy: see [Managing Torno in an organization](managed-deployment.md).
- `TORNO_UPDATE_FEED=<file>` reads a release answer from a file instead of asking GitHub, for tests
  and screenshots.

Builds you compile yourself and the browser app never check by themselves. The browser app
updates itself: reload the page to get the latest version. When the network is unavailable, or
the update can't finish downloading in time, the saved version opens instead, and the download
continues for the next reload.

## Managed by a launcher

The [Nodalia Launcher](https://github.com/getnodalia/nodalia-launcher) installs and updates the
Nodalia apps, Torno among them. A copy it installed updates the same way as any other copy of its
kind (an AppImage, the macOS app, the Windows installer), through the same verified download. A
program that installs and updates Torno some other way, such as a distribution's package manager,
gets the release page instead of a replacement.

## Versions

Release builds compare versions as [semver](https://semver.org): a pre-release (`0.3.0-rc.1`) is
older than its release, so release candidates are offered their final release.
