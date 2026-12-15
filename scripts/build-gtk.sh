#!/usr/bin/env bash
# Optional private GTK build for Pop!_OS. Run from the repository root.
set -euo pipefail

prefix="$PWD/target/gtk24"
mkdir -p "$prefix" target/gtk-build
pkg-config --print-errors --exists 'wayland-client >= 1.24' 'wayland-protocols >= 1.48'
system_im="/usr/lib/$(cc -print-multiarch)/gtk-4.0/4.0.0/immodules"

export PATH="$prefix/bin:$PATH"
export PKG_CONFIG_PATH="$prefix/lib/pkgconfig:$prefix/share/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
export LD_LIBRARY_PATH="$prefix/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export XDG_DATA_DIRS="$prefix/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
cd target/gtk-build

build_library() {
    local package=$1 url=$2 checksum=$3 archive=${2##*/}
    shift 3
    if [[ ! -f $archive ]]; then
        curl --fail --location --retry 2 --output "$archive.part" "$url"
        mv "$archive.part" "$archive"
    fi
    echo "$checksum  $archive" | sha256sum --check
    if [[ ! -f b-$package/build.ninja ]]; then
        tar -xf "$archive"
        meson setup --wrap-mode=nofallback --prefix="$prefix" --libdir=lib \
            --buildtype=release -Doptimization=2 "$@" "b-$package" "$package"-*/
    fi
    ninja -C "b-$package" -j "${JOBS:-4}" install
}

gnome=https://download.gnome.org/sources
build_library glib "$gnome/glib/2.90/glib-2.90.2.tar.xz" \
    edf473b4f5ee70a31d2410622ee605dc4a2c8c46dbc0ec53c9abbaf3960232fd \
    -Dtests=false -Dintrospection=disabled -Dman-pages=disabled -Dselinux=disabled \
    -Dsysprof=disabled -Dlibmount=disabled -Dnls=disabled
build_library cairo https://www.cairographics.org/releases/cairo-1.18.6.tar.xz \
    1c767308174337a74694da0f3ec069c271452163a1ef4540964c50c301f157d4 -Dtests=disabled
build_library harfbuzz https://github.com/harfbuzz/harfbuzz/releases/download/11.5.1/harfbuzz-11.5.1.tar.xz \
    972a60a8d274d49e70361da6920c3a73dfb0fb4387f6c6811906a47ba634d8a1 \
    -Dtests=disabled -Dutilities=disabled -Dintrospection=disabled -Ddocs=disabled \
    -Dicu=disabled -Dgobject=enabled
build_library fontconfig https://deb.debian.org/debian/pool/main/f/fontconfig/fontconfig_2.17.1.orig.tar.gz \
    f07504cef87f171ee1748352e2df9b9f125352f620fa0d03a9284306ea2c40a4 \
    -Ddoc=disabled -Dtests=disabled -Dcache-build=disabled -Ddefault-fonts-dirs=/usr/share/fonts
build_library pango "$gnome/pango/1.58/pango-1.58.3.tar.xz" \
    bab2411e28bfa926997be9846761ca67f6eb333f57d3bd6ef27fc576f9a38aac \
    -Dintrospection=disabled -Dbuild-testsuite=false -Dbuild-examples=false -Dman-pages=false
build_library gtk "$gnome/gtk/4.24/gtk-4.24.2.tar.xz" \
    05561abc25d1b1400136bf79ab68830cb4b053d1922ae97e551b3f19755bf3cb \
    -Dmedia-gstreamer=disabled -Dvulkan=disabled -Dintrospection=disabled -Dbuild-demos=false \
    -Dbuild-testsuite=false -Dbuild-tests=false -Dbuild-examples=false -Dman-pages=false

# Keep the desktop's installed input methods (e.g. IBus) available to GTK.
if [[ -d $system_im && ! -e $prefix/lib/gtk-4.0/4.0.0/immodules ]]; then
    mkdir -p "$prefix/lib/gtk-4.0/4.0.0"
    ln -s "$system_im" "$prefix/lib/gtk-4.0/4.0.0/immodules"
fi

cat > "$prefix/env" <<'ENV'
export PKG_CONFIG_PATH="$PWD/target/gtk24/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
export LIBRARY_PATH="$PWD/target/gtk24/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-C link-arg=-Wl,--disable-new-dtags,-rpath,$PWD/target/gtk24/lib"
ENV
