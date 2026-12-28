[English](quasar-sink.md) | [Українська](quasar-sink.uk.md) | [Русский](quasar-sink.ru.md)

# Sound straight to your DAC: quasar-sink

A web page can't play bit for bit: the browser sends its sound through the system's mixer,
which converts the rate, mixes in other sounds and turns DSD into PCM. **quasar-sink** is a
small program that does what the page can't: it takes your DAC for itself while it plays
(exclusive mode), opens it at each track's own rate and depth, sends PCM exactly as it is in
the file and DSD as DSD (native DSD or DoP), with no volume control of its own — the
DAC's knob is the volume.

The player on the site stays where it is: you choose tracks, seek and see the analyzer as
always; only the sound goes to quasar-sink. A browser extension connects the two (a page
alone may not talk to programs in your home network); for quasar-sink on this very computer the
player can do without it, see [Without the extension](#without-the-extension).

Two ways to use it:

- **On this computer** — a USB DAC plugged into the computer you browse on (Windows, macOS,
  Linux).
- **In your home network** — a Raspberry Pi or another Linux box next to your hi-fi (with
  GentooPlayer, say) with a DAC on USB or I2S; the browser on any computer of the network
  sends it the music.

You need a desktop Chrome, Edge, Brave or another Chromium browser (Firefox and Safari can't
run the extension yet). Both are free; everything is on the
[releases page](https://github.com/extoor/audiocore/releases).

## Windows

1. Download `QuasarSink-Setup-<version>.exe` from the
   [latest release](https://github.com/extoor/audiocore/releases/latest) and run it (or
   `QuasarSink-<version>.msi`, if you prefer — it is the same). No administrator rights are
   needed: it installs for you alone.
2. The installer is not signed yet, so Windows SmartScreen warns once: click **More info**,
   then **Run anyway**.
3. At the end the program starts, and a speaker icon appears by the clock. Its menu says
   what it is doing (the DAC free, playing on it and how, an error), opens its log and the
   extension's folder, and can turn off starting at sign-in.
4. Then the installer shows how to add the extension (below): it lies in the program's
   folder, `%LOCALAPPDATA%\Programs\Quasar Sink\extension`.

The DAC: in Windows' sound settings, the device's **Properties → Advanced**, keep **Allow
applications to take exclusive control of this device** on (it is by default). DSD goes as
DoP; native DSD only through the ASIO driver of your DAC's maker, if it has one (quasar-sink
finds it by itself).

Update: run the newer installer over the old one; the icon closes and starts again by
itself. Remove: **Settings → Apps → Quasar Sink**. Quietly, without windows (for scripts):
`QuasarSink-Setup-<version>.exe /S` or `msiexec /i QuasarSink-<version>.msi /qn`.

## macOS

With [Homebrew](https://brew.sh), in Terminal:

```
brew install extoor/tap/quasar-sink
quasar-sink service start
```

The second command makes it start at each login (and restart if it stops). The USB DAC is
found by itself, also one plugged in later. Update: `brew update && brew upgrade`. Remove:
`quasar-sink service stop`, then `brew uninstall quasar-sink`.

On a Mac DSD always goes as DoP (macOS has no native DSD). While it plays the DAC is taken
for quasar-sink alone, so other programs are silent; on a pause it is let go. Set the
volume on the DAC itself or to the full in **Audio MIDI Setup**: the system's volume would
change the samples.

## Linux

On a desktop: download `quasar-sink-linux-amd64` (or `-arm64`) from the
[latest release](https://github.com/extoor/audiocore/releases/latest), then:

```
chmod +x quasar-sink-linux-amd64 && mv quasar-sink-linux-amd64 ~/.local/bin/quasar-sink
mkdir -p ~/.config/quasar-sink
quasar-sink token --new ~/.config/quasar-sink/token
quasar-sink browser install
quasar-sink serve --listen 127.0.0.1:7700 --token-file ~/.config/quasar-sink/token
```

Keep the last one running (a user service of your desktop, or a terminal). Native DSD works
where the DAC's driver offers it (many USB DACs), otherwise DoP.

## Raspberry Pi and other Linux players

As root on the Pi (GentooPlayer, or any Linux with OpenRC or systemd), one line:

```
curl -fsSL https://github.com/extoor/audiocore/releases/latest/download/install.sh | sh -s -- --enable
```

It installs the program as a service that starts at boot, finds a USB DAC by itself (a DAC
on I2S: add `--device hw:CARD=<name>,DEV=0`; `quasar-sink devices` lists them) and makes
the pairing token: `cat /etc/quasar-sink/token` shows it. It gets along with mpd, Roon or
Diretta on the same Pi: it holds the DAC only while it plays, and when another player has
it, the site's player says so. The same line updates it; `… | sh -s -- --uninstall`
removes it.

In the extension's window click **Find in the network**: the device is added with its
address (`ws://quasar-<its host name>.local:7700`) and its token by itself — it gives its
token to this extension, and only to it, at an address of your home network. Nothing to
copy. It gives it once, within an hour of the service's start (an update or a reboot
starts it). Your other computers get the device from the extension itself, by Chrome's
sync, if they are signed in to the same account; how another one gets in — below, *One more
player*. In a shared or guest network turn that off: put `QS_OPTIONS="--no-auto-token"` in
`/etc/conf.d/quasar-sink` (`/etc/default/quasar-sink` with systemd) and restart the service;
then the token is pasted by hand (`cat /etc/quasar-sink/token` on it). A device not found
(another network): type its IP, a name (it is shown in the player: `Pi`) and the token.

## The browser extension

Not in the stores yet, so it is added by hand, once:

1. Get its folder: on Windows it came with the program; elsewhere download
   `quasar-sink-extension-<version>.zip` from its
   [release](https://github.com/extoor/audiocore/releases) and unpack it.
2. Open `chrome://extensions` (`edge://extensions`, `brave://extensions`), turn on
   **Developer mode**, click **Load unpacked** and choose that folder.
3. Pin its icon (the speaker) next to the address bar. On the site, click it and **Allow on
   …** (the site's name).

quasar-sink on this computer is found by itself, token and all; a device in the network is
added in its window (above). The browser may remind you of extensions in developer mode —
that is expected while it isn't in a store. After an update press ↻ on its card.

## Without the extension

For quasar-sink on this very computer (0.16.0 or newer) the extension is not needed. The site
is connected once, on quasar-sink's own page:

1. Click **connect** — in the strip at the top of the site's pages, on this guide's page
   (above), or in the player: **O**, **Output**, then **quasar-sink here** › *connect*. You
   don't have to play anything first.
2. quasar-sink's page opens (`http://127.0.0.1:7700/`, on this computer only) and asks
   whether this site may use it: **allow**.
3. You're back where you were (what played plays on). Chrome may ask once whether the site
   may reach apps and services on this device — allow it. From then on the device is in
   **Device** as with the extension.

Each site allowed gets its own key, and only its pages can use it; quasar-sink's page lists
the sites allowed — remove one, and its key stops working. The page opens from the menu of
the quasar-sink icon by the clock too: **Sites and devices…**.

A device in the home network (a Raspberry Pi) works without the extension too, through
quasar-sink on this computer (0.14.0 or newer here and there): on quasar-sink's page,
**Devices in the network** › *find in the network*. quasar-sink here looks for it, takes its
key and keeps it; the device then comes into **Device** in the player by its name. If it says
the device is paired already, let this computer in (below) and look again. *forget* there
drops a device.

## One more player

A device lets a new player in by itself only once, within an hour of its service's start.
Later, whoever is connected already lets the next one in (quasar-sink 0.20.0 on the device):

- in the Quasar Player app: **Output**, the device, **Connect one more player** (**Let a browser
  in** on the owner's phone, below);
- in the extension's window: **Let one in** beside the device;
- on quasar-sink's page of a computer: *let one more player in* beside the device;
- on the device itself: `quasar-sink pair` (on a Raspberry Pi — as root).

The device then waits 10 minutes for one new player: press *find* or *connect* on it.

## A phone: the owner and the guests

With quasar-sink 0.21.0 and the Quasar Player app 0.18.0 the device tells its players apart, and the
first phone gets in without any key to type:

1. In the app: **Output**, **Find Quasar Sink**, **Connect** beside the device. The phone and the
   device are in the same network.
2. **Turn the volume down**: switch the speakers on, set a comfortable volume, press **Play the
   melody**. The device plays a short melody with a one-time code in it, the phone listens. If it
   did not make it out — a little louder, and once more. The other two melodies are a matter of
   taste.
3. Save the **recovery code** outside the phone, as a picture or on paper: a new phone becomes the
   owner by it if this one is lost.

A phone connected before keeps playing; **Make this phone the owner** in the device's settings does
the same with no melody.

The owner's phone lets others in: **Guest**, or **Another phone of mine**, shows a QR code; on the
other phone — **Output**, **Scan a QR code**. The code works for ten minutes, for one phone. **Who
plays here** lists them all; a phone removed goes quiet at once and may be let in again. With an
owner a browser is let in by them too: **Let a browser in**.

**Reset the connections** makes the device forget everybody: the owner's phone, the guests, the
browsers, the sites. The same — on quasar-sink's page of a computer, or `quasar-sink reset --yes` on
the device. When there is neither the phone nor the recovery code nor a keyboard, on a Raspberry Pi:
switch it off and on five times in a row, each time for less than a minute; from the second time on
it answers by as many notes, wait for them. Pulling the plug is hard on an SD card, so this is
the last way.

## Who plays

Several players may be connected at once; the sound is the one's who pressed play last. A page
opened or a track on a pause stops nobody's music, and the player that was stopped says so.

What another player plays (a guest's phone, a browser) stands in your own player, on the site and in the app, as if you had started
it: pause it, go on, move in the track, turn to the next one, without playing anything of your own first. Of that and your own
track, the one started last is shown. Everybody let in on the device can. It takes quasar-sink 0.22.0 and the app 0.22.0; an older
player is only paused and let go on.

## In the player

Open the player, press **O** (the options), then **Output**. Under **Device** your devices
appear by their names, each with **auto** (its own choice of output) and its outputs: pick
one. What it can't play (tracker modules, ZX Spectrum music, MIDI) plays in the browser
and the next track goes back to the device. The line under the track's format says what the
DAC got: `Out: Pi 96 kHz bit-perfect`, `Out: Mac DSD128 DoP`, `Out: Pi DSD256 native`.

A device shows by its mDNS name (`gentooplayer`, `macbookair`) unless it has a short one:
on quasar-sink's page (`http://127.0.0.1:7700/` on that computer) type it under **Name in
the player** — `Pi`, `Mac`, `Win` — and **save**; on a Pi, `install.sh --alias Pi` (or
`QS_ALIAS="Pi"` in its settings, then restart the service). A name changed there, on this
computer or on a device in the network, shows in the player by itself while the Output page
is open (within about 15 seconds), else at the next connection.

The rows of the Output page while a device is the output:

- **Files to the device** — *it downloads* (the device fetches the track from the site
  itself: once, not through your computer) or *via the browser* (the page sends it the
  bytes).
- **Analyzer sound** — where the analyzer and MilkDrop get their sound: *as the files*
  (the default), *from the device* or *in the browser*.
- **DSD** — *auto* (native, else DoP, else PCM), *native*, *DoP*, *off (→ PCM)*. Choose DoP
  only for a DAC known to take it: one that doesn't plays it as loud noise.
- **DSD → PCM** — the rate DSD is made PCM at, when it is: 88.2 … 1411.2 kHz or *max*.
- **DSD filter**, **DSD phase**, **DSD band** — how that PCM is made: a *sharp* or *soft*
  roll-off, *linear* or *minimum* phase (no ringing before a sound), a *normal* or *wide*
  band (from DSD128: up to 80 kHz). A matter of taste: try them while it plays.

- **Resampler** — a rate the output does not take (a Bluetooth speaker takes 44.1 kHz alone;
  DAB+ radio is 48): the device converts the track to one it does — *best* (the default),
  *high* or *fast* —, or with *off* it doesn't play it (bit for bit only). Then it is **not
  bit-perfect**: beside the row it says from which rate to which (`48→44.1 kHz`), the icon's
  menu and the log say "not bit-perfect"; the player's `Out:` line shows the arrow (`→44.1 kHz`).

Each *auto* says in brackets what it means: `auto (DoP)`, `auto (352.8 kHz)`, `auto (sharp)`,
or `(not in use)` while nothing is made PCM.

## If something goes wrong

- *The device doesn't answer* — is the program running (the icon by the clock,
  `quasar-sink service status` on a Mac, the service `quasar-sink` on the Pi)? Is the
  address and the token in the extension right? The track goes on in the browser meanwhile.
- *ЦАП занят: mpd* (the DAC is busy) — another player holds it: pause it there.
- *Nothing in Output* — the site not allowed in the extension (its icon → Allow on …), or the
  page opened before the extension was added: reload it.
- *Loud noise on DSD* — DoP chosen for a DAC that doesn't decode it: set DSD to *auto* or
  *off*.
