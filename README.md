<p align="center">
  <img src="assets/icon.png" alt="" width="112">
</p>

<h1 align="center">RGB Controller</h1>

<p align="center">
  All the lights in your PC, in one app.
  <br>
  For Windows, written in Rust.
</p>

<p align="center">
  <a href="#works-with">Works with</a> ·
  <a href="#light-finder">Light Finder</a> ·
  <a href="#build-it">Build it</a>
</p>

<p align="center">
  <img src="docs/app.webp" alt="RGB Controller with a list of devices on the left, effects and colours in the middle, and on the right a picture of the whole setup with its lights moving: two monitors, an open case with two fans and a graphics card, and a keyboard">
</p>

Every maker of lights has its own program for them. This is one app for all of mine: keyboard, fans,
motherboard, graphics card and monitor.

- **Everything at once, or one by one.** Pick one colour for the whole setup, or give each device its
  own colour, effect and brightness.
- **See it before you look under the desk.** The picture of the setup lights up and moves along with
  the real thing. Click a device in it to change it.
- **It remembers.** Your lights come back the way you left them.
- **Easy on the PC.** It uses next to no processor time.

## Works with

| Device | Effects | Connection |
|:--|:-:|:--|
| **CIDOO V87** keyboard | 24 | Cable or 2.4 GHz receiver |
| **MSI MAG B550 Tomahawk** motherboard, with the fans and strips plugged into it | 14 | USB, inside the PC |
| **Colorful iGame RTX 3080 Ti Advanced** graphics card | 3 | NVIDIA's driver |
| **ASUS ROG Strix XG27AQDMG** monitor, lights on the back | 5 | USB |
| The same monitor, logo on the front | On or off | Video cable |

These are the exact models I own and have tested. RGB Controller leaves everything else alone.

## Light Finder

Got other devices? Light Finder is a small program that lists everything in a PC that could have
lights. That list is the first step to adding them.

<p align="center">
  <a href="https://github.com/abdullahlheab/rgb-controller/releases/latest/download/Light-Finder.exe"><b>Download Light Finder</b></a>
  <br>
  <sub>Windows 10 or 11, 64-bit. Nothing to install.</sub>
</p>

1. Open it and answer the questions you know the answer to.
2. Press **Save the report**.
3. Send "Lights report.txt" from your desktop to whoever asked you for it.

It only looks. Your lights and settings stay as they are, nothing is sent anywhere, and the report
leaves out serial numbers and your name.

> [!NOTE]
> Windows warns you the first time, because the program isn't signed. If you trust the download,
> choose **More info**, then **Run anyway**.

## Build it

You need [Rust](https://rustup.rs) and Windows 10 or 11.

```powershell
git clone https://github.com/abdullahlheab/rgb-controller
cd rgb-controller
cargo run --release
```

For Light Finder, end with `cargo run --release --bin light-finder` instead.

## Thanks

To [OpenRGB](https://openrgb.org), whose work showed how to talk to the motherboard, the graphics card
and the monitor.

<sub>A hobby project, not connected to the makers of these devices.</sub>
