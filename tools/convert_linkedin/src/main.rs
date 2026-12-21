//! `convert-linkedin` — converts a LinkedIn data export (ZIP/CSV/XLSX) into a
//! `stats.json` for BuzzTUI.
//!
//! Usage:
//!   cargo run -p convert-linkedin -- Data.zip --out data/stats.json
//!   cargo run -p convert-linkedin -- ./my-export/ --followers 1401
//!   cargo run -p convert-linkedin -- --selftest

mod convert;
mod parse;
mod readers;
mod selftest;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::convert::convert;

/// Upper bound on the uncompressed size of an accepted ZIP archive
/// (protection against zip bombs).
const MAX_UNCOMPRESSED_BYTES: u64 = 500 * 1024 * 1024;

const USAGE: &str = "\
Usage: convert-linkedin [SOURCE] [OPTIONS]

Converts a LinkedIn data export (ZIP archive or unpacked folder) into a
stats.json for BuzzTUI.

Arguments:
  SOURCE              a .zip archive or an already-unpacked export folder

Options:
  --out PATH          output JSON file (default: data/stats.json)
  --name NAME         name shown in the header (default: Henri)
  --headline TEXT     profile subtitle
  --followers N       current follower total (when the export has no history)
  --selftest          generate a synthetic export, convert and validate it
  -h, --help          print this help
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(CliError::Usage(message)) => {
            eprintln!("error: {message}");
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Err(CliError::Failure(message)) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Command-line error: usage mistakes exit with code 2, runtime failures with 1.
#[derive(Debug)]
enum CliError {
    Usage(String),
    Failure(String),
}

struct Options {
    source: Option<PathBuf>,
    out: PathBuf,
    name: String,
    headline: String,
    followers: Option<i64>,
    selftest: bool,
}

fn run(args: &[String]) -> Result<(), CliError> {
    let options = parse_args(args)?;

    if options.selftest {
        return selftest::run().map_err(CliError::Failure);
    }

    let Some(source) = options.source else {
        return Err(CliError::Usage(
            "provide a .zip archive or exported folder (or --selftest)".to_string(),
        ));
    };
    if !source.exists() {
        return Err(CliError::Failure(format!(
            "source not found: {}",
            source.display()
        )));
    }

    // The temporary extraction directory must outlive the conversion; it is
    // removed when `_temp` is dropped at the end of this function.
    let (_temp, root) = if source.is_dir() {
        (None, source)
    } else {
        let temp = extract_zip(&source)?;
        let root = temp.path().to_path_buf();
        (Some(temp), root)
    };

    println!("[info] analyzing {} …", root.display());
    let output = convert(&root, options.followers, &options.name, &options.headline)
        .map_err(CliError::Failure)?;

    let json = serde_json::to_string_pretty(&output)
        .map_err(|e| CliError::Failure(format!("cannot serialize output: {e}")))?;
    write_json_atomic(&options.out, &(json + "\n"))?;

    println!(
        "[ok] {} months written to {}",
        output.months.len(),
        options.out.display()
    );
    Ok(())
}

fn parse_args(args: &[String]) -> Result<Options, CliError> {
    let mut options = Options {
        source: None,
        out: PathBuf::from("data/stats.json"),
        name: "Henri".to_string(),
        headline: "Rust developer · Open source".to_string(),
        followers: None,
        selftest: false,
    };

    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                std::process::exit(0);
            }
            "--selftest" => options.selftest = true,
            "--out" => options.out = PathBuf::from(next_value(args, &mut index, "--out")?),
            "--name" => options.name = next_value(args, &mut index, "--name")?,
            "--headline" => options.headline = next_value(args, &mut index, "--headline")?,
            "--followers" => {
                let raw = next_value(args, &mut index, "--followers")?;
                options.followers = Some(raw.parse::<i64>().map_err(|_| {
                    CliError::Usage(format!("--followers expects an integer, got {raw:?}"))
                })?);
            }
            _ if arg.starts_with('-') => {
                return Err(CliError::Usage(format!("unknown option: {arg}")));
            }
            _ => {
                if options.source.is_some() {
                    return Err(CliError::Usage(format!("unexpected extra argument: {arg}")));
                }
                options.source = Some(PathBuf::from(arg));
            }
        }
        index += 1;
    }
    Ok(options)
}

/// Consumes the value of an option (the next argument).
fn next_value(args: &[String], index: &mut usize, option: &str) -> Result<String, CliError> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| CliError::Usage(format!("{option} expects a value")))
}

/// Extracts a ZIP archive into a fresh temporary directory, guarding against
/// zip bombs (uncompressed-size limit) and path-traversal entry names.
fn extract_zip(source: &Path) -> Result<TempDir, CliError> {
    let file = fs::File::open(source)
        .map_err(|e| CliError::Failure(format!("cannot open {}: {e}", source.display())))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| {
        CliError::Failure(format!(
            "{} is not a valid zip archive: {e}",
            source.display()
        ))
    })?;

    // Refuse archives whose uncompressed content exceeds the limit.
    let mut total = 0u64;
    for index in 0..archive.len() {
        let entry = archive
            .by_index_raw(index)
            .map_err(|e| CliError::Failure(format!("corrupt zip entry: {e}")))?;
        total += entry.size();
    }
    if total > MAX_UNCOMPRESSED_BYTES {
        return Err(CliError::Failure(format!(
            "zip archive too large when uncompressed ({total} bytes > {MAX_UNCOMPRESSED_BYTES})"
        )));
    }

    let temp = TempDir::new()
        .map_err(|e| CliError::Failure(format!("cannot create temporary directory: {e}")))?;
    println!(
        "[info] extracting {} → {}",
        source.display(),
        temp.path().display()
    );

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| CliError::Failure(format!("corrupt zip entry: {e}")))?;
        let name = entry.enclosed_name().map(|name| name.to_path_buf());
        let Some(name) = name else {
            eprintln!(
                "  [warning] skipping zip entry with unsafe path: {:?}",
                entry.mangled_name()
            );
            continue;
        };
        let target = temp.path().join(name);
        let extracted = if entry.is_dir() {
            fs::create_dir_all(&target)
        } else if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).and_then(|()| {
                let mut out = fs::File::create(&target)?;
                std::io::copy(&mut entry, &mut out).and_then(|_| out.flush())
            })
        } else {
            Ok(())
        };
        extracted.map_err(|e| CliError::Failure(format!("cannot extract zip entry: {e}")))?;
    }
    Ok(temp)
}

/// Writes `content` to `out` atomically (temporary file + rename) so an
/// interruption can never leave a truncated `stats.json` behind.
fn write_json_atomic(out: &Path, content: &str) -> Result<(), CliError> {
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| CliError::Failure(format!("cannot create {}: {e}", parent.display())))?;
    }
    let temporary = out.with_extension(format!("json.tmp-{}", std::process::id()));
    fs::File::create(&temporary)
        .and_then(|mut file| file.write_all(content.as_bytes()))
        .map_err(|e| CliError::Failure(format!("cannot write {}: {e}", temporary.display())))?;
    fs::rename(&temporary, out)
        .map_err(|e| CliError::Failure(format!("cannot finalize {}: {e}", out.display())))?;
    Ok(())
}

/// A temporary directory, removed when dropped.
pub(crate) struct TempDir(PathBuf);

impl TempDir {
    fn new() -> std::io::Result<Self> {
        // pid + nanoseconds is not enough: macOS timestamps have a coarse
        // resolution, so parallel callers within the same process (tests) can
        // collide. A process-wide counter guarantees uniqueness.
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::from(d.subsec_nanos()));
        let path = std::env::temp_dir().join(format!(
            "linkedin-export-{}-{nanos}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a ZIP archive with the given (name, content) entries.
    fn make_zip(entries: &[(&str, &[u8])]) -> (TempDir, PathBuf) {
        let temp = TempDir::new().expect("temp dir");
        let zip_path = temp.path().join("export.zip");
        let file = fs::File::create(&zip_path).expect("create zip");
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in entries {
            writer.start_file(*name, options).expect("zip entry");
            writer.write_all(content).expect("zip content");
        }
        writer.finish().expect("finish zip");
        (temp, zip_path)
    }

    #[test]
    fn extracts_zip_and_converts() {
        let (_temp, zip_path) = make_zip(&[(
            "Posts/Shares.csv",
            b"Date,Impressions\n2025-01-10,7\n" as &[u8],
        )]);
        let extracted = extract_zip(&zip_path).expect("extract");
        let out = convert(extracted.path(), Some(10), "N", "H").expect("convert");
        assert_eq!(out.months.len(), 12);
        assert_eq!(out.months[11].label, "Jan"); // newest data month: Jan 2025
        assert_eq!(out.months[11].impressions, 7);
    }

    #[test]
    fn rejects_path_traversal_entries() {
        let (_temp, zip_path) = make_zip(&[("../evil.txt", b"x" as &[u8])]);
        let extracted = extract_zip(&zip_path).expect("extract");
        let parent = extracted.path().parent().expect("temp parent");
        assert!(!parent.join("evil.txt").exists());
        assert!(!extracted.path().join("evil.txt").exists());
    }

    #[test]
    fn parses_cli_options() {
        let args = vec![
            "export.zip".to_string(),
            "--out".to_string(),
            "out.json".to_string(),
            "--followers".to_string(),
            "1401".to_string(),
            "--name".to_string(),
            "Henri".to_string(),
        ];
        let options = parse_args(&args).expect("parsed");
        assert_eq!(options.source.as_deref(), Some(Path::new("export.zip")));
        assert_eq!(options.out, PathBuf::from("out.json"));
        assert_eq!(options.followers, Some(1401));
        assert_eq!(options.name, "Henri");
        assert!(!options.selftest);
    }

    #[test]
    fn rejects_unknown_options_and_bad_integers() {
        let args = vec!["--wat".to_string()];
        assert!(matches!(
            parse_args(&args),
            Err(CliError::Usage(message)) if message.contains("--wat")
        ));
        let args = vec!["--followers".to_string(), "abc".to_string()];
        assert!(matches!(parse_args(&args), Err(CliError::Usage(_))));
        let args = vec!["--followers".to_string()];
        assert!(matches!(parse_args(&args), Err(CliError::Usage(_))));
    }
}
