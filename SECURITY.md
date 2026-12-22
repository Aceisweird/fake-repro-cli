# Security

Report concerns privately to the maintainer via GitHub private vulnerability reporting when available. If unavailable, request a private contact route without disclosing details. Use synthetic examples only.

Checks execute local code. Review imports, logging and network access first. Use an offline, disposable environment for sensitive work. Temporary copies can survive a system crash. Ordinary deletion does not guarantee erasure.

The guard screens for source values and common secret patterns. It can miss partial, encoded or unrelated secrets. Inspect every byte before sharing, including the script. Treat CSVs as text and review downloaded code before running it.
