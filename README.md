# Fortichels

A Nushell plugin that provides an enhanced `ls` command with file sequence packing support for VFX and animation workflows.

## Features

- **File Sequence Packing**: Automatically groups files following VFX naming conventions (e.g., `render.0001.exr` through `render.0100.exr`) into compact notation like `render.****.exr@1-100`
- **Standard ls functionality**: Lists files with name, type, size, and modification date
- **Hidden file support**: Use `-a` flag to show hidden files
- **Long format**: Use `-l` flag for additional columns (created, accessed, readonly, mode on Unix)
- **Path options**: Short names (`-s`) or full paths (`-f`)

## Installation

Build the plugin:

```bash
cargo build --release
```

Register the plugin with Nushell:

```nushell
plugin add target/release/fortichels(.exe)
# then either restart your current nushell session or run:
plugin use target/release/fortichels(.exe)
```

## Usage

```nushell
# List current directory with sequence packing (default)
fortichels

# List a specific directory
fortichels /path/to/renders

# Show hidden files
fortichels -a

# Long format with all columns
fortichels -l

# Disable sequence packing and list all files individually
fortichels -N

# Short names only (no paths)
fortichels -s

# Full absolute paths
fortichels -f
```

## Sequence Detection

The plugin detects file sequences following VFX/animation conventions:

- Pattern: `prefix.####.ext` or `prefix_####.ext`
- Frame padding: 2-9 digits
- Extension: 2-5 characters

### Examples

| Original Files | Compact Display |
|---|---|
| `render.0001.exr` to `render.0100.exr` | `render.****.exr@1-100` |
| `shot_010_comp.1001.exr` to `shot_010_comp.1050.exr` | `shot_010_comp.******.exr@1001-1050` |
| `frame_001.png`, `frame_003.png`, `frame_005.png` | `frame_***.png@1,3,5` |

Non-contiguous frame ranges are displayed with commas: `render.****.exr@1-50,100-150`


