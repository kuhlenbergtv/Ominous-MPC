#!/bin/bash
# MPC_INSTALL_TEST installs for both architectures (see install_test.py).
set -e
cd "$(dirname "$0")/.."
python3 tools/install_test.py "${1:-all}"
