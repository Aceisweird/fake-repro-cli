# Reviewing JSON locally

Run `fake-repro demo --json` or add `--json` to a run. Parse stdout as one UTF-8 JSON object. Treat the entire response as sensitive. Keep it out of public CI logs and shared folders.

| Field | Meaning |
| --- | --- |
| `status` | `review` for preview, `exported` after writing, `blocked` on failure |
| `files` | Object mapping each proposed filename to its full text, including line endings |
| `review_id` | 64 hexadecimal characters covering filenames and file bytes |
| `before`, `after` | Original and reduced row and column counts |
| `failure`, `control` | Confirmed failure marker and passing verdict |
| `edit` | Zero-based file, row and column plus old and new text. Row −1 means a heading. |
| `tests`, `kept_headers` | Process count and approved headings retained |
| `public_words` | All public words declared in the recipe, including unused entries. The default is an empty array. |

On failure read `code`, `message` and `hint` instead of the success fields. Check the exit code too. A missing or malformed response must stop automation.

1. Inspect every file, including the check and generated instructions. Display invisible characters and preserve line endings.
2. Repeat the same command with `--out report --approve FULL_REVIEW_ID`, substituting the entire ID you reviewed. Choose a new destination.
3. Require exit code 0, status `exported` and the same review ID. If the ID changes, review again. Never automatically approve a new ID.

Approval covers the proposed bundle. It does not certify privacy, bind the original input, or prevent the check from running again.
