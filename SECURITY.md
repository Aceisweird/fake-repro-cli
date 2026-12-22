# Security

Report concerns privately through GitHub private vulnerability reporting when enabled. Otherwise request a private contact route without posting details. Use synthetic examples only.

- Check scripts execute local code with your permissions and see the originals. Review imports, logging, interpreter paths and network access. Use a disposable offline environment for sensitive data.
- Each observation uses a fresh temporary folder. Keep the OS temporary folder and output location local and access-controlled. Interruptions and crashes can leave copies. Ordinary deletion cannot guarantee erasure.
- The guard compares normalized input values and unapproved headings, screens public text for likely secrets, and rejects unchanged source CSVs. It can block harmless matches and miss fragments, encodings, unrelated secrets or information conveyed by structure. Review every file, including the script and instructions.
- The review ID checks filenames and bytes. It does not authenticate a sender. Inspect downloaded scripts before executing them and open CSVs as text.
