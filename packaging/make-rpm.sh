#!/bin/sh
# Build a Fedora RPM for edit-gui.
#
# Dependencies are vendored into the source tarball, so the actual RPM build
# runs fully offline (no network needed inside %build).
#
#   ./packaging/make-rpm.sh
#
# Result: dist/edit-gui-<version>-1.fcXX.x86_64.rpm
set -eu

cd "$(dirname "$0")/.."
ROOT=$PWD
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
NAME=edit-gui
TOP=$ROOT/rpmbuild
STAGE=$TOP/stage/$NAME-$VERSION
DIST=$ROOT/dist

echo "==> preparing source tree (version $VERSION)"
rm -rf "$STAGE"
mkdir -p "$(dirname "$STAGE")" "$DIST"
mkdir -p "$STAGE/.cargo"
cp -a Cargo.toml Cargo.lock LICENSE README.md src assets "$STAGE"/

echo "==> vendoring crates"
(cd "$STAGE" && cargo vendor --versioned-dirs vendor > /dev/null)

cat > "$STAGE/.cargo/config.toml" <<'CFG'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"

[net]
offline = true
CFG

echo "==> creating source tarball"
tar -C "$TOP/stage" -czf "$DIST/$NAME-$VERSION.tar.gz" "$NAME-$VERSION"
ls -lh "$DIST/$NAME-$VERSION.tar.gz"

echo "==> rpmbuild"
mkdir -p "$TOP/tmp"
TMPDIR="$TOP/tmp" rpmbuild -bb \
    --define "_topdir $TOP" \
    --define "_sourcedir $DIST" \
    --define "_tmppath $TOP/tmp" \
    --define "_builddir $TOP/BUILD" \
    packaging/$NAME.spec

echo "==> collecting results"
find "$TOP/RPMS" -name '*.rpm' -exec cp -v {} "$DIST"/ \;
ls -lh "$DIST"/*.rpm
