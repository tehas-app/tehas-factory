### Changes

- When the product's install or the push check of a start fails, its last lines are masked in the run log, `~/tehas/logs/dispatch-work-<issue>.log`; before, they stood there as they were printed. That log, and the `.preflight` file beside a cycle's log, which keeps what was printed, are readable by the factory's account alone now, mode 600. A run log that is there already is closed to others when the next start of its issue writes to it; `tehasbot clean` removes the old ones after seven days.
