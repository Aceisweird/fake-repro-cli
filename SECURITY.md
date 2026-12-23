# Security

Use [GitHub private reporting](https://github.com/Aceisweird/fake-repro-cli/security/advisories/new) when available. If the form is unavailable, open an issue requesting a private contact route without describing the problem. Never post original data, review JSON, logs or scripts containing private information.

Include the affected version, OS, interpreter version, expected behavior and a minimal synthetic example. Please allow time for a coordinated fix before public disclosure. Security fixes target the latest release and the development branch. Older versions have no guaranteed backports.

## Trust boundaries

- Check scripts execute local code with your permissions and see the originals. Review imports, logging, interpreter paths and network access. Use a disposable offline environment for sensitive data.
- Each observation uses a fresh temporary folder. Keep the OS temporary folder and output location local and access-controlled. During a check, Ctrl-C (also SIGTERM and SIGHUP on Unix) requests cancellation, stops the check and attempts to remove its temporary folder. At the export prompt, these interruptions cancel without writing files. Forced termination, crashes and cleanup failures can still leave copies. Ordinary deletion cannot guarantee erasure.
- The guard compares normalized input values and unapproved headings, screens public text for likely secrets, and rejects unchanged source CSVs. It can block harmless matches and miss fragments, encodings, unrelated secrets or information conveyed by structure. Review every file, including the script and instructions.
- The review ID checks filenames and bytes. It does not authenticate a sender. Inspect downloaded scripts before executing them and open CSVs as text.
