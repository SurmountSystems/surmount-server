#!/usr/bin/env bash
# Pack dest HA drill initrd. chmod u+w dest copies under initrd-root
# before overwrite. Never chmod live /nix/store.
set -euo pipefail

WORKDIR="${SURMOUNT_HA_DRILL_WORKDIR:-/home/nixbuilder/ha-drill-work-4}"
ROOT="$WORKDIR/initrd-root"
ELF="${SURMOUNT_HA_DRILL_ELF:-/home/nixbuilder/cargo-target/4/debug/surmount-ha-drill}"

if [ ! -x "$ELF" ]; then
  echo "missing rebuilt ELF $ELF" >&2
  exit 2
fi

case "$ROOT" in
  /nix/store|/nix/store/*)
    echo "refusing to chmod live nix store $ROOT" >&2
    exit 1
    ;;
esac

mkdir -p "$ROOT"

# Dest Nix copies are mode 444/555. Never follow dest symlinks into live store.
if [ -d "$ROOT/nix" ]; then
  case "$ROOT/nix" in
    /nix/store|/nix/store/*)
      echo "refusing to chmod live nix store $ROOT/nix" >&2
      exit 1
      ;;
  esac
  find "$ROOT/nix" -xdev \( -type f -o -type d \) -exec chmod u+w {} +
fi

prepare_writable_dest() {
  dest=$1
  dest_dir=$(dirname "$dest")
  case "$dest" in
    /nix/store|/nix/store/*)
      echo "refusing to chmod live nix store $dest" >&2
      return 1
      ;;
  esac
  case "$dest_dir" in
    /nix/store|/nix/store/*)
      echo "refusing to chmod live nix store $dest_dir" >&2
      return 1
      ;;
  esac
  mkdir -p "$dest_dir"
  chmod u+w "$dest_dir" || true
  if [ -L "$dest" ]; then
    rm -f "$dest"
  elif [ -e "$dest" ]; then
    chmod u+w "$dest" || true
    rm -f "$dest"
  fi
}

copy_store() {
  tok=$1
  [ -e "$tok" ] || return 0
  dest="$ROOT$tok"
  prepare_writable_dest "$dest"
  cp -a "$tok" "$dest"
  if [ ! -L "$dest" ]; then
    chmod u+w "$dest" || true
  fi
  if [ -L "$tok" ]; then
    tgt=$(readlink -f "$tok" || true)
    if [ -n "$tgt" ] && [ -e "$tgt" ]; then
      copy_store "$tgt"
    fi
  fi
}

prepare_writable_dest "$ROOT/surmount-ha-drill"
cp -a "$ELF" "$ROOT/surmount-ha-drill"
chmod 755 "$ROOT/surmount-ha-drill"

ldd "$ELF" | while read -r line; do
  for tok in $line; do
    case "$tok" in
      /nix/store/*) copy_store "$tok" ;;
    esac
  done
done

glibc_dir=$(dirname "$(ldd "$ELF" | awk '/libc.so.6/{print $3; exit}')")
if [ -d "$glibc_dir" ]; then
  mkdir -p "$ROOT$glibc_dir"
  chmod u+w "$ROOT$glibc_dir" || true
  for n in ld-linux-x86-64.so.2 libpthread.so.0 libdl.so.2 libm.so.6 librt.so.1 libnss_files.so.2; do
    if [ -e "$glibc_dir/$n" ]; then
      copy_store "$glibc_dir/$n"
    fi
  done
  if [ -d "${glibc_dir}64" ]; then
    copy_store "${glibc_dir}64/ld-linux-x86-64.so.2"
  fi
  sibling=$(dirname "$glibc_dir")/lib64
  if [ -e "$sibling/ld-linux-x86-64.so.2" ]; then
    copy_store "$sibling/ld-linux-x86-64.so.2"
  fi
fi

( cd "$ROOT" && find . -print0 | cpio --null -o -H newc ) | gzip -n >"$WORKDIR/ha-drill-initrd.img"
ls -l "$WORKDIR/ha-drill-initrd.img"
echo PACK_OK
