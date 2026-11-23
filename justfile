name := 'cosmic-applet-ai-quota'
appid := 'KubWare.aiquota.CosmicApplet'

rootdir := ''
prefix := '/usr'
target-dir := env('CARGO_TARGET_DIR', 'target')

bin-src := target-dir / 'release' / name
bin-dst := rootdir / prefix / 'bin' / name
desktop-dst := rootdir / prefix / 'share' / 'applications' / appid + '.desktop'
icon-dst := rootdir / prefix / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / appid + '-symbolic.svg'

local-prefix := env('HOME') / '.local'
# GPG key (ID, fingerprint or e-mail) used by `just sign`
gpg-key := env('GPG_KEY', '')

default: build-release

build-release *args:
    cargo build --release {{args}}

test:
    cargo test --release

# System-wide install (use with sudo, after `just build-release`)
install:
    install -Dm0755 {{bin-src}} {{bin-dst}}
    install -Dm0644 res/{{appid}}.desktop {{desktop-dst}}
    install -Dm0644 res/icons/{{appid}}-symbolic.svg {{icon-dst}}

uninstall:
    rm -f {{bin-dst}} {{desktop-dst}} {{icon-dst}}

# Per-user install into ~/.local (no root needed)
install-local: build-release
    install -Dm0755 {{bin-src}} {{local-prefix}}/bin/{{name}}
    install -Dm0644 res/icons/{{appid}}-symbolic.svg {{local-prefix}}/share/icons/hicolor/scalable/apps/{{appid}}-symbolic.svg
    mkdir -p {{local-prefix}}/share/applications
    sed 's|^Exec=.*|Exec={{local-prefix}}/bin/{{name}}|' res/{{appid}}.desktop > {{local-prefix}}/share/applications/{{appid}}.desktop

uninstall-local:
    rm -f {{local-prefix}}/bin/{{name}} {{local-prefix}}/share/applications/{{appid}}.desktop {{local-prefix}}/share/icons/hicolor/scalable/apps/{{appid}}-symbolic.svg

# Restart the panel so it picks up a new build
reload-panel:
    pkill -x cosmic-panel || true

# Build an .rpm (needs `cargo install cargo-generate-rpm`)
rpm: build-release
    mkdir -p dist
    cargo generate-rpm --target-dir {{target-dir}} -o dist/

# Build a .deb inside an Ubuntu 24.04 container, so it runs on Pop!_OS/Ubuntu 24.04
# (a .deb built on Fedora would need a newer glibc). Needs podman.
deb:
    mkdir -p dist
    podman run --rm --security-opt label=disable -v {{justfile_directory()}}:/src:ro -v {{justfile_directory()}}/dist:/out \
        docker.io/library/ubuntu:24.04 bash -c '\
        set -e; export DEBIAN_FRONTEND=noninteractive; apt-get update -qq; \
        apt-get install -y -qq curl ca-certificates build-essential pkg-config libxkbcommon-dev dpkg-dev git >/dev/null; \
        curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null 2>&1; . /root/.cargo/env; \
        cargo install cargo-deb --locked -q; cp -r /src /build; rm -rf /build/target; cd /build; \
        cargo deb --output /out/'

# Sign the packages in dist/: rpm signature, signed SHA256SUMS, exported public key.
# Needs rpm-sign (sudo dnf install rpm-sign) and GPG_KEY=<key id>.
sign:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -z "{{gpg-key}}" ]; then echo "GPG_KEY=<Schlüssel-ID> setzen, z. B.: GPG_KEY=ABCD1234 just sign"; exit 1; fi
    cd dist
    rpmsign --define "_gpg_name {{gpg-key}}" --addsign *.rpm
    sha256sum *.rpm *.deb > SHA256SUMS
    gpg --yes --local-user "{{gpg-key}}" --armor --detach-sign SHA256SUMS
    gpg --armor --export "{{gpg-key}}" > KubWare-signing-key.asc
    rpm --checksig *.rpm || true
    echo "Signiert: $(ls)"

# Build both packages and sign them
dist: rpm deb sign
