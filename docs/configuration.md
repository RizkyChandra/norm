# Configuration

norm-tui stores configuration as a TOML file at:

```
$XDG_CONFIG_HOME/memscan/config.toml
```

Or, if `$XDG_CONFIG_HOME` is not set:

```
~/.config/memscan/config.toml
```

## Fields

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `default_value_type` | string | `"i32"` | Default value type for new scans/entries |
| `pool_page_size` | integer | `25` | Entries per page in pool panel |
| `max_pool_entries` | integer | `500000` | Maximum scan results kept |
| `max_work_entries` | integer | `1000` | Maximum watched entries |
| `auto_refresh_interval` | float | `2.0` | Seconds between pool auto-refresh |
| `split_ratio` | integer | `60` | Pool panel width percentage (0-100) |
| `thread_cap` | integer | `8` | Maximum scan threads |

## Example

```toml
default_value_type = "f32"
pool_page_size = 50
max_pool_entries = 100000
max_work_entries = 500
auto_refresh_interval = 1.0
split_ratio = 50
thread_cap = 4
```

The config file is auto-created with defaults on first run.
