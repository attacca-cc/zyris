# Zyris for NixOS: the released .deb, patched to run against nixpkgs' libraries.
#
# Repackaged rather than built from source: the build downloads ONNX Runtime and the web UI's
# packages, which Nix's sandbox forbids, and the .deb is the same binary every other Linux gets.
# `wrapGAppsHook3` is what makes it render: without the GSettings schemas on XDG_DATA_DIRS,
# WebKitGTK on Wayland lays the page out at a zoom of -1/96.
{
  lib,
  stdenv,
  fetchurl,
  dpkg,
  autoPatchelfHook,
  wrapGAppsHook3,
  webkitgtk_4_1,
  gtk3,
  libsoup_3,
  glib,
  glib-networking,
  cairo,
  pango,
  gdk-pixbuf,
  atk,
  harfbuzz,
  openssl,
  alsa-lib,
  pipewire,
  libgbm,
  libayatana-appindicator,
  libxkbcommon,
  libxcb,
  libx11,
  dbus,
  wayland,
  libGL,
  vulkan-loader,
  # Lite: the tray-only build with speech and the window taken out; see "Lite" in the README.
  # Not named `lite`, which callPackage would fill with the nixpkgs package of that name.
  withoutSpeech ? false,
}:

stdenv.mkDerivation (finalAttrs: {
  pname = if withoutSpeech then "zyris-lite" else "zyris";
  version = "0.5.0";

  src = fetchurl {
    url = "https://github.com/attacca-cc/zyris/releases/download/v${finalAttrs.version}/Zyris${lib.optionalString withoutSpeech "-Lite"}_${finalAttrs.version}_amd64.deb";
    hash =
      if withoutSpeech then
        "sha256-DVjAirfdo6sEuUNq+UF9ZISK4v4DLAHD7oohd0mZp3Y="
      else
        "sha256-fNkrKDCGWgrinvmTDPXAXJwgiVHKhkRUof/iW66gCVg=";
  };

  nativeBuildInputs = [
    dpkg
    autoPatchelfHook
    wrapGAppsHook3
  ];

  buildInputs = [
    webkitgtk_4_1
    gtk3
    libsoup_3
    glib
    glib-networking
    cairo
    pango
    gdk-pixbuf
    atk
    harfbuzz
    openssl
    alsa-lib
    pipewire
    libgbm
    libxkbcommon
    dbus
    libxcb
    libx11
    wayland
    vulkan-loader
  ];

  # Loaded with dlopen, so autoPatchelf cannot see them in the binary: the tray, and the
  # graphics the webview and the GPU backends reach for.
  runtimeDependencies = [
    libayatana-appindicator
    libGL
    vulkan-loader
  ];

  unpackPhase = ''
    runHook preUnpack
    dpkg-deb -x $src .
    runHook postUnpack
  '';

  # A white window over a node that runs fine, seen on NixOS with KDE Plasma: WebKitGTK's
  # accelerated compositing goes through the system's GL driver, which need not be the Mesa this
  # package was built against, and when the two disagree the page is never drawn. The window is a
  # settings page and a transcript, which the software path draws the same. A value somebody set
  # themselves is left alone, as `main.rs` does for the DMABUF renderer.
  preFixup = ''
    gappsWrapperArgs+=(--set-default WEBKIT_DISABLE_COMPOSITING_MODE 1)
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p $out
    cp -r usr/* $out/
    runHook postInstall
  '';

  meta = {
    description = "A desktop node for Attacca: talk to your agent, and let it use this computer";
    homepage = "https://zyris.attacca.cc";
    license = lib.licenses.asl20;
    mainProgram = "zyris";
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
})
