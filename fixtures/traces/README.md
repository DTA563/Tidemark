# Replay Trace Fixtures

CSV traces stored in this directory are replayed by `ra-core` in M3 to verify leak-rule precision and recall without needing live Windows processes.

## Format

Header:

```csv
ts_unix_s,app_key,procs,commit_bytes,private_ws_bytes,is_foreground
```

- `ts_unix_s`: Unix timestamp in seconds.
- `app_key`: Normalized executable path + publisher identifier.
- `procs`: Number of processes in the app group at that sample.
- `commit_bytes`: Summed private commit bytes (primary leak signal).
- `private_ws_bytes`: Summed private working set bytes (display metric).
- `is_foreground`: `true` or `false`.
