# RGB Controller

One Windows app for all the lights of a PC, instead of a program from every maker.

<img alt="The app's picture of the setup: two monitors, an open case with two fans and a graphics card, and a keyboard, all lit in pink" src="docs/setup.png" width="480">

- **One colour for everything**, or a colour, effect, speed and brightness for each device.
- **A picture of the setup** that shows what each device is doing. Click a device to change it.
- **Remembers your choices** and puts the lights back when it starts.
- **Light on the PC.** Close to no processor time while nothing changes.

## What it works with

It only talks to the exact models below, all checked on the real thing. Anything else is left alone,
even if it looks similar, because the wrong command can do damage.

| Device | How it is reached |
|---|---|
| CIDOO V87 keyboard, by cable or its 2.4 GHz receiver | USB, VIA protocol |
| MSI MAG B550 Tomahawk, and the fans and strips on its light headers | USB, Mystic Light |
| Colorful iGame RTX 3080 Ti Advanced | NVIDIA's driver, I²C |
| ASUS ROG Strix XG27AQDMG monitor, the lights on the back | USB, Aura |
| The same monitor, the logo on the front | Video cable, DDC/CI |

## Light Finder

A second, separate program for PCs with other devices. It lists everything that could have lights and
saves that as a text file, which is the first step to adding support for them. It only reads what
Windows already knows: no device gets a command, and serial numbers and names of people stay out of
the file.

## Building it

Needs [Rust](https://rustup.rs) with the MSVC toolchain, on Windows 10 or 11.

```powershell
cargo run --release
```

```powershell
cargo run --release --bin light-finder
```

## Thanks

What the motherboard, graphics card and monitor expect to be told comes from the work of the
[OpenRGB](https://openrgb.org) project.

This app has nothing to do with the makers of these devices. Use it at your own risk.
