# Changelog

## 0.2.0

- Ported the CLI to Rust. The built-in demo and starter check still use Python.
- Excluded fixed instructions and filenames from disclosure matches. Added exact normalized `public_words` exceptions, visible in both review formats, and numeric CSV locations for matches.
- Quoted public words and retained headings in terminal reviews so commas and the word `none` are unambiguous.
- Handled Ctrl-C and, on Unix, SIGTERM and SIGHUP during checks and export confirmation. An interruption requests cleanup of temporary files. At the prompt it exits with code 130 without waiting for Enter.
- Fixed panics when inventing numeric fields, embedded digits and leading-zero variants wider than 65,535 characters.
- Moved the `--out` destination check ahead of the first test and kept exclusive creation at export.
- Checked generated output for unapproved headings even when reduction removed the original column.
- Added optional verification time and review size budgets.
- Prefiltered private substring checks for high-cardinality inputs.
- Clarified the starter diagnosis for either ordering of the two IDs.
- Added a pandas example, JSON review reference and troubleshooting guide.
- Added minimum Rust checks, history and dependency audits, repeatable demo benchmarks and candidate archives with SHA-256 checksums.
- Added standalone installation guides and checked local documentation links.
- Verified each release archive on its native platform, including Windows ARM64, by checking the version and replaying both exported examples.
