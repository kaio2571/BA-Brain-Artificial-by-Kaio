#!/usr/bin/env bash
set -euo pipefail

fail() {
  echo "::error::$1"
  exit 1
}

[[ -f LICENSE ]] || fail "Root LICENSE file is missing."
grep -Fq "GNU GENERAL PUBLIC LICENSE" LICENSE || fail "Root LICENSE is not the GNU General Public License."
grep -Fq "Version 3, 29 June 2007" LICENSE || fail "Root LICENSE is not GPL version 3."

if git grep -nE 'SPDX-License-Identifier:[[:space:]]*LicenseRef-(AILocal-Universal|BA-Brain-Artificial)-Proprietary|^[[:space:]]*license[[:space:]]*=[[:space:]]*"LicenseRef-(AILocal-Universal|BA-Brain-Artificial)-Proprietary"' -- .; then
  fail "A proprietary SPDX or Cargo license marker remains. Migrate original BA materials to GPL-3.0-only; preserve third-party license notices."
fi

if [[ -f ba_core/Cargo.toml ]]; then
  grep -Eq '^[[:space:]]*license[[:space:]]*=[[:space:]]*"GPL-3\.0-only"[[:space:]]*$' ba_core/Cargo.toml || fail "ba_core/Cargo.toml must declare GPL-3.0-only."
fi

if [[ -f ba_core/src/lib.rs ]]; then
  grep -Fq "SPDX-License-Identifier: GPL-3.0-only" ba_core/src/lib.rs || fail "BA Core library entry point must declare GPL-3.0-only."
fi

if [[ -f kba/Cargo.toml ]]; then
  grep -Eq '^[[:space:]]*license[[:space:]]*=[[:space:]]*"GPL-3[.]0-only"[[:space:]]*$' kba/Cargo.toml || fail "kba/Cargo.toml must declare GPL-3.0-only."
fi

if [[ -f kba/src/lib.rs ]]; then
  grep -Fq "SPDX-License-Identifier: GPL-3.0-only" kba/src/lib.rs || fail "K.BA library entry point must declare GPL-3.0-only."
fi

echo "License policy passed: GPL-3.0-only; no stale proprietary SPDX/Cargo identifiers found."
