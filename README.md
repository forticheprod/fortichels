# fls

A Nushell plugin that provides an enhanced `ls` command with file sequence packing support for VFX and animation workflows.

## Features

- **File Sequence Packing**: Automatically groups files following VFX naming conventions (e.g., `render.0001.exr` through `render.0100.exr`) into compact notation like `render.****.exr@1-100`
- **Standard ls functionality**: Lists files with name, type, size, and modification date
- **Hidden file support**: Use `-a` flag to show hidden files
- **Long format**: Use `-l` flag for additional columns (created, accessed, readonly, mode on Unix)
- **Path options**: Short names (`-s`) or full paths (`-f`)
- **Tilde expansion**: Supports `~` for home directory (e.g., `fls ~/projects`)
- **Parallel processing**: Uses rayon for fast processing of large directories
- **Configurable threshold**: Control when parallel processing kicks in via CLI or config

## Installation

Build the plugin:

```bash
cargo build --release
```

Register the plugin with Nushell:

```nushell
plugin add target/release/nu_plugin_fls(.exe)
# then either restart your current nushell session or run:
plugin use nu_plugin_fls
```

## Usage

```nushell
# List current directory with sequence packing (default)
fls

# List a specific directory
fls /path/to/renders

# List home directory (tilde expansion)
fls ~
fls ~/projects

# Show hidden files
fls -a

# Long format with all columns
fls -l

# Disable sequence packing and list all files individually
fls -N

# Short names only (no paths)
fls -s

# Full absolute paths
fls -f

# Set parallel processing threshold (use parallel for dirs with >500 files)
fls -t 500
fls --threads-threshold 500
```

## Configuration

You can configure the plugin via Nushell's config system. Add this to your `config.nu` or `env.nu`:

```nushell
$env.config.plugins.fls = {
    threads_threshold: 500  # Use parallel processing for directories with more than 500 files
}
```

### Configuration Priority

1. **CLI flag** (`-t` or `--threads-threshold`) - highest priority
2. **Config file** (`$env.config.plugins.fls.threads_threshold`)
3. **Default value** (1000) - lowest priority

## Sequence Detection

The plugin detects file sequences following VFX/animation conventions:

- Pattern: `prefix.####.ext` or `prefix_####.ext`
- Frame padding: 2-9 digits
- Extension: 2-5 characters

### Examples

| Original Files | Compact Display |
|---|---|
| `render.0001.exr` to `render.0100.exr` | `render.****.exr@1-100` |
| `shot_010_comp.1001.exr` to `shot_010_comp.1050.exr` | `shot_010_comp.****.exr@1001-1050` |
| `frame_001.png`, `frame_003.png`, `frame_005.png` | `frame_***.png@1,3,5` |

Non-contiguous frame ranges are displayed with commas: `render.****.exr@1-50,100-150`

## Performance

The plugin uses several optimizations for fast directory listing:

- **Byte-level parsing**: Frame number extraction uses optimized byte-level parsing instead of regex
- **Parallel processing**: Large directories (>1000 files by default) are processed in parallel using rayon
- **Configurable threshold**: Adjust the parallel processing threshold to match your workload


