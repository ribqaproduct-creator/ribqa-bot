#!/bin/sh
# ribqa bot against the Binance USD-M futures TESTNET: macOS and Linux twin
# of scripts/testnet.ps1.
#
# A separate app identity (src-tauri/tauri.testnet.conf.json), so this run has
# its own vault, database, bots, positions and keychain entries: the real
# install is untouched. The one build (the live order path is always compiled
# in); every order goes to https://demo-fapi.binance.com. The TESTNET
# identity forces that base by itself (src-tauri/src/app/endpoints.rs); the
# variable below only mirrors testnet.ps1. Testnet balances are not real
# money.
#
#   sh scripts/testnet.sh

set -eu
cd "$(dirname "$0")/.."
# Set the variable to https://testnet.binancefuture.com beforehand to keep
# an older testnet setup on its host; anything else gives the demo host.
export ALEPH_EDGE_BINANCE_FUTURES_BASE="${ALEPH_EDGE_BINANCE_FUTURES_BASE:-https://demo-fapi.binance.com}"
exec npm run tauri dev -- --config src-tauri/tauri.testnet.conf.json
