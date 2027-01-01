### Changes

- The cleaner removes the folders of `TEHAS_CLEAN_DIRS` whose names begin with a dot, such as `.venv`, `.next` and `.mypy_cache`. The list had them from the start, but the cleaner passed over every such folder, so they stayed until the workspace went. They go on the same terms as the others: when git ignores all that is in them, and nothing of it was tracked when the cycle started.
