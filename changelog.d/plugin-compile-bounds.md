### Changes

- One plugin can no longer hold the operator's component compiles: a plugin gets at most one compile in flight besides the caps that stand (one per component's bytes, two in all), and a component the compile refused is remembered by its bytes, so the next ask of the same failing component answers the same words at once and compiles nothing. Two plugins whose components fail to compile can no longer keep every other plugin waiting on busy places.
- Module compiles are bounded too: a run keeps each module it compiled, so loading or running the same module again compiles nothing, and at most two module compiles run at once across all runs. A run that has to wait for a place never waits past its own time, and a run out of time starts no compile.
