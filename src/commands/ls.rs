use chrono::{DateTime, Local, LocalResult, TimeZone, Utc};
use nu_plugin::{EngineInterface, EvaluatedCall, SimplePluginCommand};
use nu_protocol::{Category, LabeledError, Record, Signature, Span, SyntaxShape, Type, Value};
use rayon::prelude::*;
use std::{
    collections::HashMap,
    fs::{self, DirEntry, Metadata},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::FortichelsPlugin;

#[derive(Clone)]
pub struct Ls;

impl SimplePluginCommand for Ls {
    type Plugin = FortichelsPlugin;

    fn name(&self) -> &str {
        "fls"
    }

    fn description(&self) -> &str {
        "List files with VFX/animation sequence packing support."
    }

    fn extra_description(&self) -> &str {
        r#"
The `fls` command lists directory contents similar to `ls`, but with
special support for file sequences commonly used in VFX and animation workflows.

When the --sequences flag is used (or by default), files that follow the pattern
`prefix.####.ext` or `prefix_####.ext` are grouped and displayed in compact
notation like `render.*.exr@1-100` instead of listing all 100 files individually.

This makes it much easier to work with frame sequences in production pipelines.

Features:
  - Tilde expansion: Use `~` for home directory (e.g., `fls ~/projects`)
  - Parallel processing: Large directories use rayon for faster listing
  - Configurable threshold: Set via `-t` flag or config file

Configuration:
  Set `$env.config.plugins.fls.threads_threshold` to override the default
  parallel processing threshold (1000). CLI flag `-t` takes precedence.

Example:
  $env.config.plugins.fls = { threads_threshold: 500 }
"#
        .trim()
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .input_output_types(vec![(Type::Nothing, Type::table())])
            .optional(
                "pattern",
                SyntaxShape::String,
                "The glob pattern or path to list.",
            )
            .switch("all", "Show hidden files", Some('a'))
            .switch(
                "long",
                "Get all available columns for each entry (slower; columns are platform-dependent)",
                Some('l'),
            )
            .switch(
                "short-names",
                "Only print the file names, and not the path",
                Some('s'),
            )
            .switch("full-paths", "Display paths as absolute paths", Some('f'))
            .switch(
                "sequences",
                "Display file sequences in compact notation (e.g., file.*.ext@1-100)",
                Some('S'),
            )
            .switch(
                "no-sequences",
                "Disable sequence grouping and list all files individually",
                Some('N'),
            )
            .named(
                "threads-threshold",
                SyntaxShape::Int,
                "Number of files above which parallel processing is used (default: 1000)",
                Some('t'),
            )
            .category(Category::FileSystem)
    }

    fn search_terms(&self) -> Vec<&str> {
        vec!["dir", "ls", "list", "sequence", "vfx", "frames"]
    }

    fn run(
        &self,
        _plugin: &Self::Plugin,
        engine: &EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let all = call.has_flag("all")?;
        let long = call.has_flag("long")?;
        let short_names = call.has_flag("short-names")?;
        let full_paths = call.has_flag("full-paths")?;
        let no_sequences = call.has_flag("no-sequences")?;
        let sequences = !no_sequences && (call.has_flag("sequences")? || true); // Default to sequences mode

        // Get threads_threshold: CLI flag takes precedence over config, then default
        let threads_threshold: usize =
            if let Some(flag_value) = call.get_flag::<i64>("threads-threshold")? {
                // CLI flag provided - use it
                flag_value.max(0) as usize
            } else {
                // Try to get from plugin config
                get_config_threads_threshold(engine).unwrap_or(1000)
            };
        let call_span = call.head;

        // Get the current working directory
        let cwd = engine
            .get_current_dir()
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default());

        // Get the optional pattern argument
        let pattern: Option<String> = call.opt(0)?;

        let target_path = if let Some(ref pat) = pattern {
            let expanded = expand_path(&cwd, pat);
            if expanded.is_dir() {
                expanded
            } else {
                // It might be a glob pattern, use the parent directory
                expanded
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or(cwd.clone())
            }
        } else {
            cwd.clone()
        };

        // Read directory entries
        let entries: Vec<_> = match fs::read_dir(&target_path) {
            Ok(entries) => entries.filter_map(|e| e.ok()).collect(),
            Err(e) => {
                return Err(LabeledError::new(format!(
                    "Cannot read directory '{}': {}",
                    target_path.display(),
                    e
                ))
                .with_label("directory not found or not accessible", call_span));
            }
        };

        // Process entries - use parallel iteration for large directories
        let mut values: Vec<Value> = if entries.len() > threads_threshold {
            // Parallel processing with rayon
            entries
                .par_iter()
                .filter_map(|entry| {
                    process_entry(entry, all, short_names, full_paths, &cwd, call_span, long)
                })
                .collect()
        } else {
            // Sequential processing for small directories (less overhead)
            entries
                .iter()
                .filter_map(|entry| {
                    process_entry(entry, all, short_names, full_paths, &cwd, call_span, long)
                })
                .collect()
        };

        // Apply sequence grouping if enabled
        let result = if sequences {
            group_into_sequences(values)
        } else {
            // Sort by name
            values.sort_by(|a, b| {
                let a_name = get_name_from_value(a);
                let b_name = get_name_from_value(b);
                a_name.cmp(&b_name)
            });
            values
        };

        Ok(Value::list(result, call_span))
    }
}

fn expand_path(cwd: &Path, path_str: &str) -> PathBuf {
    let path_str = expand_tilde(path_str);
    let path = Path::new(&path_str);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}

/// Expand tilde (~) to user's home directory
fn expand_tilde(path_str: &str) -> String {
    if path_str.starts_with('~') {
        if let Some(home) = home_dir() {
            let home_str = home.to_string_lossy();
            if path_str == "~" {
                return home_str.to_string();
            } else if path_str.starts_with("~/") || path_str.starts_with("~\\") {
                return format!("{}{}", home_str, &path_str[1..]);
            }
        }
    }
    path_str.to_string()
}

/// Get the user's home directory
fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

/// Get threads_threshold from plugin configuration.
///
/// The configuration is read from `$env.config.plugins.fortichels.threads_threshold`
///
/// Example config in env.nu or config.nu:
/// ```nushell
/// $env.config.plugins.fortichels = {
///     threads_threshold: 500
/// }
/// ```
fn get_config_threads_threshold(engine: &EngineInterface) -> Option<usize> {
    let config = engine.get_plugin_config().ok()??;

    if let Ok(record) = config.as_record() {
        if let Some(value) = record.get("threads_threshold") {
            if let Ok(i) = value.as_int() {
                return Some(i.max(0) as usize);
            }
        }
    }
    None
}

fn is_hidden(entry: &DirEntry, file_name: &str) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        if let Ok(metadata) = entry.metadata() {
            return (metadata.file_attributes() & FILE_ATTRIBUTE_HIDDEN) != 0;
        }
    }

    // Unix-style hidden files (also works as fallback on Windows)
    file_name.starts_with('.')
}

/// Process a single directory entry into a Value record.
/// This function is designed to be called in parallel with rayon.
#[inline]
fn process_entry(
    entry: &DirEntry,
    all: bool,
    short_names: bool,
    full_paths: bool,
    cwd: &Path,
    call_span: Span,
    long: bool,
) -> Option<Value> {
    let path = entry.path();
    let file_name = entry.file_name().to_string_lossy().to_string();

    // Skip hidden files unless -a flag is set
    if !all && is_hidden(entry, &file_name) {
        return None;
    }

    // Get metadata
    let metadata = entry.metadata().ok();

    // Determine display name
    let display_name = if short_names {
        file_name.clone()
    } else if full_paths {
        path.to_string_lossy().to_string()
    } else {
        // Relative to target path
        path.strip_prefix(cwd)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| path.to_string_lossy().to_string())
    };

    Some(create_entry_record(
        &display_name,
        &file_name,
        metadata.as_ref(),
        call_span,
        long,
    ))
}

fn get_file_type(md: &Metadata) -> &'static str {
    let ft = md.file_type();
    if ft.is_dir() {
        "dir"
    } else if ft.is_file() {
        "file"
    } else if ft.is_symlink() {
        "symlink"
    } else {
        "unknown"
    }
}

fn create_entry_record(
    display_name: &str,
    _file_name: &str,
    metadata: Option<&Metadata>,
    span: Span,
    long: bool,
) -> Value {
    let mut record = Record::new();

    record.push("name", Value::string(display_name, span));

    if let Some(md) = metadata {
        let file_type = get_file_type(md);
        record.push("type", Value::string(file_type, span));
    } else {
        record.push("type", Value::nothing(span));
    }

    if long {
        if let Some(md) = metadata {
            record.push("readonly", Value::bool(md.permissions().readonly(), span));

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = md.permissions().mode();
                record.push("mode", Value::string(format!("{:o}", mode & 0o7777), span));
            }
        } else {
            record.push("readonly", Value::nothing(span));
        }
    }

    record.push(
        "size",
        if let Some(md) = metadata {
            if md.is_file() {
                Value::filesize(md.len() as i64, span)
            } else {
                Value::nothing(span)
            }
        } else {
            Value::nothing(span)
        },
    );

    if let Some(md) = metadata {
        if long {
            record.push("created", {
                if let Ok(c) = md.created() {
                    if let Some(local) = try_convert_to_local_date_time(c) {
                        Value::date(local.with_timezone(local.offset()), span)
                    } else {
                        Value::nothing(span)
                    }
                } else {
                    Value::nothing(span)
                }
            });

            record.push("accessed", {
                if let Ok(a) = md.accessed() {
                    if let Some(local) = try_convert_to_local_date_time(a) {
                        Value::date(local.with_timezone(local.offset()), span)
                    } else {
                        Value::nothing(span)
                    }
                } else {
                    Value::nothing(span)
                }
            });
        }

        record.push("modified", {
            if let Ok(m) = md.modified() {
                if let Some(local) = try_convert_to_local_date_time(m) {
                    Value::date(local.with_timezone(local.offset()), span)
                } else {
                    Value::nothing(span)
                }
            } else {
                Value::nothing(span)
            }
        });
    } else {
        if long {
            record.push("created", Value::nothing(span));
            record.push("accessed", Value::nothing(span));
        }
        record.push("modified", Value::nothing(span));
    }

    Value::record(record, span)
}

fn try_convert_to_local_date_time(t: SystemTime) -> Option<DateTime<Local>> {
    let (sec, nsec) = match t.duration_since(UNIX_EPOCH) {
        Ok(dur) => (dur.as_secs() as i64, dur.subsec_nanos()),
        Err(e) => {
            let dur = e.duration();
            let (sec, nsec) = (dur.as_secs() as i64, dur.subsec_nanos());
            if nsec == 0 {
                (-sec, 0)
            } else {
                (-sec - 1, 1_000_000_000 - nsec)
            }
        }
    };

    match Utc.timestamp_opt(sec, nsec) {
        LocalResult::Single(t) => Some(t.with_timezone(&Local)),
        _ => None,
    }
}

// ============================================================================
// FILE SEQUENCE GROUPING LOGIC
// ============================================================================

/// Structure to represent a file sequence
#[derive(Debug)]
struct FileSequence {
    prefix: String,
    suffix: String,
    frames: Vec<i64>,
    padding: usize,
}

impl FileSequence {
    fn to_compact_name(&self) -> String {
        let wildcards = "*".repeat(self.padding);
        let ranges = self.format_ranges();
        format!("{}{}{}@{}", self.prefix, wildcards, self.suffix, ranges)
    }

    fn format_ranges(&self) -> String {
        if self.frames.is_empty() {
            return String::new();
        }

        let mut sorted_frames = self.frames.clone();
        sorted_frames.sort_unstable();

        let continuity_groups = group_continuity(&sorted_frames);

        continuity_groups
            .into_iter()
            .map(|group| {
                if group.len() == 1 {
                    group[0].to_string()
                } else {
                    format!(
                        "{}-{}",
                        group.first().expect("group is not empty"),
                        group.last().expect("group is not empty")
                    )
                }
            })
            .collect::<Vec<String>>()
            .join(",")
    }
}

/// Check the continuity of a numbers' series and return a vector of vectors
/// with the continuity groups.
/// Inspired by framels (fls) implementation.
fn group_continuity(data: &[i64]) -> Vec<Vec<i64>> {
    if data.is_empty() {
        return Vec::new();
    }

    let mut result: Vec<Vec<i64>> = Vec::new();
    let mut slice_start: usize = 0;

    for i in 1..data.len() {
        if data[i - 1] + 1 != data[i] {
            result.push(data[slice_start..i].to_vec());
            slice_start = i;
        }
    }

    // Don't forget the last group
    result.push(data[slice_start..].to_vec());

    result
}

/// Extract numeric sequence from filename using VFX/animation conventions.
/// Pattern: prefix + separator (. or _) + frame digits (2-9) + . + extension (2-5 chars)
/// Example: render_0001.exr -> ("render_", ".exr", 1, 4)
///
/// This is a byte-level optimized implementation that manually parses bytes
/// instead of using regex for better performance. Inspired by framels (fls).
#[inline(always)]
fn extract_sequence_parts(filename: &str) -> Option<(String, String, i64, usize)> {
    let bytes = filename.as_bytes();
    let len = bytes.len();

    // Need at least: 1 char prefix + separator + 2 digits + . + 2 char ext = 7 chars minimum
    if len < 7 {
        return None;
    }

    // Find the last dot (extension separator) - iterate backwards for speed
    let mut ext_dot = None;
    for i in (0..len).rev() {
        if bytes[i] == b'.' {
            ext_dot = Some(i);
            break;
        }
    }
    let ext_dot = ext_dot?;

    // Validate extension length (2-5 characters)
    let ext_len = len - ext_dot - 1;
    if !(2..=5).contains(&ext_len) {
        return None;
    }

    // Find the frame number: digits immediately before the extension dot
    let frame_end = ext_dot;
    let mut frame_start = ext_dot;

    // Count digits backwards - this is the hot path
    while frame_start > 0 && bytes[frame_start - 1].is_ascii_digit() {
        frame_start -= 1;
    }

    let digit_count = frame_end - frame_start;

    // Validate digit count (2-9 digits for VFX conventions)
    if !(2..=9).contains(&digit_count) {
        return None;
    }

    // Check for valid separator (. or _) before the frame number
    if frame_start == 0 {
        return None;
    }
    let separator = bytes[frame_start - 1];
    if separator != b'.' && separator != b'_' {
        return None;
    }

    // Parse frame number - use unchecked slice since we validated bounds
    // SAFETY: We've verified frame_start..frame_end contains only ASCII digits
    let frame_str = unsafe { std::str::from_utf8_unchecked(&bytes[frame_start..frame_end]) };
    let frame_num: i64 = frame_str.parse().ok()?;

    // Build prefix (everything up to and including the separator)
    // SAFETY: We've verified the byte positions are valid ASCII boundaries
    let prefix = unsafe { std::str::from_utf8_unchecked(&bytes[..frame_start]) };
    // Build suffix (extension including the dot)
    let suffix = unsafe { std::str::from_utf8_unchecked(&bytes[ext_dot..]) };

    Some((
        prefix.to_string(),
        suffix.to_string(),
        frame_num,
        digit_count,
    ))
}

fn get_name_from_value(value: &Value) -> String {
    value
        .as_record()
        .ok()
        .and_then(|r| r.get("name"))
        .and_then(|v| v.coerce_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

/// Group files into sequences
fn group_into_sequences(values: Vec<Value>) -> Vec<Value> {
    let mut sequences: HashMap<(String, String, usize), Vec<(i64, Value)>> = HashMap::new();
    let mut non_sequence_files = Vec::new();

    for value in values {
        if let Ok(record) = value.as_record() {
            if let Some(name_value) = record.get("name") {
                if let Ok(name) = name_value.coerce_str() {
                    // Extract just the filename for sequence detection
                    let filename = Path::new(name.as_ref())
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| name.to_string());

                    if let Some((prefix, suffix, frame, padding)) =
                        extract_sequence_parts(&filename)
                    {
                        let key = (prefix.clone(), suffix.clone(), padding);
                        sequences.entry(key).or_default().push((frame, value));
                    } else {
                        non_sequence_files.push(value);
                    }
                } else {
                    non_sequence_files.push(value);
                }
            } else {
                non_sequence_files.push(value);
            }
        } else {
            non_sequence_files.push(value);
        }
    }

    let mut result = Vec::new();

    // Add sequences
    for ((prefix, suffix, padding), mut files) in sequences {
        // Only treat as sequence if there are at least 2 frames
        if files.len() > 1 {
            // Extract frame numbers for compact notation
            let frames: Vec<i64> = files.iter().map(|(f, _)| *f).collect();
            let seq = FileSequence {
                prefix,
                suffix,
                frames: frames.clone(),
                padding,
            };
            let compact_name = seq.to_compact_name();
            let span = Span::unknown();
            let mut record = Record::new();
            record.push("name", Value::string(compact_name, span));
            record.push("type", Value::string("sequence", span));
            record.push("size", Value::nothing(span));
            record.push("modified", Value::nothing(span));
            result.push(Value::record(record, span));
        } else {
            // Single file - keep original value with all metadata
            if let Some((_, original_value)) = files.pop() {
                result.push(original_value);
            }
        }
    }

    // Add non-sequence files
    result.extend(non_sequence_files);

    // Sort by name
    result.sort_by(|a, b| {
        let a_name = get_name_from_value(a);
        let b_name = get_name_from_value(b);
        a_name.cmp(&b_name)
    });

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_sequence_parts() {
        // Standard VFX naming conventions
        assert_eq!(
            extract_sequence_parts("render.0001.exr"),
            Some(("render.".to_string(), ".exr".to_string(), 1, 4))
        );
        assert_eq!(
            extract_sequence_parts("render_0001.exr"),
            Some(("render_".to_string(), ".exr".to_string(), 1, 4))
        );
        assert_eq!(
            extract_sequence_parts("shot_010_comp.1001.exr"),
            Some(("shot_010_comp.".to_string(), ".exr".to_string(), 1001, 4))
        );

        // Different extensions
        assert_eq!(
            extract_sequence_parts("frame.0100.png"),
            Some(("frame.".to_string(), ".png".to_string(), 100, 4))
        );
        assert_eq!(
            extract_sequence_parts("anim_00001.jpeg"),
            Some(("anim_".to_string(), ".jpeg".to_string(), 1, 5))
        );

        // Invalid cases
        assert_eq!(extract_sequence_parts("file.txt"), None); // No frame number
        assert_eq!(extract_sequence_parts("render.1.exr"), None); // Only 1 digit
        assert_eq!(extract_sequence_parts("short"), None); // Too short
    }

    #[test]
    fn test_group_continuity() {
        assert_eq!(
            group_continuity(&[1, 2, 3, 5, 6, 10]),
            vec![vec![1, 2, 3], vec![5, 6], vec![10]]
        );
        assert_eq!(group_continuity(&[1, 2, 3]), vec![vec![1, 2, 3]]);
        assert_eq!(
            group_continuity(&[1, 3, 5]),
            vec![vec![1], vec![3], vec![5]]
        );
        assert_eq!(group_continuity(&[]), Vec::<Vec<i64>>::new());
    }

    #[test]
    fn test_file_sequence_format_ranges() {
        let seq = FileSequence {
            prefix: "render.".to_string(),
            suffix: ".exr".to_string(),
            frames: vec![1, 2, 3, 5, 6, 10],
            padding: 4,
        };
        assert_eq!(seq.format_ranges(), "1-3,5-6,10");
        assert_eq!(seq.to_compact_name(), "render.****.exr@1-3,5-6,10");
    }
}
