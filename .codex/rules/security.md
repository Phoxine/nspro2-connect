# Security Rules

- Keep credentials, environment files with secrets, private keys, and private captures out of output, repository changes, and shared artifacts. Inspect only the minimum sanitized data needed for the task.
- Treat Bluetooth reports, external config, and feedback events as external input. Check packet lengths, types, numeric ranges, and state transitions at the boundary.
- Encapsulate Windows API and driver calls. Document FFI assumptions for memory ownership, buffer lengths, callbacks, and cleanup.
- Keep system driver installation and removal separate from application startup. Respect the user's permissions and keep local settings and logs free of credentials, unrelated information, and unnecessary device identifiers.
- Personal builds may use an unsigned executable. Verify driver provenance and privileges separately under the [driver policy](../../docs/driver-setup.md#driver-preparation). Never change machine trust or boot settings automatically.
- Keep raw captures in ignored `captures/raw/`. Review sanitized fixtures before adding them to `tests/fixtures/`. Ignore patterns do not sanitize data.
