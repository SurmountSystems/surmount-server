//! Emits the muon meson setup hook for stdenv. Edition 2021.
//! stdout is sourced as nix-support/setup-hook. Not a product .sh in git.
//! Test argv matches muon 0.7: no single-token -j, no --max-lines, no
//! timeout-multiplier.

use std::io::{self, Write};
use std::process::ExitCode;

const HOOK: &str = r#"# Sourced by stdenv when this package is a native build input.
# The meson command on PATH is muon.

mesonConfigurePhase() {
    runHook preConfigure

    : "${mesonBuildDir:=build}"

    local flagsArray=()

    if [ -z "${dontAddPrefix-}" ]; then
        flagsArray+=("--prefix=$prefix")
    fi

    flagsArray+=(
        "--libdir=${!outputLib}/lib"
        "--libexecdir=${!outputLib}/libexec"
        "--bindir=${!outputBin}/bin"
        "--sbindir=${!outputBin}/sbin"
        "--includedir=${!outputInclude}/include"
        "--mandir=${!outputMan}/share/man"
        "--infodir=${!outputInfo}/share/info"
        "--localedir=${!outputLib}/share/locale"
        "-Dauto_features=${mesonAutoFeatures:-enabled}"
        "-Dwrap_mode=${mesonWrapMode:-nodownload}"
        "--buildtype=${mesonBuildType:-plain}"
    )

    concatTo flagsArray mesonFlags mesonFlagsArray

    echoCmd 'mesonConfigurePhase flags' "${flagsArray[@]}"

    meson setup "$mesonBuildDir" "${flagsArray[@]}"
    cd "$mesonBuildDir" || {
        echoCmd 'mesonConfigurePhase' "could not cd to $mesonBuildDir"
        exit 1
    }

    if ! [[ -v enableParallelBuilding ]]; then
        enableParallelBuilding=1
        echoCmd 'mesonConfigurePhase' "enabled parallel building"
    fi

    if [[ ${checkPhase-ninjaCheckPhase} = ninjaCheckPhase && -z ${dontUseMesonCheck-} ]]; then
        checkPhase=mesonCheckPhase
    fi
    if [[ ${installPhase-ninjaInstallPhase} = ninjaInstallPhase && -z ${dontUseMesonInstall-} ]]; then
        installPhase=mesonInstallPhase
    fi

    runHook postConfigure
}

mesonCheckPhase() {
    runHook preCheck

    local flagsArray=()
    concatTo flagsArray mesonCheckFlags mesonCheckFlagsArray

    # Muon 0.7.0, when argv0 is meson, turns the nixpkgs test timeout
    # flag into -tN and places that token before the test subcommand.
    # The main parser then reports: error unknown option: t
    # Do not pass that flag. A multiplier of 0 is a zero-length timeout
    # in muon, not an infinite one. The project test setup keeps its own.

    local buildCores=1
    if [ "${enableParallelBuilding-1}" ]; then
        buildCores="$NIX_BUILD_CORES"
    fi

    TERM=dumb ninja -j"$buildCores" $ninjaFlags "${ninjaFlagsArray[@]}" meson-test-prereq

    echoCmd 'mesonCheckPhase flags' "${flagsArray[@]}"
    meson test --no-rebuild --print-errorlogs "${flagsArray[@]}"

    runHook postCheck
}

mesonInstallPhase() {
    runHook preInstall

    local flagsArray=()

    if [[ -n "${mesonInstallTags-}" ]]; then
        flagsArray+=("--tags" "$(concatStringsSep "," mesonInstallTags)")
    fi
    concatTo flagsArray mesonInstallFlags mesonInstallFlagsArray

    echoCmd 'mesonInstallPhase flags' "${flagsArray[@]}"
    meson install --no-rebuild "${flagsArray[@]}"

    runHook postInstall
}

if [ -z "${dontUseMesonConfigure-}" ] && [ -z "${configurePhase-}" ]; then
    setOutputFlags=
    configurePhase=mesonConfigurePhase
fi
"#;

fn main() -> ExitCode {
    if let Err(err) = io::stdout().write_all(HOOK.as_bytes()) {
        eprintln!("meson-setup-hook-gen: {err}");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
