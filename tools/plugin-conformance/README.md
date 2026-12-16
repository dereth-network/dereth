# dereth-plugin-conformance

The conformance runner for Dereth's plugin API. It reads the conformance cases under
`docs/plugins/conformance/`, plays each through a host's fixture, checks what came out, and reports
the profiles the host passes. [`docs/plugins/conformance.md`](../../docs/plugins/conformance.md) is
what a case holds, the fixture's operations and the report.

It is a library and a program:

- **The library** (`dereth_plugin_conformance`) is the case reader, the selection, the step loop, the
  checker and the report, with a `Fixture` trait a host implements. The test kit links it and plays
  every case on its plugin driver in the same process (`dereth_testkit::conformance::DerethFixture`).
- **The program** (`dereth-plugin-conformance`) reaches a host in a process of its own over the
  plugin connection: it connects as a plugin that starts of its own accord does, with the mode
  `fixture`. Only a host started for conformance welcomes it.

It depends on the plugin connection's crates and nothing of any host's, so every host is checked by
the same reading of the cases.

## Running it

Against the headless client, built and started for you:

```text
cargo xtask plugin-conformance [--profile core] [--case core/timers] [--out report.json]
```

Against any host, the runner starting it (the host writes its endpoint file where its command says
`{endpoint}`):

```text
dereth-plugin-conformance run --out report.json -- dereth-headless --conformance {endpoint}
```

Against a host already running for conformance, through the endpoint file it wrote:

```text
dereth-plugin-conformance run --host-endpoint <endpoint file> --out report.json
```

`list` prints every case with its version and needs; `check report.json --claims claims.toml`
checks a published report against the cases and a host's claims without running anything.

## Tests

- `cargo test -p dereth-plugin-conformance --test cpu`: the runner's own reading, selection,
  checking and reporting, against a fixture of the tests' own, in process and over the connection.
- `cargo test -p dereth-plugin-conformance --features retail-dats --test dat`: the program against
  the headless client over the plugin connection (the client reads the retail dats).
- The test kit's `the_driver_passes_every_profile_it_claims_through_the_runner` runs every case
  through the library on the test kit's driver.
