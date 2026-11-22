# BA Core 1.2 — Linux hwmon Temperature Telemetry

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

## Purpose

Extend passive body awareness with read-only thermal observations. Thermal state is an environmental pressure that can alter the relative advantage of CPU, GPU, storage and other devices. The provider contributes sensor evidence; it does not change clocks, fan curves, power limits, thermal policy or task placement.

## Why this adapter is allowlisted

The Linux hwmon ABI contains read-only, write-only and read/write attributes. A generic recursive reader would risk touching control surfaces or misinterpreting a value. Therefore this adapter reads only:
- `name` — chip/driver name;
- `tempN_input` — temperature reading;
- `tempN_label` — optional channel label;
- `tempN_fault` — optional sensor fault indicator.

It does not read or write `tempN_enable`, thresholds, `pwm*`, fan controls, reset-history attributes, power caps or any other control field.

The generic ABI documents an exception: some thermistor/ADC drivers may expose voltage values through temperature-named attributes. Consequently, the adapter does not assume every hwmon driver uses millidegrees Celsius. It accepts only driver families whose kernel documentation explicitly defines the selected input values in millidegrees Celsius.

## Driver allowlist

| hwmon name | Supported reading |
|---|---|
| `coretemp` | Intel CPU package/core temperatures |
| `amdgpu` | AMD GPU on-die temperatures |
| `drivetemp` | Storage-device temperature |
| `peci_cputemp` | Intel CPU package/core thermal channels |
| `i915` | Supported Intel GPU temperature channels |
| `ionic` | Supported network-adapter temperature channels |

The list is intentionally conservative. Unknown drivers are not interpreted as temperatures. `k10temp` is excluded in this stage because its documented scale and semantics vary by CPU generation; older Tctl readings are relative control values rather than physical die temperature. It can be added later with a dedicated, generation-aware profile.

## Data model

- Metric: `DeviceTemperature`
- Unit: degrees Celsius
- Scope: individual device/channel
- Device identity: canonical hwmon device path + driver name + channel + optional label
- Time: provider-local monotonic clock domain
- Confidence: no fabricated confidence score
- Sensor fault: `Faulted`, no numeric value
- Missing optional fault attribute: does not invalidate an otherwise valid reading
- Unknown driver: provider reports unsupported if no allowlisted channels exist

Values are converted from millidegrees Celsius to degrees Celsius. Readings outside the broad physical sanity interval -273.15°C to 1000°C are marked Faulted. The range is a corruption guard, not a safe operating range.

## Adaptation semantics

A thermal reading is not by itself proof of throttling. The BA must correlate:
- sustained temperature trend;
- reported frequency/throughput change;
- queue and execution latency;
- power and thermal limits when independently exposed;
- workload type and device identity;
- sensor fault state and sampling freshness.

Only a persistent, corroborated mismatch should affect a future placement proposal. A temperature spike, unknown sensor or one faulted channel must not trigger device migration.

## Deterministic fixture tests

- AMD GPU temperature unit conversion and label preservation;
- sensor fault flag invalidates the reading;
- missing optional fault attribute preserves a valid measurement;
- unknown driver is not assumed to use millidegrees Celsius;
- malformed and physically implausible readings are faulted;
- separate channels retain separate identities;
- absent hwmon mount is explicitly unsupported;
- provider capability is query-only and requires no elevated permissions.

These tests validate parsing and state semantics, not physical sensor accuracy or thermal behavior on the target machine.

## Automated validation

Validated code HEAD: `726111cbaeb03cd37febefa0401bcafb4db61f23`.
- BA Core workflow #217: success — rustfmt, Clippy and 94 Rust tests passed.
- Tests workflow #1197: success — Python suite and K.BA Rust runtime passed.

These results validate the provider against deterministic fixtures and the repository's automated checks. They do not establish live sensor accuracy, thermal correlation or polling overhead on the Arch Linux target.

## Next steps

1. Run BA Core CI and inspect every Clippy/test result.
2. Validate on the project's Arch Linux machine using known sensors and compare with `sensors`/vendor tools.
3. Add a calibrated sensor-to-device topology map; never infer GPU/CPU identity from a generic label alone.
4. Add thermal trends and correlation with frequency, throughput and power before using them in the asymmetric body simulator.
5. Keep fan, power, frequency, firmware and thermal-control interfaces outside this provider.

## Official references

- Linux hwmon sysfs ABI and RO/WO/RW definitions: https://docs.kernel.org/hwmon/sysfs-interface.html
- Intel coretemp driver: https://docs.kernel.org/hwmon/coretemp.html
- AMD amdgpu monitoring interface: https://docs.kernel.org/gpu/amdgpu.html
- Linux drivetemp driver: https://docs.kernel.org/hwmon/drivetemp.html
- Linux PECI CPU temperature driver: https://docs.kernel.org/hwmon/peci-cputemp.html
- Linux k10temp semantics (excluded from this allowlist): https://docs.kernel.org/hwmon/k10temp.html

---
