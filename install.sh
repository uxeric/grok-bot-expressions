#!/usr/bin/env bash
# expressions installer: builds `expressions` from source and installs it for the current user.
# Run it again to update. --kiosk also takes tty2 for the face.
#
#   ./install.sh                 # from a checkout: builds that checkout
#   curl -fsSL https://raw.githubusercontent.com/uxeric/grok-bot-expressions/HEAD/install.sh | bash
#   curl -fsSL .../install.sh | bash -s -- --kiosk
#   curl -fsSL .../install.sh | bash -s -- --kiosk --skull   # the kiosk shows the skull
#   curl -fsSL .../install.sh | bash -s -- --kiosk --neon    # the kiosk shows the neon sign
#   ./install.sh --force         # rebuild even when the installed expressions is up to date
#   ./install.sh --uninstall     # removes expressions and gives tty2 back
#
# Settings (environment variables):
#   EXPRESSIONS_REPO        git URL to clone       (default: https://github.com/uxeric/grok-bot-expressions.git)
#   EXPRESSIONS_REF         branch or tag to build (default: the repo's default branch)
#   EXPRESSIONS_PREFIX      install prefix         (default: ~/.local)
#   EXPRESSIONS_SOURCE_DIR  build this directory instead of cloning
#   EXPRESSIONS_YES=1       answer yes to prompts (Rust, cage, foot, wlr-randr, taking tty2)

set -euo pipefail

REPO="${EXPRESSIONS_REPO:-https://github.com/uxeric/grok-bot-expressions.git}"
REF="${EXPRESSIONS_REF:-}"
OWNER="${SUDO_USER:-$USER}"
OWNER_UID="$(id -u "$OWNER")"
OWNER_HOME="$(getent passwd "$OWNER" 2> /dev/null | cut -d: -f6 || true)"
[[ -n "$OWNER_HOME" && -d "$OWNER_HOME" ]] || OWNER_HOME="${HOME}"
PREFIX="${EXPRESSIONS_PREFIX:-$OWNER_HOME/.local}"
BIN_DIR="$PREFIX/bin"
DATA_DIR="${XDG_DATA_HOME:-$OWNER_HOME/.local/share}/grok-bot-expressions"
MIN_RUST="1.88"
STAMP="$DATA_DIR/installed-rev"
UNIT="/etc/systemd/system/grok-bot-expressions.service"
FORCE=0
KIOSK=0
FACE=

if [[ -t 1 && -z "${NO_COLOR:-}" ]]; then
    ICE=$'\e[38;2;221;247;255m' MASS=$'\e[38;2;45;52;80m' DIM=$'\e[38;2;106;110;149m'
    BOLD=$'\e[1m' RESET=$'\e[0m'
else
    ICE="" MASS="" DIM="" BOLD="" RESET=""
fi

step() { printf '%s›%s %s\n' "$ICE" "$RESET" "$*"; }
ok() { printf '  %s✓%s %s\n' "$ICE" "$RESET" "$*"; }
warn() { printf '  %s!%s %s\n' "$ICE" "$RESET" "$*" >&2; }
die() { printf '%s✗ %s%s\n' "$ICE" "$*" "$RESET" >&2; exit 1; }

banner() {
    printf '\n'
    printf '       %s▄▄▄▄▄▄▄▄%s\n' "$ICE" "$RESET"
    printf '    %s▄████████████▄%s\n' "$ICE" "$RESET"
    printf '   %s██            ██%s\n' "$ICE" "$RESET"
    printf '   %s██ %s██      ██%s ██%s\n' "$ICE" "$MASS" "$ICE" "$RESET"
    printf '   %s██ %s██      ██%s ██%s\n' "$ICE" "$MASS" "$ICE" "$RESET"
    printf '   %s██ %s██      ██%s ██%s\n' "$ICE" "$MASS" "$ICE" "$RESET"
    printf '   %s██            ██%s\n' "$ICE" "$RESET"
    printf '    %s▀████████████▀%s\n' "$ICE" "$RESET"
    printf '       %s▀▀▀▀▀▀▀▀%s\n\n' "$ICE" "$RESET"
    printf '  %sexpressions · installer%s\n\n' "$DIM" "$RESET"
}

confirm() {
    [[ "${EXPRESSIONS_YES:-}" == 1 ]] && return 0
    local answer=""
    { exec 3< /dev/tty; } 2> /dev/null || return 1
    printf '  %s?%s %s [y/N] ' "$ICE" "$RESET" "$1" 2> /dev/null > /dev/tty
    read -r answer <&3 || true
    exec 3<&-
    [[ "$answer" == [yY]* ]]
}

version_at_least() {
    [[ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1)" == "$2" ]]
}

ensure_rust() {
    if ! command -v cargo > /dev/null && [[ -x "$HOME/.cargo/bin/cargo" ]]; then
        export PATH="$HOME/.cargo/bin:$PATH"
    fi
    if command -v cargo > /dev/null; then
        local have
        have="$(rustc --version | awk '{print $2}')"
        version_at_least "$have" "$MIN_RUST" || die "expressions needs Rust $MIN_RUST or newer (found $have). Run: rustup update"
        ok "Rust $have"
        return
    fi
    warn "Rust is not installed."
    if command -v omarchy-install-dev-env > /dev/null; then
        confirm "Install Rust the Omarchy way (omarchy-install-dev-env rust)?" \
            || die "Install Rust ($MIN_RUST+) and run this again."
        omarchy-install-dev-env rust
        export PATH="$HOME/.cargo/bin:$PATH"
    elif command -v pacman > /dev/null; then
        confirm "Install Rust with pacman (sudo pacman -S --needed rust)?" \
            || die "Install Rust ($MIN_RUST+) and run this again."
        sudo pacman -S --needed --noconfirm rust
    else
        confirm "Install Rust with rustup (https://rustup.rs)?" \
            || die "Install Rust ($MIN_RUST+) and run this again."
        curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
        export PATH="$HOME/.cargo/bin:$PATH"
    fi
    command -v cargo > /dev/null || die "Rust was installed but cargo is not on PATH. Open a new shell and run this again."
    ok "Rust $(rustc --version | awk '{print $2}')"
}

ensure_cc() {
    if command -v cc > /dev/null; then
        return
    fi
    die "Rust needs a C linker to finish the build. Install one with: sudo pacman -S base-devel"
}

is_checkout() {
    [[ -f "$1/Cargo.toml" ]] && grep -q '^name = "grok-bot-expressions"' "$1/Cargo.toml"
}

find_source() {
    if [[ -n "${EXPRESSIONS_SOURCE_DIR:-}" ]]; then
        is_checkout "$EXPRESSIONS_SOURCE_DIR" || die "EXPRESSIONS_SOURCE_DIR=$EXPRESSIONS_SOURCE_DIR is not a grok-bot-expressions checkout."
        SOURCE="$EXPRESSIONS_SOURCE_DIR"
        ok "building $SOURCE"
        return
    fi
    local here=""
    if [[ -n "${BASH_SOURCE[0]:-}" && -f "${BASH_SOURCE[0]}" ]]; then
        here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    fi
    if [[ -n "$here" ]] && is_checkout "$here"; then
        SOURCE="$here"
        ok "building this checkout ($SOURCE)"
        return
    fi
    command -v git > /dev/null || die "git is needed to download expressions. Install git and run this again."
    SOURCE="$DATA_DIR/src"
    if [[ -d "$SOURCE/.git" ]]; then
        git -C "$SOURCE" fetch --quiet --depth 1 origin "${REF:-HEAD}" || die "Could not update $SOURCE from $REPO."
        git -C "$SOURCE" checkout --quiet --force FETCH_HEAD
        ok "updated $SOURCE (${REF:-default branch})"
    else
        mkdir -p "$DATA_DIR"
        rm -rf "$SOURCE"
        local branch=()
        [[ -n "$REF" ]] && branch=(--branch "$REF")
        git clone --quiet --depth 1 "${branch[@]}" "$REPO" "$SOURCE" \
            || die "Could not clone $REPO${REF:+ ($REF)}. Set EXPRESSIONS_REPO (or EXPRESSIONS_REF) to the right value."
        ok "downloaded $REPO (${REF:-default branch})"
    fi
}

check_path() {
    case ":$PATH:" in
        *":$BIN_DIR:"*) ;;
        *)
            warn "$BIN_DIR is not on your PATH. Add this to your shell's rc file:"
            printf '      export PATH="%s:$PATH"\n' "$BIN_DIR" >&2
            return
            ;;
    esac
    local found
    found="$(command -v expressions || true)"
    if [[ -n "$found" && "$found" != "$BIN_DIR/expressions" ]]; then
        warn "another expressions comes first on your PATH: $found"
        warn "Put $BIN_DIR earlier in PATH, or run $BIN_DIR/expressions."
    fi
}

# The installed revision, so a re-run can skip an unchanged build. A checkout with
# uncommitted changes has no revision and always rebuilds.
source_rev() {
    git -C "$SOURCE" rev-parse --is-inside-work-tree > /dev/null 2>&1 || return 0
    [[ -z "$(git -C "$SOURCE" status --porcelain --untracked-files=no 2> /dev/null)" ]] || return 0
    git -C "$SOURCE" rev-parse --short HEAD 2> /dev/null || true
}

write_unit() {
    local cage_bin="$1" foot_bin="$2" face_flag=""
    [[ -n "$FACE" ]] && face_flag=" --$FACE"
    sudo tee "$UNIT" > /dev/null <<EOF
[Unit]
Description=Grok Bot Expressions
Documentation=https://github.com/uxeric/grok-bot-expressions
After=systemd-user-sessions.service user@${OWNER_UID}.service
Requires=user@${OWNER_UID}.service
Conflicts=getty@tty2.service

[Service]
User=${OWNER}
Group=$(id -gn "$OWNER")
TTYPath=/dev/tty2
TTYReset=yes
TTYVHangup=yes
TTYVTDisallocate=yes
StandardInput=tty
StandardOutput=tty
StandardError=journal
Environment=HOME=${OWNER_HOME}
Environment=XDG_RUNTIME_DIR=/run/user/${OWNER_UID}
Environment=PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
WorkingDirectory=${OWNER_HOME}
ExecStart=${cage_bin} -s -d -- ${foot_bin} -F ${BIN_DIR}/expressions --kiosk${face_flag}
Restart=always
RestartSec=2

[Install]
WantedBy=multi-user.target
EOF
}

ensure_wlr_randr() {
    if command -v wlr-randr > /dev/null; then
        ok "wlr-randr"
        return
    fi
    if ! command -v pacman > /dev/null; then
        warn "wlr-randr is not installed, so the kiosk stays lit after an hour."
        return
    fi
    confirm "Install wlr-randr so an hour with no line can turn the panels off?" \
        || {
            warn "left the panels lit. Install wlr-randr and an hour with no line can turn them off."
            return
        }
    sudo pacman -S --needed --noconfirm wlr-randr \
        && ok "wlr-randr" \
        || warn "could not install wlr-randr. The kiosk stays lit."
}

install_kiosk() {
    [[ "$OWNER_UID" != 0 ]] || die "the kiosk runs as your user, not root. Run this script without sudo."
    local foot_bin cage_bin missing=()
    command -v cage > /dev/null || missing+=(cage)
    command -v foot > /dev/null || missing+=(foot)
    if ((${#missing[@]})); then
        local names="${missing[*]}"
        command -v pacman > /dev/null || die "Install ${names// / and } and run this again with --kiosk. expressions itself is installed."
        confirm "Install ${names// / and } (sudo pacman -S --needed ${names})?" \
            || die "Install ${names// / and } and run this again with --kiosk. expressions itself is installed."
        sudo pacman -S --needed --noconfirm "${missing[@]}" || die "could not install ${names// / and }"
    fi
    cage_bin="$(command -v cage || true)"
    foot_bin="$(command -v foot || true)"
    [[ -n "$cage_bin" && -n "$foot_bin" ]] || die "cage and foot were installed but are not both on PATH."
    ok "cage and foot"
    confirm "Take tty2 for the face? This disables the login prompt there. Ctrl+Alt+F1 comes back to the desktop." \
        || die "left tty2 alone. expressions itself is installed."
    ensure_wlr_randr
    if command -v loginctl > /dev/null; then
        if sudo loginctl enable-linger "$OWNER"; then
            ok "lingering is on for $OWNER, so the face can start at boot"
        else
            warn "could not enable lingering. The face may wait until you log in."
        fi
    fi
    step "installing the tty2 service"
    write_unit "$cage_bin" "$foot_bin"
    sudo systemctl daemon-reload
    sudo systemctl disable --now getty@tty2.service > /dev/null 2>&1 || true
    if sudo systemctl enable --now grok-bot-expressions.service; then
        ok "the face is on tty2. Ctrl+Alt+F2 shows it, Ctrl+Alt+F1 comes back"
    else
        warn "the service did not start. journalctl -u grok-bot-expressions -n 40 says why."
    fi
}

remove_kiosk() {
    [[ -f "$UNIT" ]] || return 0
    sudo systemctl disable --now grok-bot-expressions.service > /dev/null 2>&1 || true
    sudo rm -f "$UNIT"
    sudo systemctl daemon-reload
    sudo systemctl enable --now getty@tty2.service > /dev/null 2>&1 || true
    ok "restored the login prompt on tty2"
}

finish() {
    check_path
    if [[ "$KIOSK" == 1 ]]; then
        install_kiosk
    fi
    printf '\n  %s%s%s%s run %s%sexpressions%s to start, or %s%sexpressions --help%s for the options.\n\n' \
        "$ICE" "$BOLD" "$1" "$RESET" "$ICE" "$BOLD" "$RESET" "$ICE" "$BOLD" "$RESET"
}

install_expressions() {
    banner
    step "checking the toolchain"
    ensure_rust
    step "getting the source"
    find_source
    local rev old=""
    rev="$(source_rev)"
    if [[ -x "$BIN_DIR/expressions" ]]; then
        [[ -f "$STAMP" ]] && old="$(< "$STAMP")"
        if [[ -n "$rev" && "$rev" == "$old" && "$FORCE" != 1 ]]; then
            ok "expressions $rev is already installed and up to date (--force rebuilds it anyway)"
            finish "nothing to do."
            return
        fi
        step "updating expressions ${old:-(earlier build)} → ${rev:-local build}"
    else
        step "installing expressions ${rev:-(local build)}"
    fi
    step "compiling (this takes a minute the first time)"
    ensure_cc
    (cd "$SOURCE" && cargo build --release --locked --quiet) || die "The build failed. The compiler output above says why."
    ok "built target/release/expressions"
    step "installing"
    install -Dm755 "$SOURCE/target/release/expressions" "$BIN_DIR/expressions"
    ok "installed $BIN_DIR/expressions"
    mkdir -p "$DATA_DIR"
    if [[ -n "$rev" ]]; then
        printf '%s\n' "$rev" > "$STAMP"
    else
        rm -f "$STAMP"
    fi
    finish "installed."
}

uninstall_expressions() {
    step "uninstalling"
    remove_kiosk
    if [[ -e "$BIN_DIR/expressions" ]]; then
        rm -f "$BIN_DIR/expressions"
        ok "removed $BIN_DIR/expressions"
    else
        ok "expressions was not installed in $BIN_DIR"
    fi
    if [[ -d "$DATA_DIR" ]]; then
        rm -rf "$DATA_DIR"
        ok "removed $DATA_DIR (downloaded source and install record)"
    fi
}

main() {
    local mode=install
    for arg in "$@"; do
        case "$arg" in
            --uninstall) mode=uninstall ;;
            --force) FORCE=1 ;;
            --kiosk) KIOSK=1 ;;
            --skull | --neon)
                [[ -z "$FACE" || "$FACE" == "${arg#--}" ]] || die "--skull and --neon are two faces; pick one."
                FACE="${arg#--}"
                ;;
            -h | --help)
                sed -n '2,18p' "${BASH_SOURCE[0]:-/dev/null}" 2> /dev/null | sed 's/^# \{0,1\}//'
                exit 0
                ;;
            *) die "unknown option: $arg (try --help)" ;;
        esac
    done
    [[ -z "$FACE" || "$KIOSK" == 1 ]] || die "--$FACE picks the kiosk's face, so it goes with --kiosk. In a terminal, run expressions --$FACE."
    if [[ "$mode" == uninstall ]]; then
        uninstall_expressions
    else
        install_expressions
    fi
}

if [[ -n ${BASH_SOURCE[0]:-} && ${BASH_SOURCE[0]} != "$0" ]]; then
    :
else
    main "$@"
fi
