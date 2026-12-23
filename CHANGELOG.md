# Changelog

## Unreleased

### 0.2.0 candidate

- Ported the CLI to Rust. The built-in demo and starter check still use Python.
- Excluded fixed instructions and filenames from disclosure matches. Added exact normalized `public_words` exceptions, visible in both review formats, and numeric CSV locations for matches.
- Quoted public words and retained headings in terminal reviews so commas and the word `none` are unambiguous.
- Handle Ctrl-C and, on Unix, SIGTERM and SIGHUP during checks and export confirmation. Interrupted checks clean up temporary files and the prompt exits with code 130 without waiting for Enter.
- Fixed panics when inventing numeric fields, embedded digits and leading-zero variants wider than 65,535 characters.
- Reject an existing `--out` destination before running checks and still require exclusive creation at export.
- Check generated output for unapproved headings even when reduction removed the original column.
- Added optional verification time and review size budgets.
- Prefiltered private substring checks for high-cardinality inputs.
- Clarified the starter diagnosis for either ordering of the two IDs.
- Added a pandas example, JSON review reference and troubleshooting guide.
- Added minimum Rust checks, history and dependency audits, repeatable demo benchmarks and candidate archives with SHA-256 checksums.
- Verify each release archive on its native platform, including Windows ARM64, by checking the version and replaying both exported examples.
