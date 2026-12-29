# Prompt: extract a draft route from a coding session

You are extracting a reusable coding route from a finished session. Output markdown with frontmatter exactly like `.smarttoken/routes/_template.md`.

Rules:
- `problem_sig`: one short sentence describing the symptom or task, searchable keywords included.
- `task_type`: one of bugfix, setup, integration, migration, performance, security, ops, refactor, general.
- `stack`: lowercase tags (e.g. node, express, rust, sqlite).
- `persona`: subset of planner, architect, coder, debugger, reviewer, tester, refactorer, migrator, ops, security.
- `verify_cmd`: exact command that proves the route works.
- Body sections: Gejala, Langkah, Verifikasi, Jebakan, Bukti.
- Do not invent evidence. If the session did not verify the fix, leave status `draft`.
- Never include secrets, tokens, or credentials.
