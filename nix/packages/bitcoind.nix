# Bitcoin Core 32.2 source pin. Hash is GPG-verified SHA256SUMS.
# Do not invent. Stock doCheck stays (nixpkgs bitcoind sets it).
# Mutinynet spacing is nix/packages/bitcoind-mutinynet.nix only.
# nixpkgs preUnpack still FODs SHA256SUMS / SHA256SUMS.asc at the old
# hashes while version/src is 32.2. Override those two FODs.
{
  bitcoind,
  fetchurl,
  fetchFromGitHub,
}:
let
  version = "32.2";
  src = fetchurl {
    url = "https://bitcoincore.org/bin/bitcoin-core-32.2/bitcoin-32.2.tar.gz";
    hash = "sha256-aQtnvdrcXobxKzdbI1JPVdM2CNOSeNDQ5Tka9Z0ZvGs=";
  };
  checksums = fetchurl {
    url = "https://bitcoincore.org/bin/bitcoin-core-${version}/SHA256SUMS";
    hash = "sha256-Zc0RKdh17/zT2kTBbDGSaKP2HPhA8v9Rerbywf6XC44=";
  };
  signatures = fetchurl {
    url = "https://bitcoincore.org/bin/bitcoin-core-${version}/SHA256SUMS.asc";
    hash = "sha256-AXGsgyCuTpHvonuKnjDdDh5TmEQJ7CFhhH3vqxtXWto=";
  };
  publicKeys = fetchFromGitHub {
    owner = "bitcoin-core";
    repo = "guix.sigs";
    rev = "d48edd96db3740c2073545cfb4010d47c3df7f50";
    hash = "sha256-uMxAatrLXezDkzsthLrrPlAy8Mx8lM7L477CbmEMUM8=";
  };
in
bitcoind.overrideAttrs (old: {
  inherit version src;
  preUnpack = ''
    pushd $(mktemp -d)
    export GNUPGHOME=$PWD/gnupg
    mkdir -m 700 -p $GNUPGHOME
    gpg --no-autostart --batch --import ${publicKeys}/builder-keys/*
    ln -s ${checksums} ./SHA256SUMS
    ln -s ${signatures} ./SHA256SUMS.asc
    ln -s $src ./bitcoin-32.2.tar.gz
    # 32.2 SHA256SUMS.asc includes Will Clark's expired subkey. gpg --verify
    # then exits 2; VALIDSIG for that primary is still written. Keep the
    # VALIDSIG greps below as the actual check.
    gpg --no-autostart --batch --verify --status-fd 1 SHA256SUMS.asc SHA256SUMS > verify.log || true
    echo "Checking if public key 152812300785C96444D3334D17565732E08E5E41 signed the checksum file..."
    grep "^\[GNUPG:\] VALIDSIG .* 152812300785C96444D3334D17565732E08E5E41$" verify.log > /dev/null
    echo "OK"

    echo "Checking if public key 67AA5B46E7AF78053167FE343B8F814A784218F8 signed the checksum file..."
    grep "^\[GNUPG:\] VALIDSIG .* 67AA5B46E7AF78053167FE343B8F814A784218F8$" verify.log > /dev/null
    echo "OK"

    echo "Checking ${checksums} for bitcoin-32.2.tar.gz..."
    grep bitcoin-32.2.tar.gz SHA256SUMS > SHA256SUMS.filtered
    echo "Verifying the checksum of bitcoin-32.2.tar.gz..."
    sha256sum -c SHA256SUMS.filtered
    popd
  '';
  meta = (old.meta or { }) // {
    description = "Bitcoin Core 32.2 (Surmount source pin)";
  };
})
