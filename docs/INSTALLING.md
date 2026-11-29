# Installing and running Bezziator

Download the 0.1.1 x86_64 AppImage or Flatpak from [GitHub Releases](https://github.com/ricperry/Bezziator/releases/tag/v0.1.1), together with `SHA256SUMS` and `build-info.json`. Locally built copies use `dist/`. Application/desktop/Flatpak/icon identity is `org.bezziator.Editor`.

Verify local artifacts from their directory:

```sh
sha256sum -c SHA256SUMS
```

Run the x86_64 AppImage:

```sh
chmod +x Bezziator-0.1.1-x86_64.AppImage
./Bezziator-0.1.1-x86_64.AppImage
```

If FUSE is unavailable, use `APPIMAGE_EXTRACT_AND_RUN=1 ./Bezziator-0.1.1-x86_64.AppImage`. Host glibc and graphics drivers remain system requirements; the current measured glibc floor is 2.39 (see `build-info.json`). Fedora/GNOME/Wayland is the development target; older Linux distribution compatibility is unverified.

To install the Flatpak yourself:

```sh
flatpak install --user ./Bezziator-0.1.1-x86_64.flatpak
flatpak run org.bezziator.Editor
```

The bundle targets GNOME Platform50 and includes a Flathub runtime-repository hint, so installation may download the runtime. It grants Wayland/fallback-X11, shared IPC and graphics-device access. File choosers use the desktop portal; there is no blanket home or network access. The package is not listed on Flathub and provides no automatic update feed. Flatpak private data belongs to `~/.var/app/org.bezziator.Editor/`.

See [first steps](USING_BEZZIATOR.md), [build instructions](BUILDING.md) and [accessibility limits](ACCESSIBILITY.md). Package staging/owned-session smoke checks do not establish exhaustive GNOME portal, clean-system or cross-distribution acceptance.
