# Fake Repro

Turn a CSV failure into a smaller, runnable example with invented values.

## Verify the download

Download the archive and its matching `.sha256` file from [GitHub Releases](https://github.com/Aceisweird/fake-repro-cli/releases). Replace `ARCHIVE` below with the full filename, including `.zip` or `.tar.gz`.

| Platform | Check |
| --- | --- |
| Windows PowerShell | Run `Get-FileHash .\ARCHIVE -Algorithm SHA256` and compare the full hash with the one in `ARCHIVE.sha256`. |
| macOS | `shasum -a 256 -c ARCHIVE.sha256` |
| Linux | `sha256sum -c ARCHIVE.sha256` |

Stop if the hashes differ. Checksums help detect altered downloads. They cannot establish the publisher's identity.

## Try the demo

Extract the archive and open a terminal in the extracted folder. The demo needs Python 3.11 or newer. On Windows, use PowerShell.

```powershell
.\fake-repro.exe --version
.\fake-repro.exe demo --rows 20000
```

On macOS or Linux, run the following commands.

```sh
./fake-repro --version
./fake-repro demo --rows 20000
```

The demo reduces the synthetic data to two rows. Look for `FAIL customer-merge` and a passing control. It only previews files.

## Start a local case

Run `./fake-repro init trial` or `.\fake-repro.exe init trial` in PowerShell. Open the new folder and read `check.py` and `repro.toml` before adapting them. Try the included sample from the extracted folder.

```sh
./fake-repro run trial/customers.csv -r trial/repro.toml
```

On Windows, replace `./fake-repro` with `.\fake-repro.exe`. To save, add `--out report`, inspect the review, then type `export`. Choose a new folder each time.

**Only run checks you trust.** They see the original data and run with your permissions. Keep inputs, temporary files and previews off synced drives. Review every output, including the script, before sharing. A passing check cannot guarantee privacy.

The archive includes `SECURITY.md` for reporting concerns and `LICENSE` for the MIT license.

[Full guide and source](https://github.com/Aceisweird/fake-repro-cli)
